//! Host owner for forwarded application events.
//!
//! This module ports the `$events` half of `packages/api/gateway/src/index.ts`:
//! one registered event source, ready frames, broadcast admission, owner-only
//! scoped waterfall delivery, first-result settlement, delegation through
//! `next`, cancellation propagation, and pending-event introspection. Cordis
//! effect registration and object identity are represented by explicit native
//! cancellation and peer identities documented in `README.md`.

use crate::units::u001::access::{ResourceArgument, ResourceReaders, event_resources};
use crate::units::u001::error::RemoteFailure;
use crate::units::u001::gateway::{RemoteAccessDecision, RemoteAccessService};
use crate::units::u001::protocol::{
    REMOTE_EVENT_STREAM_ENDPOINT, RemoteEventHostInfo, RemoteEventRejection, RemoteEventResult,
    parse_remote_event_result,
};
use crate::units::u001::types::{
    CancelToken, Interactions, PeerScope, PendingRemoteEventInfo, Principal, PrincipalKind,
};
use dsh_prelude::serde_json::{Map, Value, json};
use futures::FutureExt;
use futures::stream::BoxStream;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as TaskContext, Poll, Waker};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// One Host Cordis notification after its owner has validated JSON transport.
pub struct TypertRemoteEventFrame {
    /// Original Host event name.
    pub event: String,
    /// Positional event arguments.
    pub args: Vec<Value>,
    /// Resource readers keyed by resource kind.
    pub resources: Option<ResourceReaders>,
}

/// Result a Host event continuation accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum TypertRemoteEventOutcome {
    /// Client listener claimed the waterfall with this result. `None` is the absent optional value.
    Result { value: Option<Value> },
    /// Every delivered Client delegated back to the Host chain.
    Next,
}

/// One-shot continuation owned by the application event source.
pub struct RemoteEventContinuation {
    sender: Option<oneshot::Sender<Result<TypertRemoteEventOutcome, RemoteEventRejection>>>,
}

impl fmt::Debug for RemoteEventContinuation {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("RemoteEventContinuation")
            .finish_non_exhaustive()
    }
}

impl RemoteEventContinuation {
    /// Construct a continuation and its receiving half for an adapter.
    pub fn channel() -> (
        Self,
        oneshot::Receiver<Result<TypertRemoteEventOutcome, RemoteEventRejection>>,
    ) {
        let (sender, receiver) = oneshot::channel();
        (
            Self {
                sender: Some(sender),
            },
            receiver,
        )
    }

    /// Resume the Host waterfall with a Client result or delegation.
    pub fn resolve(&mut self, outcome: TypertRemoteEventOutcome) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Ok(outcome));
        }
    }

    /// Reject the Host waterfall after cancellation, transport failure, or Client rejection.
    pub fn reject(&mut self, rejection: RemoteEventRejection) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Err(rejection));
        }
    }

    /// Whether settlement is still possible.
    pub fn is_pending(&self) -> bool {
        self.sender.is_some()
    }
}

/// One scoped waterfall yielded by the application event source.
pub struct TypertRemoteEventInvocation {
    /// Original Host event name.
    pub event: String,
    /// JSON-safe request fields with `agent` and `signal` already projected by the native owner.
    pub request: Map<String, Value>,
    /// Agent identity read from the scoped event subject.
    pub agent_id: String,
    /// Optional Host cancellation carried by the request before projection.
    pub signal: Option<CancelToken>,
    /// Cancellation fired when the scoped Agent Context is released.
    pub context_released: CancelToken,
    /// Host continuation settled exactly once by the broker.
    pub continuation: RemoteEventContinuation,
}

impl fmt::Debug for TypertRemoteEventInvocation {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("TypertRemoteEventInvocation")
            .field("event", &self.event)
            .field("agent_id", &self.agent_id)
            .finish_non_exhaustive()
    }
}

/// Notification or scoped waterfall accepted from the sole Remote Event source.
pub enum TypertRemoteEventDispatch {
    /// Broadcast notification.
    Frame(TypertRemoteEventFrame),
    /// Scoped waterfall invocation.
    Invocation(TypertRemoteEventInvocation),
}

impl fmt::Debug for TypertRemoteEventDispatch {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frame(frame) => output.debug_tuple("Frame").field(&frame.event).finish(),
            Self::Invocation(invocation) => output
                .debug_tuple("Invocation")
                .field(&invocation.event)
                .finish(),
        }
    }
}

/// Application-selected event source. The factory must attach its Host listeners before returning.
pub type TypertRemoteEventSource = Arc<
    dyn Fn(CancelToken) -> BoxStream<'static, Result<TypertRemoteEventDispatch, RemoteFailure>>
        + Send
        + Sync,
>;

/// Per-client broker queue bounds. The WebSocket mux owns downstream byte
/// backpressure; these bounds cover only frames still owned by the broker.
/// Overflow closes that client's event generation rather than dropping an
/// event silently: a reconnecting Client must establish a fresh generation
/// before relying on later notifications.
const MAX_REMOTE_EVENT_QUEUE_FRAMES: usize = 256;
const MAX_REMOTE_EVENT_QUEUE_BYTES: usize = 1024 * 1024;
/// Broker-owned unsettled waterfalls are bounded independently of per-client
/// queue references. Excess work is rejected through its continuation: the
/// broker neither queues it without bound nor silently discards it.
const MAX_PENDING_REMOTE_EVENTS: usize = 256;
const MAX_PENDING_REMOTE_EVENT_BYTES: usize = 4 * 1024 * 1024;

/// Conservative resident-byte estimate for one immutable JSON frame reference.
/// Sharing means broadcasts usually allocate the payload once, but every queue
/// reference keeps that payload alive, so the complete encoded representation
/// is charged to each waiting generation.
fn json_frame_bytes(value: &Value) -> usize {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => 24,
        Value::String(text) => 24_usize.saturating_add(text.len()),
        Value::Array(items) => items.iter().fold(24usize, |total, item| {
            total
                .saturating_add(8)
                .saturating_add(json_frame_bytes(item))
        }),
        Value::Object(fields) => fields.iter().fold(24usize, |total, (key, item)| {
            total
                .saturating_add(32)
                .saturating_add(key.len())
                .saturating_add(json_frame_bytes(item))
        }),
    }
}

#[derive(Default)]
struct RemoteEventQueueState {
    frames: VecDeque<Arc<Value>>,
    queued_bytes: usize,
    closed: bool,
    waker: Option<Waker>,
}

/// Pull-driven bounded queue owned by one Client event generation.
#[derive(Clone)]
struct RemoteEventQueue {
    state: Arc<Mutex<RemoteEventQueueState>>,
    lifetime: CancelToken,
}

impl RemoteEventQueue {
    fn new(lifetime: CancelToken) -> Self {
        Self {
            state: Arc::new(Mutex::new(RemoteEventQueueState::default())),
            lifetime,
        }
    }

    fn push(&self, frame: Arc<Value>, bytes: usize) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.closed {
            return false;
        }
        if state.frames.len() >= MAX_REMOTE_EVENT_QUEUE_FRAMES
            || state.queued_bytes.saturating_add(bytes) > MAX_REMOTE_EVENT_QUEUE_BYTES
        {
            state.closed = true;
            state.frames.clear();
            state.queued_bytes = 0;
            if let Some(waker) = state.waker.take() {
                waker.wake();
            }
            drop(state);
            self.lifetime.cancel("Remote event client queue overloaded");
            return false;
        }
        state.queued_bytes = state.queued_bytes.saturating_add(bytes);
        state.frames.push_back(frame);
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
        true
    }

    fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            if let Some(waker) = state.waker.take() {
                waker.wake();
            }
        }
    }

    fn poll_pop(&self, context: &TaskContext<'_>) -> Poll<Option<Arc<Value>>> {
        let Ok(mut state) = self.state.lock() else {
            return Poll::Ready(None);
        };
        if let Some(frame) = state.frames.pop_front() {
            let bytes = json_frame_bytes(&frame);
            state.queued_bytes = state.queued_bytes.saturating_sub(bytes);
            return Poll::Ready(Some(frame));
        }
        if state.closed {
            return Poll::Ready(None);
        }
        state.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

struct RegistrationState {
    id: String,
    lifetime: CancelToken,
    host: RemoteEventHostInfo,
}

struct ClientEntry {
    peer_id: String,
    principal: Principal,
    answers: bool,
    signal: CancelToken,
    queue: RemoteEventQueue,
    deliveries: HashSet<String>,
}

struct PendingEntry {
    event: String,
    agent_id: String,
    frame: Arc<Value>,
    frame_bytes: usize,
    continuation: RemoteEventContinuation,
    deliveries: HashSet<String>,
    watcher_stop: CancelToken,
}

#[derive(Default)]
struct BrokerState {
    registration: Option<RegistrationState>,
    clients: HashMap<String, ClientEntry>,
    pending: HashMap<String, PendingEntry>,
    pending_bytes: usize,
}

/// Host dispatcher for application-selected forwarded events.
#[derive(Clone, Default)]
pub struct RemoteEventBroker {
    state: Arc<Mutex<BrokerState>>,
    remote_access: Option<Arc<dyn RemoteAccessService>>,
}

impl fmt::Debug for RemoteEventBroker {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("RemoteEventBroker")
            .finish_non_exhaustive()
    }
}

impl RemoteEventBroker {
    /// Construct an empty broker.
    pub fn new(remote_access: Option<Arc<dyn RemoteAccessService>>) -> Self {
        Self {
            state: Arc::new(Mutex::new(BrokerState::default())),
            remote_access,
        }
    }

    /// Check for an active owner Client event stream, the only kind that can answer waterfalls.
    pub fn has_live_client(&self) -> bool {
        self.state
            .lock()
            .map(|state| {
                state
                    .clients
                    .values()
                    .any(|client| client.answers && !client.signal.is_cancelled())
            })
            .unwrap_or(false)
    }

    /// Detached metadata for all unsettled forwarded events in insertion order.
    pub fn pending_remote_events(&self) -> Vec<PendingRemoteEventInfo> {
        self.state
            .lock()
            .map(|state| {
                state
                    .pending
                    .values()
                    .map(|pending| PendingRemoteEventInfo {
                        event: pending.event.clone(),
                        agent_id: pending.agent_id.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Register the sole application-selected forwarded-event source.
    pub fn register_remote_events(
        &self,
        source: TypertRemoteEventSource,
        host: RemoteEventHostInfo,
    ) -> Result<RemoteEventSourceRegistration, RemoteFailure> {
        let id = uuid::Uuid::new_v4().to_string();
        let lifetime = CancelToken::new();
        let stream = source(lifetime.clone());
        {
            let Ok(mut state) = self.state.lock() else {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "api gateway: Remote event state poisoned",
                ));
            };
            if state.registration.is_some() {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "typert gateway: forwarded Remote event source is already registered",
                ));
            }
            state.registration = Some(RegistrationState {
                id: id.clone(),
                lifetime: lifetime.clone(),
                host: RemoteEventHostInfo {
                    home: host.home.clone(),
                },
            });
        }
        let broker = self.clone();
        let registration_id = id.clone();
        let task = tokio::spawn(async move {
            broker
                .consume_remote_events(registration_id, stream, lifetime)
                .await;
        });
        Ok(RemoteEventSourceRegistration {
            id,
            broker: self.clone(),
            task: Some(task),
        })
    }

    /// Publish one Host-owned notification after its producing commit has completed.
    pub fn publish_notification(&self, event: impl Into<String>, args: Vec<Value>) {
        self.broadcast_remote_event(TypertRemoteEventFrame {
            event: event.into(),
            args,
            resources: None,
        });
    }

    /// Open the Gateway-internal forwarded-event stream for one Peer.
    pub fn open_remote_events(
        &self,
        payload: &Value,
        peer: PeerScope,
        stream_signal: CancelToken,
    ) -> Result<RemoteEventClientStream, RemoteFailure> {
        validate_event_stream_payload(payload)?;
        if peer.signal.is_cancelled() {
            return Err(gateway_failure(
                "gateway/peer-disposed",
                "the calling Peer has been disposed",
            ));
        }
        if peer.interactions != Interactions::Answer {
            return Err(gateway_failure(
                "gateway/interactions-forbidden",
                "forwarded Remote events require interactions=answer",
            ));
        }
        let (host, registration_lifetime) = {
            let Ok(state) = self.state.lock() else {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "api gateway: Remote event state poisoned",
                ));
            };
            let Some(registration) = &state.registration else {
                return Err(gateway_failure(
                    "gateway/service-unavailable",
                    "forwarded Remote event source is unavailable",
                ));
            };
            (registration.host.clone(), registration.lifetime.clone())
        };

        let client_lifetime = CancelToken::new();
        spawn_combined_cancel(
            client_lifetime.clone(),
            vec![stream_signal, registration_lifetime, peer.signal.clone()],
        );
        let mut client_id = uuid::Uuid::new_v4().to_string();
        let queue = RemoteEventQueue::new(client_lifetime.clone());
        {
            let Ok(mut state) = self.state.lock() else {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "api gateway: Remote event state poisoned",
                ));
            };
            while state.clients.contains_key(&client_id) {
                client_id = uuid::Uuid::new_v4().to_string();
            }
            let answers = peer.principal.kind == PrincipalKind::Owner;
            state.clients.insert(
                client_id.clone(),
                ClientEntry {
                    peer_id: peer.id.clone(),
                    principal: peer.principal.clone(),
                    answers,
                    signal: client_lifetime.clone(),
                    queue: queue.clone(),
                    deliveries: HashSet::new(),
                },
            );
            if answers {
                let pending_ids = state.pending.keys().cloned().collect::<Vec<_>>();
                for pending_id in pending_ids {
                    deliver_pending_locked(&mut state, &pending_id, &client_id);
                }
            }
        }
        Ok(RemoteEventClientStream {
            broker: self.clone(),
            client_id: client_id.clone(),
            ready: Some(json!({
                "type": "ready",
                "clientId": client_id,
                "host": { "home": host.home },
            })),
            queue,
            lifetime: client_lifetime,
        })
    }

    /// Validate and dispatch one `$events/result` payload for its Peer.
    pub fn dispatch_event_result(
        &self,
        payload: &Value,
        peer: &PeerScope,
    ) -> Result<(), RemoteFailure> {
        if peer.signal.is_cancelled() {
            return Err(gateway_failure(
                "gateway/peer-disposed",
                "the calling Peer has been disposed",
            ));
        }
        if peer.interactions != Interactions::Answer {
            return Err(gateway_failure(
                "gateway/interactions-forbidden",
                "forwarded Remote events require interactions=answer",
            ));
        }
        if peer.principal.kind != PrincipalKind::Owner {
            return Err(gateway_failure(
                "gateway/invocation-unavailable",
                "only owner Peers answer forwarded Remote events",
            ));
        }
        let object = payload.as_object().filter(|object| object.len() == 1 && object.contains_key("args"))
            .ok_or_else(|| RemoteFailure::new(
                "gateway/internal",
                "typert gateway: Remote event result requires exactly one plain-object args field",
            ))?;
        let result = parse_remote_event_result(object.get("args").expect("args key checked"))
            .map_err(|error| RemoteFailure::new("gateway/internal", error.to_string()))?;
        self.receive_remote_event_result(result, peer)
    }

    /// Dispatch an already validated event result. Unknown, superseded, or completed deliveries are idempotent no-ops.
    pub fn receive_remote_event_result(
        &self,
        result: RemoteEventResult,
        peer: &PeerScope,
    ) -> Result<(), RemoteFailure> {
        enum Action {
            None,
            Result {
                event_id: String,
                value: Option<Value>,
            },
            Rejected {
                event_id: String,
                error: RemoteEventRejection,
            },
            MaybeNext {
                event_id: String,
            },
        }
        let action = {
            let Ok(mut state) = self.state.lock() else {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "api gateway: Remote event state poisoned",
                ));
            };
            let Some(client) = state.clients.get(&result.client_id) else {
                return Err(RemoteFailure::new(
                    "gateway/internal",
                    "typert gateway: Remote event result identifies no active event stream",
                ));
            };
            if client.peer_id != peer.id {
                return Err(gateway_failure(
                    "gateway/interactions-forbidden",
                    "Remote event result belongs to another Peer",
                ));
            }
            let deliveries_empty = {
                let Some(pending) = state.pending.get_mut(&result.event_id) else {
                    return Ok(());
                };
                if !pending.deliveries.remove(&result.client_id) {
                    return Ok(());
                }
                pending.deliveries.is_empty()
            };
            if let Some(client) = state.clients.get_mut(&result.client_id) {
                client.deliveries.remove(&result.event_id);
            }
            match result.outcome {
                crate::units::u001::protocol::RemoteEventOutcome::Result { value } => {
                    Action::Result {
                        event_id: result.event_id,
                        value,
                    }
                }
                crate::units::u001::protocol::RemoteEventOutcome::Rejected { error } => {
                    Action::Rejected {
                        event_id: result.event_id,
                        error,
                    }
                }
                crate::units::u001::protocol::RemoteEventOutcome::Next => {
                    if deliveries_empty {
                        Action::MaybeNext {
                            event_id: result.event_id,
                        }
                    } else {
                        Action::None
                    }
                }
            }
        };
        match action {
            Action::None => Ok(()),
            Action::Result { event_id, value } => {
                self.settle_remote_event(&event_id, TypertRemoteEventOutcome::Result { value });
                Ok(())
            }
            Action::Rejected { event_id, error } => {
                self.cancel_remote_event(&event_id, error);
                Ok(())
            }
            Action::MaybeNext { event_id } => {
                self.settle_remote_event(&event_id, TypertRemoteEventOutcome::Next);
                Ok(())
            }
        }
    }

    async fn consume_remote_events(
        &self,
        registration_id: String,
        mut source: BoxStream<'static, Result<TypertRemoteEventDispatch, RemoteFailure>>,
        lifetime: CancelToken,
    ) {
        use futures::StreamExt;
        let mut failure: Option<RemoteEventRejection> = None;
        loop {
            let next = tokio::select! {
                _ = lifetime.wait() => None,
                item = source.next() => item,
            };
            let Some(item) = next else { break };
            match item {
                Ok(TypertRemoteEventDispatch::Frame(frame)) => self.broadcast_remote_event(frame),
                Ok(TypertRemoteEventDispatch::Invocation(invocation)) => {
                    self.start_remote_event(invocation)
                }
                Err(error) => {
                    failure = Some(rejection("Error", error.message));
                    break;
                }
            }
        }
        if !lifetime.is_cancelled() {
            let rejection = failure.unwrap_or_else(|| {
                rejection(
                    "Error",
                    "typert gateway: forwarded Remote event source ended unexpectedly",
                )
            });
            self.finish_failed_registration(&registration_id, rejection);
        }
    }

    fn finish_failed_registration(&self, registration_id: &str, rejection: RemoteEventRejection) {
        let close = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            if state
                .registration
                .as_ref()
                .is_none_or(|registration| registration.id != registration_id)
            {
                return;
            }
            state.registration = None;
            true
        };
        if close {
            self.close_remote_events(rejection);
        }
    }

    fn broadcast_remote_event(&self, frame: TypertRemoteEventFrame) {
        if frame.event.is_empty() {
            // Invalid source data is contained: no client receives a malformed notification.
            return;
        }
        let event_name = frame.event.clone();
        let event_args = frame.args.clone();
        let wire = json!({ "type": "emit", "event": event_name, "args": event_args });
        let wire_bytes = json_frame_bytes(&wire);
        let wire = Arc::new(wire);
        let recipients = {
            let Ok(state) = self.state.lock() else { return };
            state
                .clients
                .iter()
                .map(|(id, client)| {
                    (
                        id.clone(),
                        client.answers,
                        client.principal.clone(),
                        client.queue.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut resolved_resources: Option<
            Option<Vec<crate::units::u001::types::RemoteAccessResource>>,
        > = None;
        for (_, answers, principal, queue) in recipients {
            if !answers {
                if resolved_resources.is_none() {
                    let reader_args = frame
                        .args
                        .iter()
                        .cloned()
                        .map(ResourceArgument::Value)
                        .collect::<Vec<_>>();
                    resolved_resources =
                        Some(event_resources(frame.resources.as_ref(), &reader_args));
                }
                let Some(Some(resources)) = resolved_resources.as_ref() else {
                    continue;
                };
                let allowed = self.remote_access.as_ref().is_some_and(|access| {
                    access.decide(
                        &principal,
                        &format!("event:{}", frame.event),
                        resources,
                        None,
                    ) == RemoteAccessDecision::Allow
                });
                if !allowed {
                    continue;
                }
            }
            let _ = queue.push(wire.clone(), wire_bytes);
        }
    }

    fn start_remote_event(&self, mut invocation: TypertRemoteEventInvocation) {
        if invocation.event.is_empty() {
            invocation.continuation.reject(rejection(
                "TypeError",
                "typert gateway: Remote event name must be a nonempty string",
            ));
            return;
        }
        if invocation.agent_id.is_empty() {
            invocation.continuation.reject(rejection(
                "TypeError",
                "typert gateway: scoped Remote events require a non-empty Agent identity",
            ));
            return;
        }
        if invocation.context_released.is_cancelled() {
            invocation
                .continuation
                .resolve(TypertRemoteEventOutcome::Next);
            return;
        }
        let id = {
            let Ok(state) = self.state.lock() else {
                invocation.continuation.reject(rejection(
                    "Error",
                    "api gateway: Remote event state poisoned",
                ));
                return;
            };
            let mut id = uuid::Uuid::new_v4().to_string();
            while state.pending.contains_key(&id) {
                id = uuid::Uuid::new_v4().to_string();
            }
            id
        };
        let watcher_stop = CancelToken::new();
        let event = invocation.event.clone();
        let agent_id = invocation.agent_id.clone();
        let frame_value = json!({
            "type": "waterfall",
            "event": event,
            "eventId": id.clone(),
            "agentId": agent_id,
            "request": Value::Object(invocation.request),
        });
        let frame_bytes = json_frame_bytes(&frame_value);
        let mut pending = PendingEntry {
            event: invocation.event.clone(),
            agent_id: invocation.agent_id.clone(),
            frame: Arc::new(frame_value),
            frame_bytes,
            continuation: invocation.continuation,
            deliveries: HashSet::new(),
            watcher_stop: watcher_stop.clone(),
        };
        let clients = {
            let Ok(mut state) = self.state.lock() else {
                pending.continuation.reject(rejection(
                    "Error",
                    "api gateway: Remote event state poisoned",
                ));
                return;
            };
            if state.pending.len() >= MAX_PENDING_REMOTE_EVENTS
                || state.pending_bytes.saturating_add(frame_bytes) > MAX_PENDING_REMOTE_EVENT_BYTES
            {
                pending.continuation.reject(RemoteEventRejection {
                    name: "Error".to_owned(),
                    message: "typert gateway: forwarded Remote event broker is overloaded"
                        .to_owned(),
                    code: Some("gateway/event-overload".to_owned()),
                    details: None,
                });
                return;
            }
            state.pending_bytes = state.pending_bytes.saturating_add(frame_bytes);
            state.pending.insert(id.clone(), pending);
            state
                .clients
                .iter()
                .filter(|(_, client)| client.answers)
                .map(|(client_id, _)| client_id.clone())
                .collect::<Vec<_>>()
        };
        {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            for client_id in clients {
                deliver_pending_locked(&mut state, &id, &client_id);
            }
        }
        let broker = self.clone();
        let pending_id = id.clone();
        let context_released = invocation.context_released.clone();
        let signal = invocation.signal.clone();
        tokio::spawn(async move {
            let mut waits = vec![
                cancel_wait(context_released.clone()),
                cancel_wait(watcher_stop.clone()),
            ];
            if let Some(signal) = signal {
                waits.push(cancel_wait(signal));
            }
            let _ = futures::future::select_all(waits).await;
            if watcher_stop.is_cancelled() {
                return;
            }
            broker.cancel_remote_event(
                &pending_id,
                rejection(
                    "Error",
                    if context_released.is_cancelled() {
                        "typert gateway: Remote event Agent Context was released"
                    } else {
                        "typert gateway: Remote event was cancelled"
                    },
                ),
            );
        });
    }

    fn settle_remote_event(&self, event_id: &str, outcome: TypertRemoteEventOutcome) {
        let Some(mut pending) = self.finish_remote_event(event_id) else {
            return;
        };
        pending.continuation.resolve(outcome);
    }

    /// Cancel one pending event with a rejection. Public so cancellation-owning integration can forward disposal.
    pub fn cancel_remote_event(&self, event_id: &str, rejection: RemoteEventRejection) {
        let Some(mut pending) = self.finish_remote_event(event_id) else {
            return;
        };
        pending.continuation.reject(rejection);
    }

    fn finish_remote_event(&self, event_id: &str) -> Option<PendingEntry> {
        let (pending, cancellation_queues) = {
            let Ok(mut state) = self.state.lock() else {
                return None;
            };
            let pending = state.pending.remove(event_id)?;
            state.pending_bytes = state.pending_bytes.saturating_sub(pending.frame_bytes);
            let queues = pending
                .deliveries
                .iter()
                .filter_map(|client_id| {
                    if let Some(client) = state.clients.get_mut(client_id) {
                        client.deliveries.remove(event_id);
                        Some(client.queue.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            (pending, queues)
        };
        pending.watcher_stop.cancel("Remote event settled");
        let cancellation = json!({ "type": "cancel", "eventId": event_id });
        let cancellation_bytes = json_frame_bytes(&cancellation);
        let cancellation = Arc::new(cancellation);
        for queue in cancellation_queues {
            let _ = queue.push(cancellation.clone(), cancellation_bytes);
        }
        Some(pending)
    }

    fn close_remote_events(&self, rejection: RemoteEventRejection) {
        let (pending, clients) = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let pending = state
                .pending
                .drain()
                .map(|(id, pending)| (id, pending))
                .collect::<Vec<_>>();
            state.pending_bytes = 0;
            let clients = state
                .clients
                .drain()
                .map(|(_, client)| client)
                .collect::<Vec<_>>();
            (pending, clients)
        };
        for (id, mut pending) in pending {
            pending.watcher_stop.cancel("Remote event source closed");
            pending.continuation.reject(rejection.clone());
            let _ = id;
        }
        for client in clients {
            client.signal.cancel("Remote event source closed");
            client.queue.close();
        }
    }

    fn remove_remote_event_client(&self, client_id: &str) {
        let client = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let client = state.clients.remove(client_id);
            if client.is_some() {
                for pending in state.pending.values_mut() {
                    pending.deliveries.remove(client_id);
                }
            }
            client
        };
        if let Some(client) = client {
            client.signal.cancel("Remote event client removed");
        }
    }
}

fn deliver_pending_locked(state: &mut BrokerState, pending_id: &str, client_id: &str) {
    let Some(pending) = state.pending.get_mut(pending_id) else {
        return;
    };
    if pending.deliveries.contains(client_id) {
        return;
    }
    let frame = pending.frame.clone();
    let frame_bytes = pending.frame_bytes;
    let Some(client) = state.clients.get_mut(client_id) else {
        return;
    };
    if client.queue.push(frame, frame_bytes) {
        client.deliveries.insert(pending_id.to_owned());
        if let Some(pending) = state.pending.get_mut(pending_id) {
            pending.deliveries.insert(client_id.to_owned());
        } else {
            client.deliveries.remove(pending_id);
        }
    }
}

fn validate_event_stream_payload(payload: &Value) -> Result<(), RemoteFailure> {
    let valid = payload.as_object().is_some_and(|object| {
        object.len() == 1
            && object
                .get("args")
                .and_then(Value::as_object)
                .is_some_and(|args| args.is_empty())
    });
    if valid {
        Ok(())
    } else {
        Err(gateway_failure(
            "gateway/arguments-invalid",
            "forwarded Remote event stream requires an empty args object",
        ))
    }
}

fn gateway_failure(code: &str, message: &str) -> RemoteFailure {
    let mut details = Map::new();
    details.insert(
        "endpoint".to_owned(),
        Value::String(REMOTE_EVENT_STREAM_ENDPOINT.to_owned()),
    );
    RemoteFailure::with_details(
        code,
        format!("typert gateway: {REMOTE_EVENT_STREAM_ENDPOINT}: {message}"),
        details,
    )
}

fn rejection(name: &str, message: impl Into<String>) -> RemoteEventRejection {
    RemoteEventRejection {
        name: name.to_owned(),
        message: message.into(),
        code: None,
        details: None,
    }
}

fn cancel_wait(token: CancelToken) -> futures::future::BoxFuture<'static, ()> {
    async move {
        token.wait().await;
    }
    .boxed()
}

fn spawn_combined_cancel(target: CancelToken, sources: Vec<CancelToken>) {
    tokio::spawn(async move {
        let mut waits = sources.into_iter().map(cancel_wait).collect::<Vec<_>>();
        waits.push(cancel_wait(target.clone()));
        let _ = futures::future::select_all(waits).await;
        if !target.is_cancelled() {
            target.cancel("Remote event client lifetime ended");
        }
    });
}

/// Client event-generation stream. The first item is always `ready`; later items
/// are queued in push order. Dropping the stream is the half-close/detach path.
pub struct RemoteEventClientStream {
    broker: RemoteEventBroker,
    client_id: String,
    ready: Option<Value>,
    queue: RemoteEventQueue,
    lifetime: CancelToken,
}

impl futures::Stream for RemoteEventClientStream {
    type Item = Value;

    fn poll_next(
        mut self: Pin<&mut Self>,
        context: &mut TaskContext<'_>,
    ) -> Poll<Option<Self::Item>> {
        if let Some(ready) = self.ready.take() {
            return Poll::Ready(Some(ready));
        }
        if self.lifetime.is_cancelled() {
            return Poll::Ready(None);
        }
        match self.queue.poll_pop(context) {
            Poll::Ready(Some(frame)) => Poll::Ready(Some((*frame).clone())),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for RemoteEventClientStream {
    fn drop(&mut self) {
        self.broker.remove_remote_event_client(&self.client_id);
    }
}

/// Disposer returned for one registered event source. Dropping without awaiting
/// detaches the registration synchronously; [`Self::dispose`] also waits for its consumer.
pub struct RemoteEventSourceRegistration {
    id: String,
    broker: RemoteEventBroker,
    task: Option<JoinHandle<()>>,
}

impl RemoteEventSourceRegistration {
    /// Remove this exact source, cancel active streams, reject pending events, and wait for quiescence.
    pub async fn dispose(mut self) {
        self.detach();
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }

    fn detach(&mut self) {
        let removed = {
            let Ok(mut state) = self.broker.state.lock() else {
                return;
            };
            if state
                .registration
                .as_ref()
                .is_none_or(|registration| registration.id != self.id)
            {
                false
            } else if let Some(registration) = state.registration.take() {
                registration
                    .lifetime
                    .cancel("forwarded Remote event source was removed");
                true
            } else {
                false
            }
        };
        if removed {
            let rejection = rejection(
                "Error",
                "typert gateway: forwarded Remote event source was removed",
            );
            self.broker.close_remote_events(rejection);
        }
    }
}

impl Drop for RemoteEventSourceRegistration {
    fn drop(&mut self) {
        self.detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    fn broker_with_source() -> (RemoteEventBroker, RemoteEventSourceRegistration) {
        let broker = RemoteEventBroker::new(None);
        let registration = broker
            .register_remote_events(
                Arc::new(|_| {
                    futures::stream::pending::<Result<TypertRemoteEventDispatch, RemoteFailure>>()
                        .boxed()
                }),
                RemoteEventHostInfo {
                    home: "/tmp/dsh-memory-test".to_owned(),
                },
            )
            .expect("event source registers");
        (broker, registration)
    }

    fn open_owner(broker: &RemoteEventBroker) -> RemoteEventClientStream {
        broker
            .open_remote_events(&json!({"args":{}}), PeerScope::owner(), CancelToken::new())
            .expect("owner event stream opens")
    }

    #[tokio::test]
    async fn broker_broadcast_frames_are_shared_across_client_queues() {
        let (broker, _registration) = broker_with_source();
        let first = open_owner(&broker);
        let second = open_owner(&broker);
        broker.publish_notification("memory/shared", vec![json!({"value": 1})]);

        let shared = {
            let state = broker.state.lock().expect("broker state");
            let frames = state
                .clients
                .values()
                .map(|client| {
                    client
                        .queue
                        .state
                        .lock()
                        .expect("client queue")
                        .frames
                        .front()
                        .cloned()
                        .expect("broadcast queued")
                })
                .collect::<Vec<_>>();
            frames.len() == 2 && Arc::ptr_eq(&frames[0], &frames[1])
        };
        assert!(
            shared,
            "broadcast fanout must not deep-copy the frame per client"
        );
        drop(first);
        drop(second);
    }

    #[tokio::test]
    async fn broker_queue_count_overflow_closes_generation_without_unbounded_retention() {
        use futures::StreamExt;
        let (broker, _registration) = broker_with_source();
        let mut stream = open_owner(&broker);
        assert_eq!(stream.next().await.expect("ready frame")["type"], "ready");
        for index in 0..=MAX_REMOTE_EVENT_QUEUE_FRAMES {
            broker.publish_notification("memory/overflow", vec![json!(index)]);
        }

        let (closed, queued) = {
            let state = broker.state.lock().expect("broker state");
            let client = state.clients.values().next().expect("client");
            let queue = client.queue.state.lock().expect("client queue");
            (queue.closed, queue.frames.len())
        };
        assert!(closed);
        assert_eq!(queued, 0);

        assert!(
            stream.next().await.is_none(),
            "overload terminates the generation instead of continuing a partial event stream"
        );
    }

    #[tokio::test]
    async fn pending_waterfall_overflow_rejects_new_work_without_unbounded_retention() {
        let (broker, _registration) = broker_with_source();
        let mut receivers = Vec::new();
        for index in 0..MAX_PENDING_REMOTE_EVENTS {
            let (continuation, receiver) = RemoteEventContinuation::channel();
            receivers.push(receiver);
            broker.start_remote_event(TypertRemoteEventInvocation {
                event: format!("memory/pending-{index}"),
                request: Map::new(),
                agent_id: "agent".to_owned(),
                signal: None,
                context_released: CancelToken::new(),
                continuation,
            });
        }
        assert_eq!(
            broker.pending_remote_events().len(),
            MAX_PENDING_REMOTE_EVENTS
        );

        let (continuation, receiver) = RemoteEventContinuation::channel();
        broker.start_remote_event(TypertRemoteEventInvocation {
            event: "memory/pending-overflow".to_owned(),
            request: Map::new(),
            agent_id: "agent".to_owned(),
            signal: None,
            context_released: CancelToken::new(),
            continuation,
        });
        let rejection = receiver
            .await
            .expect("overload continuation settles")
            .expect_err("overload is an explicit rejection");
        assert_eq!(rejection.code.as_deref(), Some("gateway/event-overload"));
        assert_eq!(
            broker.pending_remote_events().len(),
            MAX_PENDING_REMOTE_EVENTS
        );
    }

    #[tokio::test]
    async fn broker_queue_byte_overflow_closes_before_retaining_oversized_frame() {
        use futures::StreamExt;
        let (broker, _registration) = broker_with_source();
        let mut stream = open_owner(&broker);
        assert_eq!(stream.next().await.expect("ready frame")["type"], "ready");
        broker.publish_notification(
            "memory/byte-overflow",
            vec![json!("x".repeat(MAX_REMOTE_EVENT_QUEUE_BYTES + 1))],
        );

        let (closed, queued, queued_bytes) = {
            let state = broker.state.lock().expect("broker state");
            let client = state.clients.values().next().expect("client");
            let queue = client.queue.state.lock().expect("client queue");
            (queue.closed, queue.frames.len(), queue.queued_bytes)
        };
        assert!(closed);
        assert_eq!(queued, 0);
        assert_eq!(queued_bytes, 0);
        assert!(stream.next().await.is_none());
    }
}
