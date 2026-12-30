//! Plugin listeners for one live agent's loop events.
//!
//! Every hook and event is sent only while a plugin listens to it. Hooks carry
//! the Session events the worker has not seen, so a listener reads a current
//! log; plain events keep their order through one queue per agent.

use std::sync::{Arc, Mutex, Weak};

use dsh_compaction_compaction_basic::units::u032a::{CancellationToken as CompactToken, HarnessError, Session, SummaryRecovery};
use dsh_cordis::js_bridge::{JsBridge, JsBridgeError};
use dsh_core_agent::{Agent, InboxNotification};
use dsh_core_agent_loop::{
    BeforeResend, Cancellation, Failure, ModelRoute, RequestErrorAction, RequestErrorHookInput,
    RequestFinishHookInput, RequestFinishRetry, RequestHookInput, TurnError, TurnStoppingHookInput,
};
use dsh_prelude::{
    async_trait,
    futures::future::BoxFuture,
    serde_json::{self, Value, json},
    tokio::{self, sync::mpsc},
    tracing, uuid,
};

use super::compaction::SignalSlot;
use super::composer::{
    AgentHookDispatcher, AssistantFrameHub, HookRegistration, JsSessionCursor, RequestErrorListener,
    RequestErrorNext, RequestFinishListener, RequestListener, RequestNext, TurnStoppingListener, worker_restarted,
};

const REQUEST: &str = "agent/request";
const REQUEST_ERROR: &str = "agent/request-error";
const REQUEST_FINISH: &str = "agent/request-finish";
/// Not a plugin event: the worker runs the `beforeResend` a listener handed it.
const BEFORE_RESEND: &str = "agent/request-finish:before-resend";
const TURN_STOPPING: &str = "agent/turn-stopping";
const SESSION_EVENT: &str = "session/event";
const SUMMARY_ERROR: &str = "compaction/summary-error";

/// Most queued events one push carries.
const BATCH: usize = 256;

#[derive(Clone)]
pub(super) struct JsLoopHooks {
    bridge: Arc<dyn JsBridge>,
    agent: Arc<Agent>,
    mirror: Arc<JsSessionCursor>,
}

impl JsLoopHooks {
    pub(super) fn new(bridge: Arc<dyn JsBridge>, agent: Arc<Agent>, mirror: Arc<JsSessionCursor>) -> Self {
        Self { bridge, agent, mirror }
    }

    async fn run(
        &self,
        name: &str,
        facts: Value,
        fallback: Value,
        signal: &Cancellation,
    ) -> Result<Value, Failure> {
        let mut retried = false;
        loop {
            let generation = self.bridge.worker_generation();
            let (suffix, end) = self.mirror.tail(&self.agent, generation)?;
            let mut input = facts.clone();
            input["agentId"] = self.agent.id().as_str().into();
            input["sessionEvents"] = suffix.session_events.into();
            let id = uuid::Uuid::new_v4().to_string();
            let call = self.bridge.invoke_waterfall(&id, name, input, fallback.clone(), None);
            tokio::pin!(call);
            let outcome = tokio::select! {
                outcome = &mut call => outcome,
                _ = signal.cancelled() => {
                    let _ = self.bridge.abort_invocation(&id, None).await;
                    call.await
                }
            };
            // A worker that restarted meanwhile starts without this log.
            let restarted = self.bridge.worker_generation() != generation;
            match outcome {
                Ok(value) => {
                    if !restarted {
                        self.mirror.sent(generation, end);
                    }
                    return Ok(value);
                }
                Err(error) if !retried && (restarted || worker_restarted(&error)) => retried = true,
                Err(error) => return Err(hook_failure(name, error)),
            }
        }
    }
}

pub(super) fn hook_failure(name: &str, error: JsBridgeError) -> Failure {
    match error {
        JsBridgeError::CallbackFailed { message, identity } => {
            let (error_name, code) = match identity {
                Some((error_name, code)) => (Some(error_name), code),
                None => (None, "UNKNOWN".to_owned()),
            };
            let mut failure = Failure::new(code, message);
            failure.name = error_name;
            failure
        }
        error => Failure::new("JS_HOOK_FAILED", format!("{name} plugin hook failed: {error}")),
    }
}

#[async_trait]
impl RequestListener for JsLoopHooks {
    async fn call(&self, input: RequestHookInput, next: RequestNext) -> Result<ModelRoute, Failure> {
        let proposed = next.run().await?;
        if !self.bridge.listens_to(REQUEST) {
            return Ok(proposed);
        }
        let invalid = |error: serde_json::Error| {
            Failure::new("JS_HOOK_FAILED", format!("invalid {REQUEST} configuration: {error}"))
        };
        let config = self
            .run(
                REQUEST,
                json!({ "turn": input.position.turn, "step": input.position.step }),
                serde_json::to_value(&proposed).map_err(invalid)?,
                &input.signal,
            )
            .await?;
        serde_json::from_value(config).map_err(invalid)
    }
}

#[async_trait]
impl RequestErrorListener for JsLoopHooks {
    async fn call(
        &self,
        input: RequestErrorHookInput,
        next: RequestErrorNext,
    ) -> Result<Option<RequestErrorAction>, Failure> {
        let downstream = next.run().await?;
        if downstream.is_some() || !self.bridge.listens_to(REQUEST_ERROR) {
            return Ok(downstream);
        }
        let mut facts = json!({
            "turn": input.position.turn,
            "step": input.position.step,
            "provider": input.provider,
            "failure": input.failure,
        });
        if let Some(policy) = input.retry_policy {
            facts["retryPolicy"] = policy;
        }
        let action = self.run(REQUEST_ERROR, facts, Value::Null, &input.signal).await?;
        Ok((action["kind"] == "retry").then_some(RequestErrorAction::Retry))
    }
}

#[async_trait]
impl RequestFinishListener for JsLoopHooks {
    async fn call(&self, input: RequestFinishHookInput) -> Result<Option<RequestFinishRetry>, Failure> {
        if !self.bridge.listens_to(REQUEST_FINISH) {
            return Ok(None);
        }
        let mut facts = json!({
            "turn": input.position.turn,
            "step": input.position.step,
            "attemptId": input.attempt_id,
            "config": input.config,
            "reason": input.reason,
        });
        if let Some(usage) = input.usage {
            facts["usage"] = json!(usage);
        }
        facts["startTime"] = input.start_time.into();
        facts["endTime"] = input.end_time.into();
        if let Some(policy) = input.retry_policy {
            facts["retryPolicy"] = policy;
        }
        let action = self.run(REQUEST_FINISH, facts, Value::Null, &input.signal).await?;
        if action["kind"] != "retry" {
            return Ok(None);
        }
        let before_resend = (action["beforeResend"] == true).then(|| {
            let (hooks, signal) = (self.clone(), input.signal.clone());
            Box::new(move |send: bool| {
                Box::pin(async move {
                    if send {
                        hooks.run(BEFORE_RESEND, json!({ "run": true }), Value::Null, &signal).await?;
                    } else {
                        let id = uuid::Uuid::new_v4().to_string();
                        let input = json!({ "agentId": hooks.agent.id().as_str(), "run": false });
                        let dropped = hooks.bridge.invoke_waterfall(&id, BEFORE_RESEND, input, Value::Null, None);
                        if let Err(error) = dropped.await {
                            tracing::debug!(%error, "a stopped retry was not dropped");
                        }
                    }
                    Ok(())
                }) as BoxFuture<'static, Result<(), Failure>>
            }) as BeforeResend
        });
        Ok(Some(RequestFinishRetry { before_resend }))
    }
}

#[async_trait]
impl TurnStoppingListener for JsLoopHooks {
    async fn call(&self, input: TurnStoppingHookInput) -> Result<(), Failure> {
        if self.bridge.listens_to(TURN_STOPPING) {
            self.run(TURN_STOPPING, json!({ "turn": input.turn }), Value::Null, &input.signal)
                .await?;
        }
        Ok(())
    }
}

/// `compaction/summary-error`: a plugin may change the input of a summary that
/// failed, after the Host's own recovery had nothing to change.
pub(super) struct SummaryErrorHook {
    pub(super) first: Arc<dyn SummaryRecovery>,
    pub(super) hooks: JsLoopHooks,
    pub(super) signal: SignalSlot,
}

#[async_trait]
impl SummaryRecovery for SummaryErrorHook {
    async fn recover(
        &self,
        error: &HarnessError,
        session: &Session,
        source_event_seqs: &[i64],
        signal: Option<&CompactToken>,
    ) -> Result<bool, HarnessError> {
        if self.first.recover(error, session, source_event_seqs, signal).await? {
            return Ok(true);
        }
        if !self.hooks.bridge.listens_to(SUMMARY_ERROR) {
            return Ok(false);
        }
        let mut facts = json!({ "message": error.message });
        if let Some(code) = &error.code {
            facts["code"] = json!(code);
        }
        if let Some(count) = error.offload_images {
            facts["offloadImages"] = json!(count);
        }
        if let Some(thrown) = &error.thrown {
            facts["thrown"] = json!(thrown);
        }
        let input = json!({ "sourceEventSeqs": source_event_seqs, "error": facts });
        let answer = self
            .hooks
            .run(SUMMARY_ERROR, input, Value::Bool(false), &self.signal.get())
            .await
            .map_err(|failure| HarnessError::new(failure.message, failure.code))?;
        let recovered = answer == true;
        if recovered {
            session.sync();
        }
        Ok(recovered)
    }
}

/// One event for the worker. A `session/event` carries no payload: the queue
/// sends whatever part of the log the worker is missing.
struct QueuedEvent {
    name: &'static str,
    payload: Value,
    _session_wake: Option<Arc<()>>,
}

#[derive(Clone)]
struct AgentEventQueue {
    sender: mpsc::UnboundedSender<QueuedEvent>,
    session_tail: Arc<Mutex<Weak<()>>>,
}

impl AgentEventQueue {
    fn channel() -> (Self, mpsc::UnboundedReceiver<QueuedEvent>) {
        let (sender, events) = mpsc::unbounded_channel();
        (Self { sender, session_tail: Arc::default() }, events)
    }

    fn send(&self, name: &'static str, payload: Value) {
        let mut tail = self.session_tail.lock().expect("agent event queue poisoned");
        let wake = if name == SESSION_EVENT {
            if tail.upgrade().is_some() {
                return;
            }
            let wake = Arc::new(());
            *tail = Arc::downgrade(&wake);
            Some(wake)
        } else {
            // Other events remain FIFO boundaries, with all their data intact.
            *tail = Weak::new();
            None
        };
        let _ = self.sender.send(QueuedEvent { name, payload, _session_wake: wake });
    }
}

/// Ordered delivery of one agent's plain events to plugins.
#[derive(Clone)]
struct JsAgentEvents {
    bridge: Arc<dyn JsBridge>,
    queue: AgentEventQueue,
}

impl JsAgentEvents {
    fn start(hooks: &JsLoopHooks) -> Option<Self> {
        let runtime = tokio::runtime::Handle::try_current().ok()?;
        let (queue, events) = AgentEventQueue::channel();
        runtime.spawn(deliver(
            hooks.bridge.clone(),
            Arc::downgrade(&hooks.agent),
            hooks.mirror.clone(),
            events,
        ));
        Some(Self { bridge: hooks.bridge.clone(), queue })
    }

    fn send(&self, name: &'static str, payload: impl FnOnce() -> Value) {
        if self.bridge.listens_to(name) {
            self.queue.send(name, payload());
        }
    }
}

async fn deliver(
    bridge: Arc<dyn JsBridge>,
    agent: Weak<Agent>,
    mirror: Arc<JsSessionCursor>,
    mut events: mpsc::UnboundedReceiver<QueuedEvent>,
) {
    let mut batch = Vec::new();
    while events.recv_many(&mut batch, BATCH).await > 0 {
        let Some(agent) = agent.upgrade() else { return };
        let mut pending = batch.drain(..).peekable();
        while let Some(event) = pending.next() {
            let name = event.name;
            if name == SESSION_EVENT {
                // A commit after this point needs its own wake if it misses this read.
                drop(event);
                while pending.next_if(|event| event.name == SESSION_EVENT).is_some() {}
                push_session(bridge.as_ref(), &agent, &mirror).await;
                continue;
            }
            let mut items = vec![event.payload];
            while let Some(event) = pending.next_if(|event| event.name == name) {
                items.push(event.payload);
            }
            let args = json!({ "name": name, "agentId": agent.id().as_str(), "items": items });
            bridge.push_event("host/event", args).await;
        }
    }
}

async fn push_session(bridge: &dyn JsBridge, agent: &Agent, mirror: &JsSessionCursor) {
    // The second pass serves a worker that restarted to receive the first.
    for _ in 0..2 {
        let generation = bridge.worker_generation();
        let (suffix, end) = match mirror.tail(agent, generation) {
            Ok((suffix, end)) => (suffix.session_events, end),
            Err(error) => {
                tracing::warn!(%error, "session events could not be sent to plugins");
                return;
            }
        };
        if suffix.is_empty() {
            return;
        }
        let args = json!({
            "name": SESSION_EVENT,
            "agentId": agent.id().as_str(),
            "sessionEvents": suffix,
        });
        bridge.push_event("host/event", args).await;
        if bridge.worker_generation() == generation {
            mirror.sent(generation, end);
            return;
        }
    }
}

/// Connect one agent's loop to the plugin worker. The registrations end the
/// hooks when dropped; the observers live as long as the agent.
pub(super) fn install(
    bridge: Arc<dyn JsBridge>,
    agent: &Arc<Agent>,
    mirror: Arc<JsSessionCursor>,
    hooks: &AgentHookDispatcher,
    frames: &AssistantFrameHub,
) -> Vec<HookRegistration> {
    let listener = JsLoopHooks::new(bridge, agent.clone(), mirror);
    if let Some(events) = JsAgentEvents::start(&listener) {
        observe(events, agent, frames);
    }
    let scope = Some(agent.scope_key());
    let listener = Arc::new(listener);
    vec![
        hooks.register_request(scope.clone(), listener.clone()),
        hooks.register_request_error(scope.clone(), listener.clone()),
        hooks.register_request_finish(scope.clone(), listener.clone()),
        hooks.register_turn_stopping(scope, listener),
    ]
}

fn observe(events: JsAgentEvents, agent: &Arc<Agent>, frames: &AssistantFrameHub) {
    let status = events.clone();
    let observed = Arc::downgrade(agent);
    // The turn tells the worker whether a plugin's own message told it before.
    agent.observe_status(move |state| status.send("agent/status", || {
        let turn = observed.upgrade().map(|agent| {
            agent.active_turn().unwrap_or_else(|| agent.turn_boundary().last_turn)
        });
        json!({ "status": state, "turn": turn })
    }));
    let inbox = events.clone();
    agent.observe_inbox(move |change| match change {
        InboxNotification::Claimed { message, turn } => inbox.send("agent/inbox/claimed", || {
            json!({ "message": message.as_value(), "turn": turn })
        }),
        InboxNotification::Discarded(message) => {
            inbox.send("agent/inbox/discarded", || json!({ "message": message.as_value() }));
        }
        InboxNotification::Inserted(_) => {}
    });
    let stream = events.clone();
    frames.observe(move |frame| {
        stream.send("agent/assistant-stream", || json!({ "frame": frame }));
    });
    let errors = events.clone();
    frames.observe_errors(move |turn, error| {
        errors.send("agent/error", || {
            let step = match error {
                TurnError::Work { position, .. } => position.step,
                _ => 0,
            };
            json!({ "turn": turn, "step": step, "error": { "message": error.to_string() } })
        });
    });
    agent.session().observe(Arc::new(move |_| events.send(SESSION_EVENT, || Value::Null)));
}

#[cfg(test)]
#[path = "js_hooks_tests.rs"]
mod tests;
