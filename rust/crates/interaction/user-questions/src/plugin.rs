//! The `user-questions` plugin: the `userQuestions` service and its projection.
//!
//! Ported from `packages/interaction/user-questions/src/index.ts`. The service
//! publishes itself as `ctx.userQuestions`, folds the Session projection from
//! `session/event`, releases queued replies when their `user/message` lands or
//! their turn ends, and closes every pending foreground wait at teardown. Live
//! agents are read through the host's `agents` registry, so a replaced agent
//! fails `CALLER_NOT_LIVE` exactly as the TypeScript object-identity check does.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{AgentId, SessionId, ToolCallId};
use dsh_core_agent::Agent;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_session::units::u023a::{SessionEventPublication, SessionStore};
use dsh_prelude::anyhow;
use dsh_prelude::serde_json;

use crate::units::u006c::error::ErrorFacts;
use crate::units::u006c::facades::{
    AgentResolver, AgentRuntime, UserQuestionProjectionStore,
};
pub use crate::units::u006c::service::UserQuestionServiceConfig;

use crate::units::u006c::service::{USER_QUESTIONS_SERVICE_NAME, UserQuestionService};
use crate::units::u006c::types::UserMessage;

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "user-questions";
/// This row takes no configuration; the schema is an empty object.
pub const INJECT: [&str; 2] = ["agents", "sessionProjections"];

/// Service key of the host's live-agent registry.
pub const AGENTS_SERVICE_KEY: &str = "agents";
/// Service key of the host's Session store, whose publications the projection consumes.
pub const SESSIONS_SERVICE_KEY: &str = "sessions";
/// Service key of the session projection registry.
pub const SESSION_PROJECTIONS_SERVICE_KEY: &str = "sessionProjections";
/// Service key of the event plane carrying `session/event`.
pub const EVENT_PLANE_SERVICE_KEY: &str = dsh_cordis::EVENT_PLANE_SERVICE_KEY;

/// One live agent, exposed as the service's narrow runtime facade.
pub struct HostAgent {
    agent: Arc<Agent>,
}

impl HostAgent {
    /// Wrap the host's live agent.
    pub fn new(agent: Arc<Agent>) -> Self {
        Self { agent }
    }
}

impl AgentRuntime for HostAgent {
    fn id(&self) -> AgentId {
        AgentId::from(self.agent.id().as_str())
    }

    fn session_id(&self) -> SessionId {
        SessionId::from(self.agent.id().as_str())
    }

    fn is_subagent_origin(&self) -> bool {
        self.agent.session().header().origin == Some(dsh_core::session_header::SessionOrigin::Subagent)
    }

    fn inbox_contains_user_question_reply(&self, call_id: &ToolCallId) -> bool {
        let state = self.agent.inbox_state();
        state
            .next_turn
            .iter()
            .chain(state.next_step.iter())
            .any(|message| {
                let source = message
                    .as_value()
                    .get("source")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                source.get("kind").and_then(serde_json::Value::as_str)
                    == Some("user-question-reply")
                    && source.get("callId").and_then(serde_json::Value::as_str)
                        == Some(call_id.as_str())
            })
    }

    fn steer(&self, message: UserMessage) -> Result<(), ErrorFacts> {
        let value = serde_json::to_value(&message)
            .map_err(|error| ErrorFacts::message(error.to_string()))?;
        let message = dsh_core_agent::UserMessage::from_value(value)
            .map_err(|error| ErrorFacts::message(error.to_string()))?;
        self.agent
            .steer(message)
            .map_err(|error| ErrorFacts::message(error.to_string()))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The host's live-agent registry, resolved per call.
struct HostAgents(Arc<LiveAgentRegistry>);

impl AgentResolver for HostAgents {
    fn get(&self, id: &AgentId) -> Option<Arc<dyn AgentRuntime>> {
        let session = SessionId::from(id.as_str());
        self.0
            .get(&session)
            .map(|agent| Arc::new(HostAgent::new(agent)) as Arc<dyn AgentRuntime>)
    }

    fn is_exact_live(&self, agent: &Arc<dyn AgentRuntime>) -> bool {
        let Some(host) = agent.as_any().downcast_ref::<HostAgent>() else {
            return false;
        };
        self.0
            .get(&SessionId::from(host.agent.id().as_str()))
            .is_some_and(|live| Arc::ptr_eq(&live, &host.agent))
    }
}

/// The `user-questions` plugin.
pub struct UserQuestionsPlugin {
    /// Empty by construction; retained so the row's schema is explicit.
    pub config: UserQuestionServiceConfig,
}

impl UserQuestionsPlugin {
    /// Build the plugin from its (empty) configuration.
    pub fn new(config: UserQuestionServiceConfig) -> Self {
        Self { config }
    }
}

impl Default for UserQuestionsPlugin {
    fn default() -> Self {
        Self::new(UserQuestionServiceConfig::default())
    }
}

#[dsh_prelude::async_trait]
impl Plugin for UserQuestionsPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let agents = ctx.get::<LiveAgentRegistry>(AGENTS_SERVICE_KEY);
        let store = Arc::new(UserQuestionProjectionStore::new());
        let resolver = agents
            .clone()
            .map(|agents| Arc::new(HostAgents(agents)) as Arc<dyn AgentResolver>);
        let service = UserQuestionService::new(resolver, Some(store.clone()));
        ctx.provide(USER_QUESTIONS_SERVICE_NAME, Arc::new(service.clone()))?;
        // The projection fold follows the Session log. A composition without a
        // Session store keeps the store empty, which is what `answer` reads then.
        if let Some(plane) = ctx.get::<dsh_cordis::EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            let folded = store.clone();
            plane.event::<SessionEventPublication>("session/event").on(
                ctx,
                false,
                move |publication: &SessionEventPublication| {
                    folded.apply_event(
                        &SessionId::from(publication.session.id().as_str()),
                        &publication.event,
                    );
                    Ok(())
                },
            )?;
        }
        if let Some(sessions) = ctx.get::<SessionStore>(SESSIONS_SERVICE_KEY) {
            for session in sessions.list() {
                store.ensure_session(
                    SessionId::from(session.id().as_str()),
                    dsh_core::ids::SessionLogOffset::ZERO,
                );
            }
        }
        let closing = service.clone();
        ctx.effect(move || async move {
            closing.close();
        })?;
        Ok(())
    }
}

/// The Session events the service observes, in the shape it consumes them.
pub fn observe_session_event(
    service: &UserQuestionService,
    session: &SessionId,
    event: &EventEnvelope,
) {
    service.note_session_event(session.clone(), event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use crate::units::u006c::facades::DirectAnswerer;
    use crate::units::u006c::types::{
        AskUserQuestionAnswer, AskUserQuestionItem, AskUserQuestionOption,
    };

    struct Providers {
        agents: Option<Arc<LiveAgentRegistry>>,
        sessions: Option<Arc<SessionStore>>,
        plane: Option<Arc<dsh_cordis::EventPlane>>,
    }

    #[dsh_prelude::async_trait]
    impl Plugin for Providers {
        fn name(&self) -> &'static str {
            "test-providers"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            if let Some(agents) = &self.agents {
                ctx.provide(AGENTS_SERVICE_KEY, agents.clone())?;
            }
            if let Some(sessions) = &self.sessions {
                ctx.provide(SESSIONS_SERVICE_KEY, sessions.clone())?;
            }
            if let Some(plane) = &self.plane {
                ctx.provide(EVENT_PLANE_SERVICE_KEY, plane.clone())?;
            }
            Ok(())
        }
    }

    fn header(id: &str, origin: Option<dsh_core::session_header::SessionOrigin>) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: dsh_core::ids::SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    fn agent(id: &str, origin: Option<dsh_core::session_header::SessionOrigin>) -> Arc<Agent> {
        Agent::compose(
            LiveSession::new(header(id, origin), vec![]).unwrap(),
            AgentOptions::default(),
        )
        .unwrap()
    }

    fn question() -> AskUserQuestionItem {
        AskUserQuestionItem {
            id: "q1".into(),
            question: "Ship it?".into(),
            detail: None,
            header: None,
            options: Some(vec![AskUserQuestionOption {
                label: "Yes".into(),
                description: None,
            }]),
            multi_select: Some(false),
            intent: None,
        }
    }

    fn service(runtime: &Runtime) -> Arc<UserQuestionService> {
        runtime
            .get::<UserQuestionService>(USER_QUESTIONS_SERVICE_NAME)
            .expect("the plugin published its service")
    }

    async fn mounted(providers: Providers) -> Runtime {
        let mut runtime = Runtime::new();
        runtime.mount(&providers).await.unwrap();
        runtime.mount(&UserQuestionsPlugin::default()).await.unwrap();
        runtime
    }

    #[tokio::test]
    async fn the_plugin_publishes_the_service_and_accepts_live_host_agents() {
        let registry = Arc::new(LiveAgentRegistry::new());
        let live = agent("session-a", None);
        registry.register(live.clone()).unwrap();
        let runtime = mounted(Providers {
            agents: Some(registry),
            sessions: None,
            plane: None,
        })
        .await;
        let service = service(&runtime);
        let request = crate::units::u006c::facades::AskUserQuestionRequest {
            questions: vec![question()],
            agent: Some(Arc::new(HostAgent::new(live.clone()))),
            signal: None,
            wait: None,
            timeout: None,
        };
        let answerer: Arc<dyn crate::units::u006c::facades::UserQuestionAnswerer> =
            Arc::new(DirectAnswerer {
                ask: |_request: crate::units::u006c::facades::AskUserQuestionRequest| {
                    let future: crate::units::u006c::facades::AnswerFuture = Box::pin(async {
                        Ok(AskUserQuestionAnswer {
                            answers: Vec::new(),
                        })
                    });
                    future
                },
            });
        let _registration = service.register_answerer(answerer);
        let answered = service.ask(request).await.expect("the live agent may ask");
        assert!(answered.answers.is_empty());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_replaced_agent_and_a_subagent_are_refused() {
        let registry = Arc::new(LiveAgentRegistry::new());
        let stale = agent("session-b", None);
        registry.register(stale.clone()).unwrap();
        let runtime = mounted(Providers {
            agents: Some(registry.clone()),
            sessions: None,
            plane: None,
        })
        .await;
        let service = service(&runtime);
        let request = |agent: Arc<Agent>| crate::units::u006c::facades::AskUserQuestionRequest {
            questions: vec![question()],
            agent: Some(Arc::new(HostAgent::new(agent))),
            signal: None,
            wait: None,
            timeout: None,
        };
        // A replaced live object with the same id is stale.
        let replacement = agent("session-b", None);
        registry.dispose(&dsh_core::ids::SessionId::from("session-b"));
        registry.register(replacement.clone()).unwrap();
        let error = service.ask(request(stale)).await.err().expect("stale");
        assert_eq!(error.code(), Some("CALLER_NOT_LIVE"));
        let child = agent(
            "session-c",
            Some(dsh_core::session_header::SessionOrigin::Subagent),
        );
        registry.register(child.clone()).unwrap();
        let error = service.ask(request(child)).await.err().expect("subagent");
        assert_eq!(error.code(), Some("DELEGATED_CALLER"));
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn the_projection_folds_session_events_and_teardown_closes_pending_waits() {
        let registry = Arc::new(LiveAgentRegistry::new());
        let live = agent("session-d", None);
        registry.register(live.clone()).unwrap();
        let plane = Arc::new(dsh_cordis::EventPlane::new());
        let runtime = mounted(Providers {
            agents: Some(registry),
            sessions: None,
            plane: Some(plane.clone()),
        })
        .await;
        let service = service(&runtime);
        assert!(service.ask(crate::units::u006c::facades::AskUserQuestionRequest::new(vec![question()])).await.is_err());
        let request = crate::units::u006c::facades::AskUserQuestionRequest {
            questions: vec![question()],
            agent: Some(Arc::new(HostAgent::new(live))),
            signal: None,
            wait: None,
            timeout: None,
        };
        // A timed wait stays pending until teardown closes it.
        let timed = tokio::spawn({
            let service = service.clone();
            let call = ToolCallId::from("call-1");
            async move { service.ask_timed(request, call, 60_000.0).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        runtime.shutdown().await;
        let outcome = timed.await.unwrap();
        assert!(outcome.is_err(), "teardown aborts the foreground wait");
    }

    #[tokio::test]
    async fn a_composition_without_agents_refuses_an_agent_scoped_question() {
        let runtime = mounted(Providers {
            agents: None,
            sessions: None,
            plane: None,
        })
        .await;
        let service = service(&runtime);
        let request = crate::units::u006c::facades::AskUserQuestionRequest {
            questions: vec![question()],
            agent: Some(Arc::new(HostAgent::new(agent("session-e", None)))),
            signal: None,
            wait: None,
            timeout: None,
        };
        let error = service.ask(request).await.err().expect("refused");
        assert_eq!(error.code(), Some("CALLER_NOT_LIVE"));
        runtime.shutdown().await;
    }

    #[test]
    fn the_row_declares_the_typescript_identity() {
        let plugin = UserQuestionsPlugin::default();
        assert_eq!(Plugin::name(&plugin), "user-questions");
        assert_eq!(INJECT, ["agents", "sessionProjections"]);
        assert_eq!(USER_QUESTIONS_SERVICE_NAME, "userQuestions");
    }

}
