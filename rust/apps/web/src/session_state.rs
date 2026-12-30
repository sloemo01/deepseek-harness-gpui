//! Passive Session state reads and quiescence waits for the worker
//! sessionController projection, assembled from the live-agent registry, the
//! persistence runtime, and the gateway broker exactly as the oracle's state
//! controller composes them.

use std::sync::Arc;

use dsh_api_session_controller::units::u002::error::RemoteError;
use dsh_api_session_controller::units::u002::lifecycle::CancellationToken;
use dsh_api_session_controller::units::u002::live::core_event_to_wire;
use dsh_api_session_controller::units::u002::state::{
    IdleOrStateChange, QueueMessage, SessionStateRuntime, pending_input_kind, queue_items,
};
use dsh_api_session_controller::units::u002::wire::{SessionEventEntry, SessionState, SessionWaitOutput};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::AgentLifecycleEdge;
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::broadcast;

use crate::backend::BrowserBackend;

/// Inspect only the requested suffix, converting only messages that will be returned.
pub(crate) fn bounded_assistant_output(
    events: &[EventEnvelope],
    after_seq: i64,
    through_seq: i64,
    max_messages: usize,
) -> Result<SessionWaitOutput, RemoteError> {
    let last = events.last().map(|event| event.seq.get() as i64).unwrap_or(-1);
    if through_seq > last {
        return Err(RemoteError::internal("Session history no longer covers the wait cursor"));
    }
    let mut records = Vec::new();
    let mut index = through_seq.min(events.len() as i64 - 1);
    while index > after_seq && index >= 0 {
        let event = &events[index as usize];
        if event.kind == "assistant/message" && event.surface_op.as_ref().and_then(Value::as_str) == Some("append") {
            if records.len() == max_messages {
                return Ok(SessionWaitOutput { records, truncated: true });
            }
            records.push(SessionEventEntry::event(core_event_to_wire(event)));
        }
        index -= 1;
    }
    Ok(SessionWaitOutput { records, truncated: false })
}

/// One invalidation hub per backend. Core observers cannot be removed, so the
/// hub subscribes exactly once at composition and republishes every
/// session-scoped invalidation on a broadcast channel; per-call runtimes
/// subscribe before their first read, exactly as the oracle arms
/// `nextStatePromise` before sampling.
pub struct SessionStateInvalidationHub {
    sender: broadcast::Sender<String>,
}

impl SessionStateInvalidationHub {
    /// Install the hub against the live registry: lifecycle edges invalidate
    /// directly, and each created agent carries status and durable-event
    /// observers for its lifetime. A lagged receiver counts as an
    /// invalidation, matching the oracle's conservative re-read.
    pub fn install(registry: dsh_core_agent::LiveAgentRegistry) -> Self {
        let (sender, _) = broadcast::channel(256);
        let hub = Self {
            sender: sender.clone(),
        };
        for agent in registry.list() {
            Self::observe_agent(&sender, &agent);
        }
        registry.observe_lifecycle(move |agent, edge| {
            let id = agent.id().to_string();
            if edge == AgentLifecycleEdge::Created {
                Self::observe_agent(&sender, &agent);
            }
            let _ = sender.send(id);
        });
        hub
    }

    fn observe_agent(sender: &broadcast::Sender<String>, agent: &Arc<dsh_core_agent::Agent>) {
        let id = agent.id().to_string();
        let status_sender = sender.clone();
        let status_id = id.clone();
        agent.observe_status(move |_| {
            let _ = status_sender.send(status_id.clone());
        });
        let event_sender = sender.clone();
        agent.session().observe(Arc::new(move |_| {
            let _ = event_sender.send(id.clone());
        }));
    }

    /// Subscribe one runtime. Receivers created after installation replay
    /// nothing, so the runtime must sample first and then decide whether an
    /// invalidation arrived during the sample — the oracle's exact ordering.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.sender.subscribe()
    }
}

/// Per-call runtime over the backend's live and cold planes.
pub struct BackendStateRuntime<'a> {
    backend: &'a BrowserBackend,
    invalidations: dsh_prelude::tokio::sync::Mutex<broadcast::Receiver<String>>,
}

impl<'a> BackendStateRuntime<'a> {
    pub fn new(backend: &'a BrowserBackend, invalidations: broadcast::Receiver<String>) -> Self {
        Self {
            backend,
            invalidations: dsh_prelude::tokio::sync::Mutex::new(invalidations),
        }
    }

    async fn next_invalidation(&self) {
        let mut receiver = self.invalidations.lock().await;
        loop {
            match receiver.recv().await {
                Ok(_) => return,
                Err(broadcast::error::RecvError::Lagged(_)) => return,
                Err(broadcast::error::RecvError::Closed) => {
                    // The hub never closes in production; fall back to a
                    // bounded wait so a torn-down hub cannot spin the caller.
                    dsh_prelude::tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    }

    fn live_state(&self, session_id: &str) -> Option<SessionState> {
        let agent = self
            .backend
            .live_agent_host()
            .live_registry()
            .get(&CoreSessionId::from(session_id))?;
        let header = agent.header();
        header.cwd.as_ref()?;
        let cursor = agent.event_count() as i64 - 1;
        let inbox = agent.inbox_state();
        let to_queue_message = |message: &dsh_core_agent::UserMessage| {
            let value = message.as_value();
            let source = value.get("source").cloned().unwrap_or(Value::Null);
            QueueMessage {
                id: value
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                user_authored: source.get("kind").and_then(Value::as_str) == Some("user"),
                rpc_id: source
                    .get("rpcId")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                content: value
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            }
        };
        let queue = queue_items(
            inbox.next_turn.iter().map(to_queue_message),
            inbox.next_step.iter().map(to_queue_message),
        );
        let mut pending_input = Vec::new();
        if let Some(broker) = self.backend.state_event_broker() {
            let mut seen = std::collections::HashSet::new();
            for pending in broker.pending_remote_events() {
                if pending.agent_id != session_id {
                    continue;
                }
                let kind = pending_input_kind(&pending.event);
                if seen.insert(pending.event.clone()) {
                    pending_input.push(kind);
                }
            }
        }
        Some(SessionState {
            cursor,
            active: true,
            running: agent.status() == AgentRuntimeStatus::Running,
            queue: Some(queue),
            pending_input,
        })
    }
}

#[async_trait]
impl<'a> SessionStateRuntime for BackendStateRuntime<'a> {
    async fn read_state(
        &self,
        session_id: &str,
        cancel: &CancellationToken,
    ) -> Result<SessionState, RemoteError> {
        cancel.check()?;
        if let Some(state) = self.live_state(session_id) {
            return Ok(state);
        }
        let cold = self
            .backend
            .with_session(session_id, |header, events| {
                let cursor = events.last().map(|event| event.seq.get() as i64).unwrap_or(-1);
                (header.cwd.is_some(), cursor)
            })
            .await;
        cancel.check()?;
        // Live-over-cold redirect: an attach during the cold read wins.
        if let Some(state) = self.live_state(session_id) {
            return Ok(state);
        }
        let cursor = match cold {
            Ok((true, cursor)) => cursor,
            _ => return Err(RemoteError::session_not_found(session_id)),
        };
        Ok(SessionState {
            cursor,
            active: false,
            running: false,
            queue: None,
            pending_input: Vec::new(),
        })
    }

    async fn wait_for_idle_or_state_change(
        &self,
        session_id: &str,
        cancel: &CancellationToken,
    ) -> Result<IdleOrStateChange, RemoteError> {
        let agent = self
            .backend
            .live_agent_host()
            .live_registry()
            .get(&CoreSessionId::from(session_id));
        let Some(agent) = agent else {
            // No live Agent: only invalidation can change the outcome.
            // The cancellation token still wins over a silent session.
            loop {
                dsh_prelude::tokio::select! {
                    _ = cancel.cancelled() => return Err(RemoteError::cancelled("wait cancelled")),
                    _ = self.next_invalidation() => return Ok(IdleOrStateChange::StateChanged),
                }
            }
        };
        let before = Arc::clone(&agent);
        // A receiver position snapshot: any invalidation queued from now on
        // means state-changed, even if the agent idles in the meantime.
        let idle = agent.when_idle();
        dsh_prelude::tokio::pin!(idle);
        loop {
            dsh_prelude::tokio::select! {
                _ = cancel.cancelled() => return Err(RemoteError::cancelled("wait cancelled")),
                _ = &mut idle => {
                    if self
                        .backend
                        .live_agent_host()
                        .live_registry()
                        .get(&CoreSessionId::from(session_id))
                        .is_some_and(|current| Arc::ptr_eq(&current, &before))
                        && self.invalidations.lock().await.len() == 0
                    {
                        return Ok(IdleOrStateChange::Idle);
                    }
                    return Ok(IdleOrStateChange::StateChanged);
                },
                _ = self.next_invalidation() => return Ok(IdleOrStateChange::StateChanged),
            }
        }
    }

    async fn assistant_output(
        &self,
        session_id: &str,
        after_seq: i64,
        through_seq: i64,
        max_messages: usize,
        cancel: &CancellationToken,
    ) -> Result<SessionWaitOutput, RemoteError> {
        cancel.check()?;
        self.backend
            .with_session(session_id, |_, events| {
                bounded_assistant_output(events, after_seq, through_seq, max_messages)
            })
            .await
            .map_err(|_| RemoteError::session_not_found(session_id))?
    }
}
