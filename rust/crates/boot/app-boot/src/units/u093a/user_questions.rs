//! Asking the user of one chat from a native tool, through the same
//! `user-questions/request` waterfall the JavaScript tools use.

use std::sync::Arc;

use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, HostWaterfallError, WaterfallCall,
};
use dsh_cordis::{EventPlane, WeakServices};
use dsh_interaction_user_questions::{
    plugin::HostAgent,
    units::u006c::{AskUserQuestionRequest, UserQuestionService, service::TimeoutStream},
};
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_tools::units::u022b::ToolSignal;
use dsh_prelude::serde_json::{Map, Value};
use dsh_prelude::tokio;

/// Why a question has no answer.
pub(super) enum Unanswered {
    /// A delegated task has no user of its own, or its chat has ended.
    NoUser,
    /// The tool call ended first.
    Aborted,
    /// No client accepted the question.
    NoAnswerer,
    /// The user dismissed the question.
    Dismissed,
    Failed(HostWaterfallError),
}

/// A reply is valid only while the original live registration and tool call
/// still own it. A resumed agent can share the same session id, not the grant.
fn check_owner(
    agents: &LiveAgentRegistry,
    agent: &Arc<Agent>,
    signal: &ToolSignal,
) -> Result<(), Unanswered> {
    if signal.aborted() {
        return Err(Unanswered::Aborted);
    }
    if agent.is_subagent()
        || agent.is_disposed()
        || !agents.get(&agent.id()).is_some_and(|live| Arc::ptr_eq(&live, agent))
    {
        return Err(Unanswered::NoUser);
    }
    Ok(())
}

/// Ask the user of `agent`'s chat and wait for the answer or for `signal`.
pub(super) async fn ask(
    events: &EventPlane,
    agents: &LiveAgentRegistry,
    agent: &Arc<Agent>,
    signal: ToolSignal,
    fields: Map<String, Value>,
) -> Result<Value, Unanswered> {
    check_owner(agents, agent, &signal)?;
    let lifetime = super::agent_plane_bridge::ToolEventLifetime(CancelToken::new());
    let subject = AgentHandle::new(agent.id().to_string(), lifetime.0.clone());
    let call = WaterfallCall {
        carrier_agent: Some(subject.clone()),
        request: ForwardedWaterfallRequest { fields, agent: Some(subject), signal: None },
    };
    let waterfall = events
        .shared_waterfall::<WaterfallCall, Result<Option<Value>, HostWaterfallError>>(
            "user-questions/request",
        );
    let answer = tokio::select! {
        biased;
        () = signal.wait() => return Err(Unanswered::Aborted),
        // Dispatch constructs the first listener synchronously. Defer even
        // that step until cancellation has been polled.
        answer = async { waterfall.dispatch(call, |_| Box::pin(async { Ok(None) })).await } => answer,
    };
    // The answerer itself may cancel this call in the poll that returns Ok.
    check_owner(agents, agent, &signal)?;
    match answer {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(Unanswered::NoAnswerer),
        Err(error) if error.code.as_deref() == Some("ASK_CANCELLED") => Err(Unanswered::Dismissed),
        Err(error) => Err(Unanswered::Failed(error)),
    }
}

/// Only a typed native service owns native deadlines. A worker service with
/// the same name must keep its own Remote handlers and Agent identities.
pub fn has_native_timeout_service(runtime: &WeakServices) -> bool {
    runtime.get::<UserQuestionService>("userQuestions").is_some()
}

pub fn hold_timeout(runtime: &WeakServices, agent: &str, id: &str) -> Result<bool, String> {
    runtime
        .get::<UserQuestionService>("userQuestions")
        .ok_or("userQuestions unavailable")?
        .hold_timeout(agent, id)
}

pub fn watch_timeout(
    runtime: &WeakServices,
    agent: &str,
    id: &str,
) -> Result<TimeoutStream, String> {
    runtime
        .get::<UserQuestionService>("userQuestions")
        .ok_or("userQuestions unavailable")?
        .watch_timeout(agent, id)
}

/// For a blocking native request with an explicit timeout only. Untimed and
/// attended requests keep using `ask`. No fallback to an untimed question if
/// the service is unavailable, and no answer is invented on expiry.
pub(super) async fn ask_with_timeout(
    runtime: &WeakServices,
    events: &EventPlane,
    agents: &LiveAgentRegistry,
    agent: &Arc<Agent>,
    signal: ToolSignal,
    mut fields: Map<String, Value>,
    timeout_ms: f64,
) -> Result<Value, Unanswered> {
    check_owner(agents, agent, &signal)?;
    let service = runtime.get::<UserQuestionService>("userQuestions").ok_or(Unanswered::NoAnswerer)?;
    if ["wait", "timeout", "timeoutMs"].iter().any(|field| fields.contains_key(*field)) {
        return Err(Unanswered::Failed(HostWaterfallError::type_error("conflicting question deadline")));
    }
    let questions = serde_json::from_value(fields.get("questions").cloned().unwrap_or(Value::Null))
        .map_err(|_| Unanswered::Failed(HostWaterfallError::type_error("invalid questions")))?;
    let mut request = AskUserQuestionRequest::new(questions);
    request.agent = Some(Arc::new(HostAgent::new(agent.clone())));
    let dispatch_signal = signal.clone();
    let result = service.dispatch_with_timeout(request, timeout_ms, |request| async move {
        let timeout = request.timeout.ok_or(Unanswered::NoAnswerer)?;
        fields.insert("timeout".into(), serde_json::json!({"id":timeout.id}));
        ask(events, agents, agent, dispatch_signal, fields).await
    }).await;
    check_owner(agents, agent, &signal)?;
    result.map_err(|error| Unanswered::Failed(HostWaterfallError {
        name: "UserQuestionError".into(),
        message: error.message().to_owned(),
        code: error.code().map(str::to_owned),
        details: None,
    }))?
}

#[cfg(test)]
mod timeout_owner_tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_interaction_user_questions::plugin::UserQuestionsPlugin;

    use dsh_cordis::{Context, Plugin, SharedNext, SharedWaterfallListener};
    use dsh_core::{ids::SessionId, session_header::SessionHeader};
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::{anyhow, async_trait, futures::future::BoxFuture, serde_json::json};
    use std::sync::Mutex;

    type Reply = Result<Option<Value>, HostWaterfallError>;
    #[derive(Clone)]
    struct Reject(Arc<Mutex<Vec<String>>>);
    impl SharedWaterfallListener<WaterfallCall, Reply> for Reject {
        fn call(&self, call: WaterfallCall, _: SharedNext<WaterfallCall, Reply>) -> BoxFuture<'static, Reply> {
            let fields = call.request.fields;
            assert!(fields.get("timeoutMs").is_none());
            let id = fields["timeout"]["id"].as_str().expect("host-issued timeout");
            self.0.lock().unwrap().push(id.to_owned());
            Box::pin(async { Err(HostWaterfallError::error("answerer failed")) })
        }
    }

    struct Fixture<L> {
        events: EventPlane,
        agents: Arc<LiveAgentRegistry>,
        listener: L,
    }

    impl<L> Fixture<L> {
        fn new(listener: L) -> Self {
            Self { events: EventPlane::new(), agents: Arc::new(LiveAgentRegistry::new()), listener }
        }

        fn activate(&self) -> Arc<Agent> {
            let session = LiveSession::new(SessionHeader::new(SessionId::from("owner"), 0), vec![]).unwrap();
            self.agents.activate(session, AgentOptions::default()).unwrap()
        }
    }

    #[async_trait]
    impl<L: SharedWaterfallListener<WaterfallCall, Reply> + Clone + 'static> Plugin for Fixture<L> {
        fn name(&self) -> &'static str { "approval-fixture" }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("agents", self.agents.clone())?;
            self.events.shared_waterfall::<WaterfallCall, Reply>("user-questions/request")
                .on(ctx, false, self.listener.clone())?;
            Ok(())
        }
    }

    use dsh_core_tools::units::u022b::{HarnessError, TOOL_ABORTED};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Default)]
    struct Approve {
        calls: Arc<AtomicUsize>,
        resume: Option<Arc<tokio::sync::Notify>>,
        cancel_on_reply: Option<ToolSignal>,
    }
    impl SharedWaterfallListener<WaterfallCall, Reply> for Approve {
        fn call(&self, _: WaterfallCall, _: SharedNext<WaterfallCall, Reply>) -> BoxFuture<'static, Reply> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let answerer = self.clone();
            Box::pin(async move {
                if let Some(resume) = answerer.resume {
                    resume.notified().await;
                }
                if let Some(signal) = answerer.cancel_on_reply {
                    signal.abort(HarnessError::abort("cancel at answer", TOOL_ABORTED));
                }
                Ok(Some(json!({"answers":[{"id":"cua-app-access","selected":["Allow"]}]})))
            })
        }
    }

    #[tokio::test]
    async fn pre_aborted_and_same_poll_cancelled_approvals_cannot_grant_access() {
        let mut runtime = Runtime::new();
        let signal = ToolSignal::new();
        let fixture = Fixture::new(Approve { cancel_on_reply: Some(signal.clone()), ..Default::default() });
        let agent = fixture.activate();
        runtime.mount(&fixture).await.unwrap();
        let pre_aborted = ToolSignal::new_aborted(HarnessError::abort("already stopped", TOOL_ABORTED));
        assert!(matches!(ask(&fixture.events, &fixture.agents, &agent, pre_aborted.clone(), Map::new()).await,
            Err(Unanswered::Aborted)));
        assert!(matches!(ask_with_timeout(&runtime.weak_services(), &fixture.events, &fixture.agents,
            &agent, pre_aborted, Map::new(), 30_000.0).await, Err(Unanswered::Aborted)));
        assert_eq!(fixture.listener.calls.load(Ordering::SeqCst), 0);
        assert!(matches!(ask(&fixture.events, &fixture.agents, &agent, signal, Map::new()).await,
            Err(Unanswered::Aborted)));
        assert_eq!(fixture.listener.calls.load(Ordering::SeqCst), 1);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn replacement_agent_cannot_inherit_an_outstanding_approval() {
        let mut runtime = Runtime::new();
        let resume = Arc::new(tokio::sync::Notify::new());
        let fixture = Fixture::new(Approve { resume: Some(resume.clone()), ..Default::default() });
        runtime.mount(&fixture).await.unwrap();
        runtime.mount(&UserQuestionsPlugin::default()).await.unwrap();
        let services = runtime.weak_services();
        for timed in [false, true] {
            let agent = fixture.activate();
            let fields = json!({"questions":[{"id":"cua-app-access","question":"Allow?",
                "options":[{"label":"Allow"},{"label":"Deny"}]}]}).as_object().unwrap().clone();
            let pending = async {
                if timed {
                    ask_with_timeout(&services, &fixture.events, &fixture.agents, &agent,
                        ToolSignal::new(), fields, 30_000.0).await
                } else {
                    ask(&fixture.events, &fixture.agents, &agent, ToolSignal::new(), fields).await
                }
            };
            tokio::pin!(pending);
            assert!(dsh_prelude::futures::poll!(pending.as_mut()).is_pending());
            assert_eq!(fixture.listener.calls.swap(0, Ordering::SeqCst), 1);
            fixture.agents.dispose(&agent.id()).unwrap();
            let replacement = fixture.activate();
            assert!(!Arc::ptr_eq(&agent, &replacement));
            resume.notify_one();
            assert!(matches!(pending.await, Err(Unanswered::NoUser)));
            fixture.agents.dispose(&replacement.id()).unwrap();
        }
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn timed_approval_never_retries_without_a_deadline() {
        let mut runtime = Runtime::new();
        let fixture = Fixture::new(Reject(Arc::default()));
        let agent = fixture.activate();
        runtime.mount(&fixture).await.unwrap();
        let services = runtime.weak_services();
        let request = json!({"questions":[{"id":"cua-app-access","question":"Allow?","detail":"This session",
            "options":[{"label":"Allow"},{"label":"Deny"}],
            "intent":{"kind":"approval","approve":"Allow","reject":"Deny"}}]});
        let issue = |fields| ask_with_timeout(&services, &fixture.events, &fixture.agents, &agent,
            ToolSignal::new(), fields, 30_000.0);
        let fields = request.as_object().unwrap();
        assert!(matches!(issue(fields.clone()).await, Err(Unanswered::NoAnswerer)));
        runtime.mount(&UserQuestionsPlugin::default()).await.unwrap();
        for name in ["timeout", "timeoutMs", "wait"] {
            let mut conflicting = fields.clone();
            conflicting.insert(name.into(), Value::Null);
            assert!(matches!(issue(conflicting).await, Err(Unanswered::Failed(_))));
        }
        assert!(fixture.listener.0.lock().unwrap().is_empty());
        assert!(matches!(issue(fields.clone()).await, Err(Unanswered::Failed(error)) if error.message == "answerer failed"));
        let seen = fixture.listener.0.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert!(!hold_timeout(&services, "owner", &seen[0]).unwrap());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn question_timeout_owner_requires_a_native_service() {
        let mut runtime = Runtime::new();
        let services = runtime.weak_services();
        assert!(!has_native_timeout_service(&services));
        runtime.mount(&UserQuestionsPlugin::default()).await.unwrap();
        assert!(has_native_timeout_service(&services));
    }
}
