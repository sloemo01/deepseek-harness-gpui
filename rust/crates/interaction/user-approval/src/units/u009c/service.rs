//! Approval service: policy gate, scoped answerer dispatch, cancellation, and
//! turn-enclosed audit pairing.
//!
//! Rust migration of `packages/interaction/user-approval/src/index.ts`.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::anyhow;
use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, WaterfallCall,
};
use dsh_cordis::{Context, ContextError, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_prelude::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::facades::{ApprovalAgent, ApprovalSession};
use super::projection::approval_state_of;
use super::registry::{
    AnswererResponse, ApprovalAnswerer, ApprovalAnswererRegistry, answerer_fn,
    normalize_answerer_result,
};
use super::request::ApprovalRequest;
use super::types::{
    APPROVAL_POLICIES, ASK_SENTENCE, ApprovalAskedPayload, ApprovalDecidedPayload, ApprovalOutcome,
    ApprovalPolicy, ApprovalPolicyPayload, ApprovalPolicySource, ApprovalRequestId, NEVER_SENTENCE,
    create_policy_switch_message, policy_switch_notice,
};

/// System-prompt context contribution name used by the oracle.
pub const APPROVAL_SYSTEM_PROMPT_CONTEXT_NAME: &str = "approval:policy";

/// The `APPROVAL_POLICY` order slot from `packages/core/system-prompt`.
pub const APPROVAL_SYSTEM_PROMPT_ORDER: u32 = 115;

const OUTSIDE_OPEN_TURN_MESSAGE: &str = "approval.request() outside an open turn: the approval/asked + approval/decided audit pair must be turn-enclosed (a bare event between turns is crash-tail garbage on reload). Ask from inside the turn that needs the decision.";

/// Plugin config input. The field is optional in the public contract; the
/// TypeScript schema fills `ask` during plugin-config parsing, while the
/// service's effective-policy fallback still treats a manually supplied bare
/// config as `ask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalConfig {
    #[serde(default = "default_policy", skip_serializing_if = "Option::is_none")]
    pub policy: Option<ApprovalPolicy>,
}

const fn default_policy() -> Option<ApprovalPolicy> {
    Some(ApprovalPolicy::Ask)
}

impl Default for ApprovalConfig {
    fn default() -> Self {
        Self {
            policy: default_policy(),
        }
    }
}

/// Failure returned for an untrusted policy string outside the closed
/// vocabulary. The display text intentionally matches the TypeScript TypeError.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidApprovalPolicy;

impl fmt::Display for InvalidApprovalPolicy {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("approval policy must be one of \"ask\" or \"never\"")
    }
}

impl std::error::Error for InvalidApprovalPolicy {}

/// Parse a runtime/wire policy string against the closed vocabulary.
pub fn parse_approval_policy(value: &str) -> Result<ApprovalPolicy, InvalidApprovalPolicy> {
    ApprovalPolicy::parse(value).ok_or(InvalidApprovalPolicy)
}

fn payload_value<T: Serialize>(payload: &T) -> Value {
    // These payload types contain only strings, enums, and option fields; their
    // serialization is infallible. Keeping the expectation local avoids adding
    // a serialization failure mode the JavaScript object append does not have.
    serde_json::to_value(payload).expect("approval Session payload serialization is infallible")
}

fn append_payload<T: Serialize>(
    session: &dyn ApprovalSession,
    kind: &str,
    payload: &T,
) -> Result<(), anyhow::Error> {
    session.append(kind, payload_value(payload))
}

/// Append the sole durable representation of a session policy override.
///
/// Rust's closed enum already validates the value at type-checking time;
/// append failures propagate unchanged through the facade.
pub fn set_approval_policy(
    session: &dyn ApprovalSession,
    policy: ApprovalPolicy,
) -> Result<(), anyhow::Error> {
    set_approval_policy_with_source(session, policy, None)
}

/// Append a policy override with the contract's optional delegation marker.
pub fn set_approval_policy_with_source(
    session: &dyn ApprovalSession,
    policy: ApprovalPolicy,
    source: Option<ApprovalPolicySource>,
) -> Result<(), anyhow::Error> {
    append_payload(
        session,
        "approval/policy",
        &ApprovalPolicyPayload { policy, source },
    )
}

/// Runtime-validation form for untrusted policy strings: validate before the
/// log changes, then append the durable record.
pub fn set_approval_policy_untrusted(
    session: &dyn ApprovalSession,
    policy: &str,
) -> Result<(), anyhow::Error> {
    let policy = parse_approval_policy(policy).map_err(|error| anyhow!(error))?;
    set_approval_policy(session, policy)
}

/// Errors of [`ApprovalService::request`]. An append failure is propagated as
/// the underlying failure; `OutsideOpenTurn` uses the oracle's exact message.
#[derive(Debug)]
pub enum ApprovalRequestError {
    OutsideOpenTurn,
    Append {
        kind: &'static str,
        source: anyhow::Error,
    },
}

impl ApprovalRequestError {
    fn append(kind: &'static str, source: anyhow::Error) -> Self {
        Self::Append { kind, source }
    }

    pub fn audit_kind(&self) -> Option<&'static str> {
        match self {
            Self::OutsideOpenTurn => None,
            Self::Append { kind, .. } => Some(kind),
        }
    }
}

impl fmt::Display for ApprovalRequestError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideOpenTurn => output.write_str(OUTSIDE_OPEN_TURN_MESSAGE),
            // The oracle rejects with the original append failure object rather
            // than wrapping it in a new diagnostic.
            Self::Append { source, .. } => fmt::Display::fmt(source, output),
        }
    }
}

impl std::error::Error for ApprovalRequestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::OutsideOpenTurn => None,
            Self::Append { source, .. } => Some(source.as_ref()),
        }
    }
}

/// Host runtime-context contribution derived from the complete current policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApprovalSystemPromptContext {
    pub name: &'static str,
    pub order: u32,
    pub text: &'static str,
}

/// Approval service applying session policy before answerers and logging every
/// ask/outcome pair to the requesting session.
pub struct ApprovalService {
    config: ApprovalConfig,
    answerers: Arc<ApprovalAnswererRegistry>,
    waits: Mutex<Option<WaitListener>>,
}

/// Told the id of a chat that starts to wait for the user. What it returns is
/// called once when the wait ends, with whether it was broken off.
pub type WaitListener = Arc<dyn Fn(&str) -> WaitEnd + Send + Sync>;
pub type WaitEnd = Box<dyn FnOnce(bool) + Send>;

/// One wait for the user. Dropping it says that the wait was broken off.
pub struct Waiting(Option<WaitEnd>);

impl Waiting {
    pub fn over(mut self, cancelled: bool) {
        if let Some(end) = self.0.take() {
            end(cancelled);
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(end) = self.0.take() {
            end(true);
        }
    }
}

impl ApprovalService {
    pub fn new(config: ApprovalConfig) -> Self {
        Self {
            config,
            answerers: Arc::new(ApprovalAnswererRegistry::new()),
            waits: Mutex::new(None),
        }
    }

    pub fn with_answerer_registry(
        config: ApprovalConfig,
        answerers: Arc<ApprovalAnswererRegistry>,
    ) -> Self {
        Self { config, answerers, waits: Mutex::new(None) }
    }

    pub fn set_wait_listener(&self, listener: WaitListener) {
        *self.waits.lock().unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    /// Say that `chat` now waits for the user. Also for questions that DSH
    /// asks without this service.
    pub fn waiting(&self, chat: Option<String>) -> Option<Waiting> {
        let listener = self.waits.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
        Some(Waiting(Some(listener(&chat?))))
    }

    pub fn config(&self) -> ApprovalConfig {
        self.config
    }

    /// The native answerer registry replacing Cordis' dynamic waterfall bus in
    /// the Rust migration. Consumers still register scoped or global listeners.
    pub fn answerers(&self) -> Arc<ApprovalAnswererRegistry> {
        self.answerers.clone()
    }

    /// Register one answerer as a reversible Cordis effect on its owning plugin
    /// activation. This is the effect-correct integration path; direct use of
    /// the registry's returned disposer remains available outside Cordis.
    pub fn on_answerer(
        self: &Arc<Self>,
        ctx: &Context,
        scope: Option<&Arc<dyn ApprovalAgent>>,
        prepend: bool,
        listener: ApprovalAnswerer,
    ) -> Result<(), ContextError> {
        let dispose = self.answerers.register(scope, prepend, listener);
        ctx.effect(move || async move {
            dispose();
        })
    }

    /// Ask the composed answerers to decide one readonly same-process request.
    ///
    /// The audit pair is turn-enclosed. The answerer phase always produces an
    /// outcome: cancellation wins the race, missing/throwing/rogue answerers
    /// fail closed as `unavailable`, and the `never` policy rejects before any
    /// listener can run. Audit append failures reject rather than returning an
    /// unlogged decision.
    pub async fn request(
        &self,
        request: ApprovalRequest,
    ) -> Result<ApprovalOutcome, ApprovalRequestError> {
        let session = request.agent().session();
        if !approval_state_of(session.as_ref()).turn_open {
            return Err(ApprovalRequestError::OutsideOpenTurn);
        }

        let id = ApprovalRequestId::new();
        let asked = ApprovalAskedPayload {
            id: id.clone(),
            tool_name: request.tool_name().to_owned(),
            call_id: request.call_id().cloned(),
            reason: request.reason().map(str::to_owned),
        };
        append_payload(session.as_ref(), "approval/asked", &asked)
            .map_err(|error| ApprovalRequestError::append("approval/asked", error))?;

        let (outcome, answered_by) = self.decide(&request).await;

        let for_session = request.allowed_for_session();
        let decided = ApprovalDecidedPayload { id, outcome, answered_by, for_session };
        append_payload(session.as_ref(), "approval/decided", &decided)
            .map_err(|error| ApprovalRequestError::append("approval/decided", error))?;
        Ok(outcome)
    }

    /// Read the session override without applying the configured default.
    pub fn override_of(&self, session: &dyn ApprovalSession) -> Option<ApprovalPolicy> {
        approval_state_of(session).policy
    }

    /// The session's effective policy: its projected override, else the
    /// configured deployment default.
    pub fn effective_policy(&self, session: &dyn ApprovalSession) -> ApprovalPolicy {
        self.override_of(session).unwrap_or(self.default_policy())
    }

    /// The policy of a session without an override.
    pub fn default_policy(&self) -> ApprovalPolicy {
        self.config.policy.unwrap_or(ApprovalPolicy::Ask)
    }

    /// Switch one live agent's policy and queue the transition for its next
    /// model step. Re-selecting the current effective policy is a no-op.
    pub fn set_policy(
        &self,
        agent: &Arc<dyn ApprovalAgent>,
        policy: ApprovalPolicy,
    ) -> Result<(), anyhow::Error> {
        let session = agent.session();
        let previous = self.effective_policy(session.as_ref());
        if previous == policy {
            return Ok(());
        }
        set_approval_policy(session.as_ref(), policy)?;
        agent.inject_policy_notice(create_policy_switch_message(policy_switch_notice(
            previous, policy,
        )))
    }

    /// Complete cache-safe approval policy text for one assembly context.
    /// A bare assemble has no session to state and therefore returns empty text.
    pub fn system_prompt_text(&self, agent: Option<&Arc<dyn ApprovalAgent>>) -> &'static str {
        let Some(agent) = agent else {
            return "";
        };
        match self.effective_policy(agent.session().as_ref()) {
            ApprovalPolicy::Ask => ASK_SENTENCE,
            ApprovalPolicy::Never => NEVER_SENTENCE,
        }
    }

    /// The metadata and current text a system-prompt registry should serve for
    /// this service. The neighboring system-prompt lane can adapt this narrow
    /// read face to its dynamic contribution registration.
    pub fn system_prompt_context(
        &self,
        agent: Option<&Arc<dyn ApprovalAgent>>,
    ) -> ApprovalSystemPromptContext {
        ApprovalSystemPromptContext {
            name: APPROVAL_SYSTEM_PROMPT_CONTEXT_NAME,
            order: APPROVAL_SYSTEM_PROMPT_ORDER,
            text: self.system_prompt_text(agent),
        }
    }

    /// Dispatch the answerer chain, contained and raced against cancellation.
    async fn decide(&self, request: &ApprovalRequest) -> (ApprovalOutcome, Option<String>) {
        if let Some(signal) = request.signal()
            && signal.aborted()
        {
            return (ApprovalOutcome::Cancelled, None);
        }

        // The `never` decision is inside the service request path, not a
        // listener, so registration order — including prepend — cannot bypass it.
        if self.effective_policy(request.agent().session().as_ref()) == ApprovalPolicy::Never {
            return (ApprovalOutcome::Rejected, None);
        }

        let waiting = self.waiting(request.agent().identity());
        let decided = self.answer(request).await;
        if let Some(waiting) = waiting {
            waiting.over(request.signal().is_some_and(|signal| signal.aborted()));
        }
        decided
    }

    async fn answer(&self, request: &ApprovalRequest) -> (ApprovalOutcome, Option<String>) {
        // Spawn the contained chain so a late answerer can finish after an
        // abort wins the race, as JavaScript promise continuations do. Dropping
        // the JoinHandle does not cancel the spawned task.
        let mut answer = tokio::spawn(self.answerers.dispatch(request.clone()));
        let Some(signal) = request.signal().cloned() else {
            let outcome = answer.await.map_or(ApprovalOutcome::Unavailable, normalize_answerer_result);
            return (outcome, request.take_answered_by());
        };

        tokio::select! {
            () = signal.wait() => (ApprovalOutcome::Cancelled, None),
            joined = &mut answer => (
                joined.map_or(ApprovalOutcome::Unavailable, normalize_answerer_result),
                request.take_answered_by(),
            ),
        }
    }
}

impl Default for ApprovalService {
    fn default() -> Self {
        Self::new(ApprovalConfig::default())
    }
}

/// Cordis plugin adapter publishing the service under the oracle's `approval`
/// service key. Service dependency ordering belongs to composition profiles;
/// this adapter only performs the reversible publication effect.
pub struct ApprovalPlugin {
    service: Arc<ApprovalService>,
}

impl ApprovalPlugin {
    pub fn new(config: ApprovalConfig) -> Self {
        Self {
            service: Arc::new(ApprovalService::new(config)),
        }
    }

    pub fn service(&self) -> Arc<ApprovalService> {
        self.service.clone()
    }
}

#[async_trait]
impl Plugin for ApprovalPlugin {
    fn name(&self) -> &'static str {
        "approval"
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        ctx.provide("approval", self.service.clone())?;
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            let service = self.service.clone();
            service.on_answerer(
                ctx,
                None,
                false,
                answerer_fn(move |request, next| {
                    let plane = plane.clone();
                    async move { dispatch_remote_approval(&plane, request, next).await }
                }),
            )?;
        }
        Ok(())
    }
}

type RemoteApprovalOutput =
    Result<Option<Value>, dsh_api_remotes::units::u010b::events::HostWaterfallError>;

fn cancellation_forward(
    request: &ApprovalRequest,
    token: CancelToken,
) -> Option<tokio::task::JoinHandle<()>> {
    let signal = request.signal().cloned()?;
    Some(tokio::spawn(async move {
        signal.wait().await;
        token.cancel("tool call aborted");
    }))
}

/// Route one same-process question through the oracle Host event
/// `approval/request`. Remote Clients answer through the API-remotes listener
/// registered on this same typed event plane; a remote delegation resumes the
/// remaining native answerer chain rather than manufacturing a decision here.
async fn dispatch_remote_approval(
    plane: &Arc<EventPlane>,
    request: ApprovalRequest,
    next: super::registry::ApprovalAnswererNext,
) -> super::registry::AnswererResult {
    let Some(agent_id) = request.agent().identity() else {
        return next().await;
    };
    let context_released = CancelToken::new();
    let remote_signal = CancelToken::new();
    let agent = AgentHandle::new(agent_id, context_released.clone());
    let mut fields = serde_json::Map::new();
    fields.insert("toolName".into(), Value::from(request.tool_name()));
    if let Some(call_id) = request.call_id() {
        fields.insert("callId".into(), Value::from(call_id.as_str()));
    }
    if let Some(reason) = request.reason() {
        fields.insert("reason".into(), Value::from(reason));
    }
    if let Some(display_reason) = request.display_reason() {
        fields.insert(
            "displayReason".into(),
            serde_json::to_value(display_reason)?,
        );
    }
    if request.offers_session() {
        fields.insert("offersSession".into(), Value::from(true));
    }
    let call = request.call_id().map(|call| call.as_str());
    if let Some(subagent) = request.agent().subagent(call) {
        fields.insert("subagent".into(), serde_json::to_value(subagent)?);
    }
    let call = WaterfallCall {
        carrier_agent: Some(agent.clone()),
        request: ForwardedWaterfallRequest {
            fields,
            agent: Some(agent),
            signal: Some(remote_signal.clone()),
        },
    };
    let forward = cancellation_forward(&request, remote_signal.clone());
    let output: RemoteApprovalOutput = plane
        .shared_waterfall::<WaterfallCall, RemoteApprovalOutput>("approval/request")
        .dispatch(call, |_| Box::pin(async { Ok(None) }))
        .await;
    remote_signal.cancel("approval request settled");
    context_released.cancel("approval request settled");
    if let Some(task) = forward {
        task.abort();
    }
    match output {
        Ok(None) => next().await,
        Ok(Some(Value::String(outcome))) => Ok(match outcome.as_str() {
            "allowed-once" => AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce),
            "allowed-session" if request.allow_for_session() => {
                AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce)
            }
            "rejected" => AnswererResponse::Outcome(ApprovalOutcome::Rejected),
            "cancelled" => AnswererResponse::Outcome(ApprovalOutcome::Cancelled),
            "unavailable" => AnswererResponse::Outcome(ApprovalOutcome::Unavailable),
            _ => AnswererResponse::Invalid,
        }),
        Ok(Some(_)) => Ok(AnswererResponse::Invalid),
        Err(error) => Err(anyhow!(error)),
    }
}

/// Validate an untrusted policy string against the same list the TypeScript
/// schema exposes. This helper is primarily for composition/config adapters.
pub fn approval_policy_options() -> &'static [ApprovalPolicy] {
    &APPROVAL_POLICIES
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u009c::facades::MemoryApprovalSession;
    use crate::units::u009c::registry::{
        AnswererResponse, answerer_fn, immediate_answerer, invalid_answerer,
    };
    use crate::units::u009c::types::{ApprovalContentBlock, UserApprovalMessage};
    use std::sync::Mutex;
    use tokio_util::sync::CancellationToken;

    struct TestAgent {
        session: Arc<MemoryApprovalSession>,
        injected: Mutex<Vec<UserApprovalMessage>>,
    }

    impl TestAgent {
        fn new(open_turn: bool) -> Arc<Self> {
            let session = Arc::new(MemoryApprovalSession::new());
            if open_turn {
                session.open_turn().unwrap();
            }
            Arc::new(Self {
                session,
                injected: Mutex::new(Vec::new()),
            })
        }
    }

    impl ApprovalAgent for TestAgent {
        fn session(&self) -> Arc<dyn ApprovalSession> {
            self.session.clone()
        }

        fn inject_policy_notice(&self, message: UserApprovalMessage) -> Result<(), anyhow::Error> {
            self.injected.lock().unwrap().push(message);
            Ok(())
        }
    }

    fn as_dyn(agent: Arc<TestAgent>) -> Arc<dyn ApprovalAgent> {
        agent
    }

    struct FailingAppendSession {
        inner: MemoryApprovalSession,
        failing_kind: &'static str,
    }

    impl ApprovalSession for FailingAppendSession {
        fn append(&self, kind: &str, data: Value) -> Result<(), anyhow::Error> {
            if kind == self.failing_kind {
                return Err(anyhow!("append failed before log growth"));
            }
            self.inner.append(kind, data)
        }

        fn snapshot_events(&self) -> Vec<crate::units::u009c::ApprovalSessionEvent> {
            self.inner.snapshot_events()
        }
    }

    struct FailingAppendAgent {
        session: Arc<FailingAppendSession>,
    }

    impl ApprovalAgent for FailingAppendAgent {
        fn session(&self) -> Arc<dyn ApprovalSession> {
            self.session.clone()
        }

        fn inject_policy_notice(&self, _message: UserApprovalMessage) -> Result<(), anyhow::Error> {
            Ok(())
        }
    }

    struct NamedAgent(Arc<TestAgent>);

    impl ApprovalAgent for NamedAgent {
        fn session(&self) -> Arc<dyn ApprovalSession> {
            self.0.session()
        }

        fn inject_policy_notice(&self, message: UserApprovalMessage) -> Result<(), anyhow::Error> {
            self.0.inject_policy_notice(message)
        }

        fn identity(&self) -> Option<String> {
            Some("chat".into())
        }
    }

    #[tokio::test]
    async fn a_wait_for_the_user_is_told_with_how_it_ended() {
        let service = ApprovalService::default();
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        service.set_wait_listener(Arc::new(move |chat: &str| -> WaitEnd {
            heard.lock().unwrap().push(format!("paused {chat}"));
            let (heard, chat) = (heard.clone(), chat.to_owned());
            Box::new(move |cancelled| heard.lock().unwrap().push(format!("resumed {chat} {cancelled}")))
        }));
        let agent = TestAgent::new(true);
        let named: Arc<dyn ApprovalAgent> = Arc::new(NamedAgent(agent.clone()));
        let token = CancellationToken::new();
        let stop = token.clone();
        let _answerer = service.answerers().register(
            None,
            false,
            answerer_fn(move |request, _| {
                let stop = stop.clone();
                let abort = request.tool_name() == "stopped";
                async move {
                    if abort {
                        stop.cancel();
                        std::future::pending::<()>().await;
                    }
                    Ok(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce))
                }
            }),
        );

        service.request(ApprovalRequest::new(named.clone(), "echo")).await.unwrap();
        let stopped = ApprovalRequest::new(named.clone(), "stopped").with_signal(token);
        assert_eq!(service.request(stopped).await.unwrap(), ApprovalOutcome::Cancelled);
        set_approval_policy(agent.session.as_ref(), ApprovalPolicy::Never).unwrap();
        service.request(ApprovalRequest::new(named, "echo")).await.unwrap();

        assert_eq!(
            *told.lock().unwrap(),
            ["paused chat", "resumed chat false", "paused chat", "resumed chat true"]
        );
    }

    fn asked_events(session: &MemoryApprovalSession) -> Vec<Value> {
        session
            .events_of_kind("approval/asked")
            .into_iter()
            .map(|event| event.data.into())
            .collect()
    }

    fn decided_events(session: &MemoryApprovalSession) -> Vec<Value> {
        session
            .events_of_kind("approval/decided")
            .into_iter()
            .map(|event| event.data.into())
            .collect()
    }

    #[tokio::test]
    async fn idle_and_closed_turns_reject_before_appending() {
        let service = ApprovalService::default();
        for open in [false, true] {
            let agent = TestAgent::new(open);
            if open {
                agent.session.close_turn().unwrap();
            }
            let outcome = service
                .request(ApprovalRequest::new(as_dyn(agent.clone()), "echo"))
                .await;
            assert!(matches!(
                outcome,
                Err(ApprovalRequestError::OutsideOpenTurn)
            ));
            assert!(
                agent
                    .session
                    .snapshot_events()
                    .iter()
                    .all(|event| { !event.kind.starts_with("approval/") })
            );
        }
    }

    #[tokio::test]
    async fn missing_answerer_fails_closed_and_audits_exact_pair() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let outcome = service
            .request(
                ApprovalRequest::new(as_dyn(agent.clone()), "echo")
                    .with_call_id("call-1".into())
                    .with_reason("hook says ask"),
            )
            .await
            .unwrap();
        assert_eq!(outcome, ApprovalOutcome::Unavailable);
        let asked = asked_events(&agent.session);
        let decided = decided_events(&agent.session);
        assert_eq!(asked.len(), 1);
        assert_eq!(decided.len(), 1);
        assert_eq!(asked[0]["toolName"], serde_json::json!("echo"));
        assert_eq!(asked[0]["callId"], serde_json::json!("call-1"));
        assert_eq!(asked[0]["reason"], serde_json::json!("hook says ask"));
        assert_eq!(decided[0]["outcome"], serde_json::json!("unavailable"));
        assert_eq!(decided[0]["id"], asked[0]["id"]);
    }

    #[tokio::test]
    async fn absent_optional_fields_are_omitted_from_asked_audit() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        service
            .request(ApprovalRequest::new(as_dyn(agent.clone()), "echo"))
            .await
            .unwrap();
        let asked = asked_events(&agent.session);
        let object = asked[0].as_object().unwrap();
        let mut keys: Vec<_> = object.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["id", "toolName"]);
    }

    #[tokio::test]
    async fn audit_append_failure_propagates_instead_of_returning_an_unlogged_decision() {
        let session = Arc::new(FailingAppendSession {
            inner: MemoryApprovalSession::new(),
            failing_kind: "approval/asked",
        });
        session.inner.open_turn().unwrap();
        let agent: Arc<dyn ApprovalAgent> = Arc::new(FailingAppendAgent {
            session: session.clone(),
        });
        let service = ApprovalService::default();

        let error = service
            .request(ApprovalRequest::new(agent, "echo"))
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "append failed before log growth");
        assert_eq!(error.audit_kind(), Some("approval/asked"));
        assert!(session.inner.events_of_kind("approval/asked").is_empty());
    }

    #[tokio::test]
    async fn each_request_issues_a_fresh_audit_id() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        service
            .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
            .await
            .unwrap();
        service
            .request(ApprovalRequest::new(dyn_agent, "echo"))
            .await
            .unwrap();
        let asked = asked_events(&agent.session);
        assert_eq!(asked.len(), 2);
        assert_ne!(asked[0]["id"], asked[1]["id"]);
    }

    #[tokio::test]
    async fn answerer_outcomes_delegation_errors_and_invalid_results_are_contained() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        let registry = service.answerers();

        let _keep_answerer = registry.register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
                .await
                .unwrap(),
            ApprovalOutcome::AllowedOnce
        );

        let isolated = ApprovalService::default();
        let _keep_error = isolated.answerers().register(
            None,
            false,
            answerer_fn(|_, _| async { Err(anyhow!("transport died")) }),
        );
        assert_eq!(
            isolated
                .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
                .await
                .unwrap(),
            ApprovalOutcome::Unavailable
        );

        let rogue = ApprovalService::default();
        let _keep_invalid = rogue.answerers().register(None, false, invalid_answerer());
        assert_eq!(
            rogue
                .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
                .await
                .unwrap(),
            ApprovalOutcome::Unavailable
        );
    }

    #[tokio::test]
    async fn disposed_answerer_registration_leaves_later_dispatches() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        let dispose = service.answerers().register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
                .await
                .unwrap(),
            ApprovalOutcome::AllowedOnce
        );
        dispose();
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent, "echo"))
                .await
                .unwrap(),
            ApprovalOutcome::Unavailable
        );
    }

    #[tokio::test]
    async fn scoped_answerers_receive_only_the_exact_request_agent() {
        let service = ApprovalService::default();
        let agent_a = TestAgent::new(true);
        let agent_b = TestAgent::new(true);
        let dyn_a = as_dyn(agent_a.clone());
        let dyn_b = as_dyn(agent_b.clone());
        let consulted = Arc::new(Mutex::new(Vec::new()));
        let heard = consulted.clone();
        let _keep_scoped = service.answerers().register(
            Some(&dyn_a),
            false,
            answerer_fn(move |request, _| {
                let heard = heard.clone();
                async move {
                    heard.lock().unwrap().push(request.tool_name().to_owned());
                    Ok(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce))
                }
            }),
        );

        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_b, "foreign"))
                .await
                .unwrap(),
            ApprovalOutcome::Unavailable
        );
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_a, "owned"))
                .await
                .unwrap(),
            ApprovalOutcome::AllowedOnce
        );
        assert_eq!(consulted.lock().unwrap().as_slice(), ["owned"]);
    }

    #[tokio::test]
    async fn already_cancelled_requests_do_not_consult_answerers_but_still_audit() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let consulted = Arc::new(Mutex::new(false));
        let seen = consulted.clone();
        let _keep_consulted = service.answerers().register(
            None,
            false,
            answerer_fn(move |_, _| {
                let seen = seen.clone();
                async move {
                    *seen.lock().unwrap() = true;
                    Ok(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce))
                }
            }),
        );
        let token = CancellationToken::new();
        token.cancel();
        let outcome = service
            .request(ApprovalRequest::new(as_dyn(agent.clone()), "echo").with_signal(token))
            .await
            .unwrap();
        assert_eq!(outcome, ApprovalOutcome::Cancelled);
        assert_eq!(*consulted.lock().unwrap(), false);
        assert_eq!(
            decided_events(&agent.session)[0]["outcome"],
            serde_json::json!("cancelled")
        );
    }

    #[tokio::test]
    async fn abort_mid_question_wins_and_late_answer_is_discarded() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let (late_sender, late_receiver) = tokio::sync::oneshot::channel::<AnswererResponse>();
        let late_receiver = Arc::new(Mutex::new(Some(late_receiver)));
        let answer_receiver = late_receiver.clone();
        let _keep_pending = service.answerers().register(
            None,
            false,
            answerer_fn(move |_, _| {
                let receiver = answer_receiver.lock().unwrap().take();
                async move {
                    match receiver {
                        Some(receiver) => Ok(receiver.await.unwrap_or(AnswererResponse::Invalid)),
                        None => Ok(AnswererResponse::Invalid),
                    }
                }
            }),
        );
        let audit_session = agent.session.clone();
        let token = CancellationToken::new();
        let request_token = token.clone();
        let pending = tokio::spawn(async move {
            service
                .request(
                    ApprovalRequest::new(as_dyn(agent.clone()), "echo").with_signal(request_token),
                )
                .await
        });
        tokio::task::yield_now().await;
        token.cancel();
        assert_eq!(pending.await.unwrap().unwrap(), ApprovalOutcome::Cancelled);
        let _ = late_sender.send(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce));
        tokio::task::yield_now().await;
        let decided = decided_events(&audit_session);
        assert_eq!(decided.len(), 1);
        assert_eq!(decided[0]["outcome"], serde_json::json!("cancelled"));
    }

    #[tokio::test]
    async fn never_policy_is_unbypassable_and_session_override_outranks_config() {
        let service = ApprovalService::new(ApprovalConfig {
            policy: Some(ApprovalPolicy::Never),
        });
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        let consulted = Arc::new(Mutex::new(false));
        let seen = consulted.clone();
        let _keep_prepended = service.answerers().register(
            None,
            true,
            answerer_fn(move |_, _| {
                let seen = seen.clone();
                async move {
                    *seen.lock().unwrap() = true;
                    Ok(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce))
                }
            }),
        );
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent.clone(), "bash"))
                .await
                .unwrap(),
            ApprovalOutcome::Rejected
        );
        assert_eq!(*consulted.lock().unwrap(), false);

        set_approval_policy(agent.session.as_ref(), ApprovalPolicy::Ask).unwrap();
        let _keep_grant = service.answerers().register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent.clone(), "bash"))
                .await
                .unwrap(),
            ApprovalOutcome::AllowedOnce
        );
        set_approval_policy(agent.session.as_ref(), ApprovalPolicy::Never).unwrap();
        assert_eq!(
            service
                .request(ApprovalRequest::new(dyn_agent, "bash"))
                .await
                .unwrap(),
            ApprovalOutcome::Rejected
        );
    }

    #[test]
    fn policy_switch_appends_first_and_injects_exact_notice_once() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        service
            .set_policy(&dyn_agent, ApprovalPolicy::Never)
            .unwrap();
        service
            .set_policy(&dyn_agent, ApprovalPolicy::Never)
            .unwrap();
        assert_eq!(
            service.override_of(agent.session.as_ref()),
            Some(ApprovalPolicy::Never)
        );
        let injected = agent.injected.lock().unwrap();
        assert_eq!(injected.len(), 1);
        let message = &injected[0];
        assert_eq!(
            message.role(),
            crate::units::u009c::types::ApprovalMessageRole::User
        );
        assert_eq!(message.content().len(), 1);
        match &message.content()[0] {
            ApprovalContentBlock::Text { text } => assert_eq!(
                text,
                "The user changed the approval policy from \"ask the user for approval\" to \"never ask the user for approval\"."
            ),
        }
    }

    #[test]
    fn system_prompt_text_reflects_effective_policy_and_bare_context_is_empty() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        assert_eq!(service.system_prompt_text(None), "");
        assert_eq!(service.system_prompt_text(Some(&dyn_agent)), ASK_SENTENCE);
        set_approval_policy(agent.session.as_ref(), ApprovalPolicy::Never).unwrap();
        assert_eq!(service.system_prompt_text(Some(&dyn_agent)), NEVER_SENTENCE);
        let contribution = service.system_prompt_context(Some(&dyn_agent));
        assert_eq!(contribution.name, "approval:policy");
        assert_eq!(contribution.order, 115);
        assert_eq!(contribution.text, NEVER_SENTENCE);
    }

    #[test]
    fn untrusted_policy_is_validated_before_append() {
        let session = MemoryApprovalSession::new();
        let error = set_approval_policy_untrusted(&session, "sometimes").unwrap_err();
        assert_eq!(
            error.to_string(),
            "approval policy must be one of \"ask\" or \"never\""
        );
        assert!(session.events_of_kind("approval/policy").is_empty());
        set_approval_policy_untrusted(&session, "never").unwrap();
        assert_eq!(session.events_of_kind("approval/policy").len(), 1);
    }

    #[tokio::test]
    async fn an_answer_counts_for_the_session_only_when_that_was_offered() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        let takes_the_offer: ApprovalAnswerer = Arc::new(|request, _| {
            Box::pin(async move {
                request.allow_for_session();
                Ok(AnswererResponse::Outcome(ApprovalOutcome::AllowedOnce))
            })
        });
        let _keep = service.answerers().register(None, false, takes_the_offer);
        for offered in [false, true] {
            let mut request = ApprovalRequest::new(dyn_agent.clone(), "echo");
            if offered {
                request = request.offering_session();
            }
            let outcome = service.request(request.clone()).await.unwrap();
            assert_eq!(outcome, ApprovalOutcome::AllowedOnce);
            assert_eq!(request.allowed_for_session(), offered);
            let decided = agent.session.events_of_kind("approval/decided");
            let logged = decided.last().unwrap();
            assert_eq!(logged.data.get("forSession").is_some(), offered);
        }
    }

    /// Every closed outcome reaches the durable log with its exact wire
    /// spelling, exactly once, paired to its ask by id, in ask-then-decide
    /// commit order. This is the parity matrix for the oracle's
    /// request/allow/reject/cancel/unavailable audit contract.
    #[tokio::test]
    async fn audit_matrix_records_exact_outcome_spellings_in_commit_order() {
        // allowed-once: an answerer grants.
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        let dyn_agent = as_dyn(agent.clone());
        let _keep = service.answerers().register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        service
            .request(ApprovalRequest::new(dyn_agent.clone(), "echo"))
            .await
            .unwrap();
        assert_audit_pair(&agent.session, "allowed-once");

        // rejected: the unbypassable never policy.
        let rejecting = TestAgent::new(true);
        set_approval_policy(rejecting.session.as_ref(), ApprovalPolicy::Never).unwrap();
        service
            .request(ApprovalRequest::new(as_dyn(rejecting.clone()), "echo"))
            .await
            .unwrap();
        assert_audit_pair(&rejecting.session, "rejected");

        // cancelled: an already-aborted signal.
        let cancelled = TestAgent::new(true);
        let token = CancellationToken::new();
        token.cancel();
        service
            .request(ApprovalRequest::new(as_dyn(cancelled.clone()), "echo").with_signal(token))
            .await
            .unwrap();
        assert_audit_pair(&cancelled.session, "cancelled");

        // unavailable: no answerer on an isolated service.
        let isolated = ApprovalService::default();
        let lonely = TestAgent::new(true);
        isolated
            .request(ApprovalRequest::new(as_dyn(lonely.clone()), "echo"))
            .await
            .unwrap();
        assert_audit_pair(&lonely.session, "unavailable");
    }

    fn assert_audit_pair(session: &MemoryApprovalSession, outcome: &str) {
        let events = session.snapshot_events();
        let audit_positions: Vec<(usize, &str)> = events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| {
                event
                    .kind
                    .starts_with("approval/")
                    .then_some((index, event.kind.as_str()))
            })
            .collect();
        // The pair is committed in order and no other approval events exist;
        // policy events are excluded by matching only the audit kinds.
        let pair: Vec<(usize, &str)> = audit_positions
            .into_iter()
            .filter(|(_, kind)| *kind == "approval/asked" || *kind == "approval/decided")
            .collect();
        assert_eq!(pair.len(), 2);
        assert_eq!(pair[0].1, "approval/asked");
        assert_eq!(pair[1].1, "approval/decided");
        assert!(pair[0].0 < pair[1].0);
        let asked = &events[pair[0].0].data;
        let decided = &events[pair[1].0].data;
        assert_eq!(decided["id"], asked["id"]);
        assert_eq!(decided["outcome"], serde_json::json!(outcome));
        let mut decided_keys: Vec<_> = decided
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        decided_keys.sort();
        assert_eq!(decided_keys, ["id", "outcome"]);
    }

    /// The oracle declares `displayReason` presentation-only: it must never
    /// reach the durable audit events even when the asker supplies one.
    #[tokio::test]
    async fn display_reason_is_never_persisted_in_audit_events() {
        let service = ApprovalService::default();
        let agent = TestAgent::new(true);
        service
            .request(
                ApprovalRequest::new(as_dyn(agent.clone()), "echo").with_display_reason(
                    crate::units::u009c::types::DisplayReason::english("localized prompt text"),
                ),
            )
            .await
            .unwrap();
        for event in agent.session.snapshot_events() {
            if event.kind.starts_with("approval/") {
                assert!(
                    !event
                        .data
                        .as_object()
                        .unwrap()
                        .contains_key("displayReason"),
                    "{} must not persist displayReason: {}",
                    event.kind,
                    event.data
                );
            }
        }
    }

    /// The durable policy override wire shape: bare `{"policy":...}` for a
    /// runtime switch, plus the exact `delegation` source marker spelling when
    /// seeded into a child session.
    #[test]
    fn policy_event_wire_shape_with_and_without_delegation_source() {
        let session = MemoryApprovalSession::new();
        set_approval_policy(&session, ApprovalPolicy::Ask).unwrap();
        set_approval_policy_with_source(
            &session,
            ApprovalPolicy::Never,
            Some(crate::units::u009c::types::ApprovalPolicySource::Delegation),
        )
        .unwrap();
        let events = session.events_of_kind("approval/policy");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, serde_json::json!({"policy":"ask"}));
        assert_eq!(
            events[1].data,
            serde_json::json!({"policy":"never","source":"delegation"})
        );
    }
}
