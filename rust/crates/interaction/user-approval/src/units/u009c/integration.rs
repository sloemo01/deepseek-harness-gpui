//! Production adapters between the approval capability and the native Agent,
//! Session, and tool-execution lanes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_cordis::js_bridge::{JsApprovalHandler, JsApprovalRequest};
use dsh_core::ids::{SessionId, ToolCallId};
use dsh_core::session_header::SessionOrigin;
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage as AgentUserMessage};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
use dsh_core_tools::units::u022b::{ApprovalService as ToolApprovalService, HarnessError};
use dsh_prelude::serde_json::Value;

use super::facades::{ApprovalAgent, ApprovalSession, ApprovalSessionEvent, AskingSubagent};
use super::request::ApprovalRequest as ServiceApprovalRequest;
use super::service::ApprovalService;
use super::types::{ApprovalOutcome, DisplayReason, UserApprovalMessage};

/// Live-session adapter used by [`ApprovalAgent`] for the native [`Agent`].
///
/// The wrapper intentionally has no durable state of its own: every read and
/// append is delegated to the canonical live Session at the moment of use.
#[derive(Clone)]
pub struct LiveApprovalSession {
    inner: LiveSession,
}

impl LiveApprovalSession {
    pub fn new(inner: LiveSession) -> Self {
        Self { inner }
    }
}

impl ApprovalSession for LiveApprovalSession {
    fn append(&self, kind: &str, data: Value) -> Result<(), anyhow::Error> {
        self.inner
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .map(|_| ())
            .map_err(anyhow::Error::msg)
    }

    fn snapshot_events(&self) -> Vec<ApprovalSessionEvent> {
        self.inner
            .events()
            .into_iter()
            .map(|event| ApprovalSessionEvent::new(event.kind, event.data))
            .collect()
    }
}

fn agent_message(message: UserApprovalMessage) -> Result<AgentUserMessage, anyhow::Error> {
    let value = serde_json::to_value(message)?;
    AgentUserMessage::from_value(value).map_err(anyhow::Error::msg)
}

/// See [`ApprovalAgent::subagent`].
pub fn asking_subagent(agent: &Agent, call: Option<&str>) -> Option<AskingSubagent> {
    let header = agent.header();
    let parent = header
        .parent_session
        .filter(|_| header.origin == Some(SessionOrigin::Subagent))?;
    let events = agent.events();
    let text = |data: &Value, field: &str| data[field].as_str().map(str::to_owned);
    let started = events
        .iter()
        .find(|event| event.kind == "subagent/descriptor")?;
    let asked = events.iter().rev().find(|event| {
        event.kind == "tool/call" && call.is_some_and(|call| event.data["callId"] == call)
    });
    let arguments = asked.and_then(|event| text(&event.data, "arguments"));
    let arguments: Option<Value> =
        arguments.and_then(|arguments| serde_json::from_str(&arguments).ok());
    Some(AskingSubagent {
        parent: parent.to_string(),
        title: text(&started.data, "label")?,
        command: arguments.and_then(|arguments| text(&arguments, "command")),
    })
}

impl ApprovalAgent for Agent {
    fn session(&self) -> Arc<dyn ApprovalSession> {
        Arc::new(LiveApprovalSession::new(Agent::session(self)))
    }

    fn inject_policy_notice(&self, message: UserApprovalMessage) -> Result<(), anyhow::Error> {
        self.inject(agent_message(message)?)
            .map_err(anyhow::Error::msg)
    }

    fn identity(&self) -> Option<String> {
        Some(Agent::id(self).to_string())
    }

    fn subagent(&self, call: Option<&str>) -> Option<AskingSubagent> {
        asking_subagent(self, call)
    }
}

/// Adapt the canonical approval service to the narrow approval seam consumed
/// by the tool-execution pipeline. No policy is duplicated here: audit,
/// turn-enclosure, session overrides, cancellation racing, and fail-closed
/// answerer normalization remain owned by [`ApprovalService`].
pub struct ToolPipelineApprovalService {
    inner: Arc<ApprovalService>,
}

impl ToolPipelineApprovalService {
    pub fn new(inner: Arc<ApprovalService>) -> Self {
        Self { inner }
    }

    pub fn inner(&self) -> Arc<ApprovalService> {
        self.inner.clone()
    }
}

fn outcome_for_tools(outcome: ApprovalOutcome) -> dsh_core_tools::units::u022b::ApprovalOutcome {
    match outcome {
        ApprovalOutcome::AllowedOnce => dsh_core_tools::units::u022b::ApprovalOutcome::AllowedOnce,
        ApprovalOutcome::Rejected => dsh_core_tools::units::u022b::ApprovalOutcome::Rejected,
        ApprovalOutcome::Cancelled => dsh_core_tools::units::u022b::ApprovalOutcome::Cancelled,
        ApprovalOutcome::Unavailable => dsh_core_tools::units::u022b::ApprovalOutcome::Unavailable,
    }
}

fn service_error(error: super::service::ApprovalRequestError) -> HarnessError {
    HarnessError {
        message: error.to_string(),
        code: None,
        name: Some("Error".into()),
        reason: None,
    }
}

/// Native owner for approval questions raised inside the isolated JavaScript
/// worker. The worker can carry only wire data, so this adapter resolves the
/// live native Agent by identity, restores a native cancellation signal, and
/// then re-enters the canonical [`ApprovalService`] unchanged.
pub struct JsApprovalBridgeHandler {
    approval: Arc<ApprovalService>,
    agents: LiveAgentRegistry,
    cancellations: Arc<Mutex<HashMap<String, tokio_util::sync::CancellationToken>>>,
}

impl JsApprovalBridgeHandler {
    pub fn new(approval: Arc<ApprovalService>, agents: LiveAgentRegistry) -> Self {
        Self {
            approval,
            agents,
            cancellations: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

/// RAII owner of one live cancellation entry. The map is bounded by the
/// number of in-flight questions only because removal is guaranteed here:
/// settling, early returns, and callers dropping the future all drop this
/// guard. A poisoned mutex degrades to a retained entry rather than a panic
/// inside `Drop`, which could abort the process during unwinding.
struct CancellationEntryGuard {
    cancellations: Arc<Mutex<HashMap<String, tokio_util::sync::CancellationToken>>>,
    request_id: String,
}

impl Drop for CancellationEntryGuard {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.cancellations.lock() {
            entries.remove(&self.request_id);
        }
    }
}

impl JsApprovalHandler for JsApprovalBridgeHandler {
    fn request(
        &self,
        request: JsApprovalRequest,
    ) -> futures::future::BoxFuture<'static, Result<String, String>> {
        let approval = self.approval.clone();
        let agent = self.agents.get(&SessionId::from(request.agent_id.clone()));
        // Register cancellation BEFORE returning the future: a `cancel` for
        // this exact request id can arrive before the first poll, and a token
        // inserted inside the async block would miss it and hang the question.
        let token = tokio_util::sync::CancellationToken::new();
        self.cancellations
            .lock()
            .expect("js approval cancellations poisoned")
            .insert(request.request_id.clone(), token.clone());
        // The guard is captured by the future rather than constructed inside
        // it, so even a never-polled future releases its entry on drop.
        let guard = CancellationEntryGuard {
            cancellations: self.cancellations.clone(),
            request_id: request.request_id.clone(),
        };
        Box::pin(async move {
            let Some(agent) = agent else {
                return Ok("unavailable".to_owned());
            };
            let mut service_request =
                ServiceApprovalRequest::new(agent as Arc<dyn ApprovalAgent>, request.tool_name)
                    .with_signal(token);
            if let Some(call_id) = request.call_id {
                service_request = service_request.with_call_id(ToolCallId::from(call_id));
            }
            if let Some(reason) = request.reason {
                service_request = service_request.with_reason(reason);
            }
            if let Some(display_reason) = request
                .display_reason
                .and_then(|value| serde_json::from_value::<DisplayReason>(value).ok())
            {
                service_request = service_request.with_display_reason(display_reason);
            }
            let outcome = approval
                .request(service_request)
                .await
                .map(|outcome| outcome.as_str().to_owned())
                .unwrap_or_else(|_| "unavailable".to_owned());
            drop(guard);
            Ok(outcome)
        })
    }

    fn cancel(&self, request_id: &str) {
        if let Some(token) = self
            .cancellations
            .lock()
            .expect("js approval cancellations poisoned")
            .get(request_id)
        {
            token.cancel();
        }
    }
}

impl ToolApprovalService for ToolPipelineApprovalService {
    fn request<'a>(
        &'a self,
        request: dsh_core_tools::units::u022b::ApprovalRequest,
    ) -> dsh_core_tools::units::u022b::BoxFuture<
        'a,
        Result<dsh_core_tools::units::u022b::ApprovalOutcome, HarnessError>,
    > {
        Box::pin(async move {
            let agent: Arc<dyn ApprovalAgent> = request.agent.clone();
            let mut service_request = ServiceApprovalRequest::new(agent, request.tool_name)
                .with_call_id(ToolCallId::from(request.call_id))
                .with_shared_signal(Arc::new(request.signal));
            if let Some(reason) = request.reason {
                service_request = service_request.with_reason(reason);
            }
            if let Some(display_reason) = request
                .display_reason
                .and_then(|value| serde_json::from_value::<DisplayReason>(value).ok())
            {
                service_request = service_request.with_display_reason(display_reason);
            }
            self.inner
                .request(service_request)
                .await
                .map(outcome_for_tools)
                .map_err(service_error)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;

    fn live_agent() -> Arc<Agent> {
        let session =
            LiveSession::new(SessionHeader::new(SessionId::new(), 1), Vec::new()).unwrap();
        Agent::compose(session, AgentOptions::default()).unwrap()
    }

    #[test]
    fn native_agent_session_adapter_commits_and_replays_events() {
        let agent = live_agent();
        agent
            .append_event("turn/start", serde_json::json!({"turn":1}))
            .unwrap();
        let approval_agent: Arc<dyn ApprovalAgent> = agent.clone();
        approval_agent
            .session()
            .append("approval/policy", serde_json::json!({"policy":"never"}))
            .unwrap();
        let events = approval_agent.session().snapshot_events();
        assert!(events.iter().any(|event| event.kind == "approval/policy"));
    }

    #[test]
    fn native_agent_adapter_injects_policy_notice_into_pending_inbox() {
        let agent = live_agent();
        let approval_agent: Arc<dyn ApprovalAgent> = agent.clone();
        approval_agent
            .inject_policy_notice(super::super::types::create_policy_switch_message(
                "policy changed",
            ))
            .unwrap();
        let pending = approval_agent_message_ids(agent);
        assert_eq!(pending.len(), 1);
    }

    fn approval_agent_message_ids(agent: Arc<Agent>) -> Vec<String> {
        agent
            .inbox_state()
            .next_step
            .iter()
            .map(|message| message.id().to_owned())
            .collect()
    }

    fn bridge_fixture() -> (JsApprovalBridgeHandler, Arc<Agent>) {
        let agents = LiveAgentRegistry::new();
        let agent = live_agent();
        agent
            .append_event("turn/start", serde_json::json!({"turn":1}))
            .unwrap();
        agents.register(agent.clone()).unwrap();
        (
            JsApprovalBridgeHandler::new(Arc::new(ApprovalService::default()), agents),
            agent,
        )
    }

    fn js_request(request_id: &str, agent: &Arc<Agent>) -> JsApprovalRequest {
        JsApprovalRequest {
            request_id: request_id.to_owned(),
            agent_id: agent.id().to_string(),
            tool_name: "echo".to_owned(),
            call_id: None,
            reason: None,
            display_reason: None,
        }
    }

    /// A cancel notification can reach the host before the returned future is
    /// first polled (the worker round-trips asynchronously). Registration is
    /// synchronous, so the question still settles cancelled rather than
    /// hanging for an answerer that never comes.
    #[tokio::test]
    async fn cancel_before_first_poll_still_settles_cancelled() {
        let (handler, agent) = bridge_fixture();
        let pending = handler.request(js_request("req-pre-poll", &agent));
        handler.cancel("req-pre-poll");
        assert_eq!(pending.await.unwrap(), "cancelled");
        assert!(
            handler.cancellations.lock().unwrap().is_empty(),
            "settled questions release their cancellation entry"
        );
    }

    /// Memory boundedness: an abandoned question (the worker vanished and the
    /// caller dropped the future without polling) must not retain its
    /// cancellation entry forever.
    #[tokio::test]
    async fn dropped_future_releases_cancellation_entry() {
        let (handler, agent) = bridge_fixture();
        let pending = handler.request(js_request("req-dropped", &agent));
        assert_eq!(handler.cancellations.lock().unwrap().len(), 1);
        drop(pending);
        assert!(
            handler.cancellations.lock().unwrap().is_empty(),
            "abandoned questions release their cancellation entry"
        );
    }

    /// The bridge re-enters the canonical service, so the durable audit pair
    /// is written for worker-projected questions exactly as for native ones.
    #[tokio::test]
    async fn worker_questions_still_write_the_audit_pair() {
        let (handler, agent) = bridge_fixture();
        let outcome = handler
            .request(js_request("req-audited", &agent))
            .await
            .unwrap();
        assert_eq!(outcome, "unavailable");
        let approval_agent: Arc<dyn ApprovalAgent> = agent.clone();
        let events = approval_agent.session().snapshot_events();
        let kinds: Vec<&str> = events
            .iter()
            .filter(|event| event.kind.starts_with("approval/"))
            .map(|event| event.kind.as_str())
            .collect();
        assert_eq!(kinds, ["approval/asked", "approval/decided"]);
    }
}
