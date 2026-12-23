//! The `session-title` plugin: log-backed titles, deterministic fallback, and
//! the single optional title provider.
//!
//! Ported from `packages/session/session-title/src/index.ts`. The plugin owns
//! the oracle's composition: validate the resolved limits, publish
//! `sessionTitle`, subscribe the session lifecycle seams that drive automatic
//! title work, and dispose the service (aborting in-flight generation) when
//! the activation unloads.
//!
//! The `title` and `titleInput` session projections are registered by the
//! composition that owns the projection registry (`register_ready_units` and
//! the host's `titleInput` unit). The registry crate depends on the fold
//! owners, so this crate cannot link it back without a package cycle; the
//! projection state itself is the fold this crate exports
//! ([`title_projection_apply`] and [`title_input_apply`]).

use std::sync::Arc;

use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_session::units::u023a::{LiveSession, SessionEventPublication};
use dsh_llm_llm::units::u085b::GenerateOptions;
use dsh_llm_llm::units::u085c::runtime::{LlmRuntime, LlmStream, LlmStreamInterceptor, StreamNext};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio;

use crate::units::u037c::live::{LiveTitleSession, LiveTitleSessionStore, title_event_of};
use crate::units::u037c::{
    SessionTitleConfig, SessionTitleService, TitleEvent, TitleLogger, TitleSession,
    session_title_user_message_of,
};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "session-title";

/// Services the oracle injects.
pub const INJECT: [&str; 3] = ["sessions", "sessionProjections", "agents"];

/// Service key the title service is published under.
pub const SESSION_TITLE_SERVICE_KEY: &str = "sessionTitle";

/// Parse the plugin config: three required positive integers, with
/// `fallbackMaxBytes` capped by `maxTitleBytes`, exactly as
/// `SessionTitleConfig` declares.
pub fn parse_config(config: &Value) -> Result<SessionTitleConfig, String> {
    let object = config
        .as_object()
        .ok_or_else(|| "session-title: configuration is required".to_string())?;
    let positive = |name: &str| -> Result<usize, String> {
        let value = object
            .get(name)
            .ok_or_else(|| format!("session-title: {name} must be a positive integer"))?;
        let number = value
            .as_f64()
            .filter(|value| value.fract() == 0.0 && *value >= 1.0)
            .ok_or_else(|| format!("session-title: {name} must be a positive integer"))?;
        Ok(number as usize)
    };
    let config = SessionTitleConfig {
        fallback_max_words: positive("fallbackMaxWords")?,
        fallback_max_bytes: positive("fallbackMaxBytes")?,
        max_title_bytes: positive("maxTitleBytes")?,
    };
    config.validate().map_err(|error| error.0)?;
    Ok(config)
}

/// Warnings from the title service go through the runtime logger.
struct TracingLogger;

impl TitleLogger for TracingLogger {
    fn warn(&self, message: &str) {
        dsh_prelude::tracing::warn!("{message}");
    }
}

/// The session-title service plugin. The service is constructed in `apply`
/// from the activation's `agents` service, so the loader factory needs no
/// runtime handle.
pub struct SessionTitlePlugin {
    config: SessionTitleConfig,
}

impl SessionTitlePlugin {
    /// Construct from the already-validated config.
    pub fn new(config: SessionTitleConfig) -> Self {
        Self { config }
    }

    /// Construct from the raw loader config.
    pub fn from_value(config: &Value) -> Result<Self> {
        let config = parse_config(config).map_err(|error| anyhow!(error))?;
        Ok(Self::new(config))
    }

    /// Build the service over one live-agent registry.
    pub fn service(
        &self,
        agents: LiveAgentRegistry,
    ) -> Result<Arc<SessionTitleService>> {
        let store = LiveTitleSessionStore::new(agents);
        SessionTitleService::new(self.config, Arc::new(store), Arc::new(TracingLogger))
            .map_err(|error| anyhow!(error.to_string()))
    }
}

/// Adapt one live session to the title service's session facade.
fn facade(agents: &LiveAgentRegistry, session: &LiveSession) -> Option<Arc<dyn TitleSession>> {
    agents
        .get(&session.id())
        .map(|agent| LiveTitleSession::new(agent).into_facade())
}

/// Drive one committed session event, exactly the oracle's `session/event`
/// listener: eligible human messages ask for the fallback and may schedule
/// automatic work; a request header starts the scheduled work.
pub async fn handle_session_event(
    service: &Arc<SessionTitleService>,
    agents: &LiveAgentRegistry,
    session: &LiveSession,
    event: &EventEnvelope,
) {
    let Some(facade) = facade(agents, session) else {
        return;
    };
    let reduced = title_event_of(event);
    match &reduced {
        TitleEvent::UserMessage { seq, .. } => {
            if session_title_user_message_of(&reduced).is_none() {
                return;
            }
            let _ = service.on_user_message(&facade, *seq);
            // The oracle defers the fallback for every eligible message and
            // contains its failure to a warning.
            if let Err(error) = service.ensure_fallback(&facade).await
                && !service.is_disposed()
            {
                dsh_prelude::tracing::warn!(
                    "session \"{}\": fallback title update failed: {}",
                    facade.id(),
                    error
                );
            }
        }
        TitleEvent::Title { .. } | TitleEvent::Other { .. } => {}
        TitleEvent::RequestHeader {
            seq,
            provider,
            model,
        } => {
            if let Some((revision, through_seq)) =
                service.on_request_header(&facade, *seq)
            {
                let route = crate::units::u037c::SessionTitleModelIdentity {
                    provider: provider.clone(),
                    model: model.clone(),
                };
                if let Err(error) = service
                    .run_automatic(facade.clone(), revision, through_seq, Some(route))
                    .await
                {
                    dsh_prelude::tracing::warn!(
                        "session \"{}\": automatic title generation failed: {}",
                        facade.id(),
                        error
                    );
                }
            }
        }
    }
}

/// The `llm/stream` interceptor: start unchanged-route work from a loop
/// request. The oracle additionally requires its process-local agent-loop
/// request identity marker, which the native runtime does not carry; the
/// durable step boundary plus the exact route pair are the whole gate here.
struct MainRequestInterceptor {
    service: Arc<SessionTitleService>,
    agents: LiveAgentRegistry,
    handle: tokio::runtime::Handle,
}

impl LlmStreamInterceptor for MainRequestInterceptor {
    fn intercept(&self, options: GenerateOptions, next: StreamNext) -> LlmStream {
        let Some(session_id) = options.session_id.clone() else {
            return next();
        };
        let Some(agent) = self.agents.get(&SessionId::from(session_id.as_str())) else {
            return next();
        };
        let facade = LiveTitleSession::new(agent).into_facade();
        if let Some((revision, through_seq)) =
            self.service.on_main_request(&facade, &options.provider, &options.model)
        {
            let service = Arc::clone(&self.service);
            let route = crate::units::u037c::SessionTitleModelIdentity {
                provider: options.provider.clone(),
                model: options.model.clone(),
            };
            self.handle.spawn(async move {
                if let Err(error) = service
                    .run_automatic(facade, revision, through_seq, Some(route))
                    .await
                {
                    dsh_prelude::tracing::warn!(
                        "session \"{session_id}\": automatic title generation failed: {error}"
                    );
                }
            });
        }
        next()
    }
}

#[dsh_prelude::async_trait]
impl Plugin for SessionTitlePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = ctx
            .get::<LiveAgentRegistry>(INJECT[2])
            .ok_or_else(|| anyhow!("session-title requires the `agents` service"))?;
        let service = self.service((*agents).clone())?;
        ctx.provide_dynamic(SESSION_TITLE_SERVICE_KEY, Arc::clone(&service))?;
        let disposing = Arc::clone(&service);
        ctx.effect(move || async move {
            disposing.dispose();
        })?;
        let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) else {
            return Ok(());
        };
        let handling = Arc::clone(&service);
        let handler_agents = (*agents).clone();
        let handle = tokio::runtime::Handle::try_current().ok();
        plane
            .event::<SessionEventPublication>("session/event")
            .on(ctx, false, move |publication: &SessionEventPublication| {
                let Some(handle) = handle.clone() else {
                    return Ok(());
                };
                let service = Arc::clone(&handling);
                let agents = handler_agents.clone();
                let session = publication.session.clone();
                let event = publication.event.clone();
                handle.spawn(async move {
                    handle_session_event(&service, &agents, &session, &event).await;
                });
                Ok(())
            })?;
        let disposing = Arc::clone(&service);
        plane
            .event::<LiveSession>("session/disposed")
            .on(ctx, false, move |session: &LiveSession| {
                disposing.on_session_disposed(&session.id().0);
                Ok(())
            })?;
        if let Some(llm) = ctx.get::<LlmRuntime>("llm") {
            let subscription = llm.on_stream_interceptor(Arc::new(MainRequestInterceptor {
                service: Arc::clone(&service),
                agents: (*agents).clone(),
                handle: tokio::runtime::Handle::current(),
            }));
            ctx.effect(move || async move {
                subscription.dispose();
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    struct PlaneProvider(Arc<EventPlane>);

    #[dsh_prelude::async_trait]
    impl Plugin for PlaneProvider {
        fn name(&self) -> &'static str {
            "cordis-event-plane"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(EVENT_PLANE_SERVICE_KEY, Arc::clone(&self.0))?;
            Ok(())
        }
    }

    struct AgentsProvider(LiveAgentRegistry);

    #[dsh_prelude::async_trait]
    impl Plugin for AgentsProvider {
        fn name(&self) -> &'static str {
            "agents"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("agents", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    fn config() -> SessionTitleConfig {
        SessionTitleConfig {
            fallback_max_words: 8,
            fallback_max_bytes: 200,
            max_title_bytes: 400,
        }
    }

    fn activate(registry: &LiveAgentRegistry, id: &str) -> Arc<LiveSession> {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(id), 0), Vec::new())
            .expect("session");
        registry
            .activate(session.clone(), AgentOptions::default())
            .expect("agent");
        Arc::new(session)
    }

    /// Append one human message and return the committed envelope, exactly the
    /// shape the event plane publishes to the plugin.
    fn append_message(session: &LiveSession, text: &str) -> EventEnvelope {
        session
            .append(dsh_core_session::units::u023a::SessionEventInput {
                kind: "user/message".into(),
                data: json!({
                    "id": format!("m{}", session.len()),
                    "role": "user",
                    "source": {"kind": "user"},
                    "content": [{"type": "text", "text": text}]
                }),
                surface_op: Some(json!("append")),
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("append message")
    }

    #[tokio::test]
    async fn apply_publishes_the_session_title_service() {
        let registry = LiveAgentRegistry::new();
        let mut runtime = Runtime::new();
        runtime
            .mount(&AgentsProvider(registry.clone()))
            .await
            .unwrap();
        let plugin = SessionTitlePlugin::new(config());
        runtime.mount(&plugin).await.unwrap();
        assert!(
            runtime
                .get::<SessionTitleService>(SESSION_TITLE_SERVICE_KEY)
                .is_some()
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_human_message_appends_the_deterministic_fallback_title() {
        let registry = LiveAgentRegistry::new();
        let session = activate(&registry, "title-fallback");
        let service = SessionTitlePlugin::new(config())
            .service(registry.clone())
            .unwrap();
        let event = append_message(&session, "fix the flaky test");
        handle_session_event(&service, &registry, &session, &event).await;
        let titles: Vec<Value> = session
            .events()
            .into_iter()
            .filter(|event| event.kind == "session/title")
            .map(|event| event.data.into())
            .collect();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0]["title"], "fix the flaky test");
        assert_eq!(titles[0]["source"]["kind"], "fallback");
        assert_eq!(titles[0]["messageSeqs"], json!([0]));
    }

    #[tokio::test]
    async fn a_non_user_message_appends_nothing() {
        let registry = LiveAgentRegistry::new();
        let session = activate(&registry, "title-ignored");
        let service = SessionTitlePlugin::new(config())
            .service(registry.clone())
            .unwrap();
        let mut event = append_message(&session, "from a tool");
        event.data["source"] = json!({"kind": "tool"});
        handle_session_event(&service, &registry, &session, &event).await;
        assert!(
            session
                .events()
                .iter()
                .all(|event| event.kind != "session/title")
        );
    }

    #[tokio::test]
    async fn the_event_plane_wiring_is_registered_and_disposed_with_the_plugin() {
        let registry = LiveAgentRegistry::new();
        let plane = Arc::new(EventPlane::new());
        let mut runtime = Runtime::new();
        runtime.mount(&PlaneProvider(Arc::clone(&plane))).await.unwrap();
        runtime.mount(&AgentsProvider(registry.clone())).await.unwrap();
        let plugin = SessionTitlePlugin::new(config());
        runtime.mount(&plugin).await.unwrap();
        assert_eq!(
            plane
                .event::<SessionEventPublication>("session/event")
                .listener_count(),
            1
        );
        assert_eq!(
            plane.event::<LiveSession>("session/disposed").listener_count(),
            1
        );
        runtime.shutdown().await;
        assert_eq!(
            plane
                .event::<SessionEventPublication>("session/event")
                .listener_count(),
            0
        );
    }

    #[test]
    fn config_requires_positive_integers_and_ordered_byte_caps() {
        assert!(
            parse_config(&json!({
                "fallbackMaxWords": 8,
                "fallbackMaxBytes": 200,
                "maxTitleBytes": 400
            }))
            .is_ok()
        );
        assert_eq!(
            parse_config(&json!({})).unwrap_err(),
            "session-title: fallbackMaxWords must be a positive integer"
        );
        assert_eq!(
            parse_config(&json!(null)).unwrap_err(),
            "session-title: configuration is required"
        );
        assert_eq!(
            parse_config(&json!({
                "fallbackMaxWords": 0,
                "fallbackMaxBytes": 200,
                "maxTitleBytes": 400
            }))
            .unwrap_err(),
            "session-title: fallbackMaxWords must be a positive integer"
        );
        assert_eq!(
            parse_config(&json!({
                "fallbackMaxWords": 8,
                "fallbackMaxBytes": 1.5,
                "maxTitleBytes": 400
            }))
            .unwrap_err(),
            "session-title: fallbackMaxBytes must be a positive integer"
        );
        assert_eq!(
            parse_config(&json!({
                "fallbackMaxWords": 8,
                "fallbackMaxBytes": 500,
                "maxTitleBytes": 400
            }))
            .unwrap_err(),
            "session-title: fallbackMaxBytes must not exceed maxTitleBytes"
        );
    }
}
