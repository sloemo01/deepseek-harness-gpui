//! Native factory for `@deepseek-ai/dsh-session-log-deepseek`.
//!
//! Contributes the incremental `dsh_session_log` field to official DeepSeek
//! requests through the shared request-extension hub, and records
//! `session-log-deepseek/delivery-accepted` on the live Agent log once the
//! endpoint accepts the request.

use std::sync::Arc;

use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_llm_llm_deepseek::units::u087b::types::{
    PrepareExtensions, PreparedDeepSeekLlmApiExtensions, RequestExtensionsHub,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::{self, Map, Value};
use dsh_prelude::async_trait;
use dsh_cordis::{Context, Plugin};
use dsh_session_session_log_deepseek::units::u032b::{
    Config, EXTENSION_FIELD, SessionEventView, SessionHeaderView, SessionLogDeepSeekService,
    SessionLogSource, SessionResolver, SurfaceOp, VolatileBool,
};

use super::{NativeFactory, Registry};

struct AgentSource {
    agent: Arc<Agent>,
    id: String,
}

impl AgentSource {
    fn new(agent: Arc<Agent>) -> Self {
        let id = agent.id().as_str().to_owned();
        Self { agent, id }
    }
}

fn view(event: &EventEnvelope) -> SessionEventView {
    let surface_op = event.surface_op.as_ref().and_then(|op| match op {
        Value::String(kind) if kind == "append" => Some(SurfaceOp::Append),
        Value::Object(map) if map.get("op").and_then(Value::as_str) == Some("replace") => {
            Some(SurfaceOp::Replace {
                start_seq: map.get("startSeq").and_then(Value::as_i64)?,
                end_seq: map.get("endSeq").and_then(Value::as_i64)?,
            })
        }
        _ => None,
    });
    let source_event_seqs = event.source_event_seqs.as_ref().and_then(|seqs| {
        seqs.as_array()?
            .iter()
            .map(Value::as_i64)
            .collect::<Option<Vec<_>>>()
    });
    SessionEventView {
        event_type: event.kind.clone(),
        seq: event.seq.get() as i64,
        time: event.time as f64,
        data: event.data.clone(),
        ignorable: event.ignorable == Some(true),
        surface_op,
        source_event_seqs,
        raw_surface_op: event.surface_op.clone(),
        raw_source_event_seqs: event.source_event_seqs.clone(),
    }
}

impl SessionLogSource for AgentSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn header(&self) -> SessionHeaderView {
        let header = self.agent.header();
        SessionHeaderView {
            version: i64::from(header.version),
            id: header.id.as_str().to_owned(),
            created_at: header.created_at as f64,
            cwd: header.cwd,
            parent_session: header.parent_session.map(|id| id.as_str().to_owned()),
            is_seeded: header.is_seeded,
            origin: header.origin.map(|_| "subagent".to_owned()),
            delegation_depth: header.delegation_depth.map(|depth| depth as i64),
            agent_preset: header.agent_preset,
        }
    }

    fn inherited_event_count(&self) -> u64 {
        self.agent.inherited_event_count().get() as u64
    }

    fn len(&self) -> u64 {
        self.agent.events().len() as u64
    }

    fn event_at(&self, index: u64) -> Option<SessionEventView> {
        self.agent.events().get(index as usize).map(view)
    }

    fn snapshot_events(&self, from: u64) -> Vec<SessionEventView> {
        self.agent
            .events()
            .iter()
            .skip(from as usize)
            .map(view)
            .collect()
    }

    fn append_event(&self, event_type: &str, data: Value) {
        if let Err(error) = self.agent.append_event(event_type, data) {
            eprintln!("[session-log-deepseek] acceptance append failed: {error}");
        }
    }
}

struct Resolver(LiveAgentRegistry);

impl SessionResolver for Resolver {
    fn resolve(&self, session_id: &str) -> Option<Arc<dyn SessionLogSource>> {
        self.0
            .get(&SessionId::from(session_id))
            .map(|agent| Arc::new(AgentSource::new(agent)) as Arc<dyn SessionLogSource>)
    }
}

/// Service name of [`SessionLogUpload`].
pub const SESSION_LOG_UPLOAD_SERVICE: &str = "sessionLogDeepSeek.upload";

/// Whether the mounted plugin adds Session logs to official DeepSeek requests.
pub struct SessionLogUpload(VolatileBool);

impl SessionLogUpload {
    /// A switch with its starting value.
    pub fn new(enabled: bool) -> Self {
        Self(VolatileBool::new(enabled))
    }

    /// Apply from the next request on.
    pub fn set(&self, enabled: bool) {
        self.0.set(enabled);
    }

    /// The value the next request reads.
    pub fn enabled(&self) -> bool {
        self.0.get()
    }
}

struct SessionLogPlugin {
    hub: Arc<RequestExtensionsHub>,
    config: Config,
}

#[async_trait]
impl Plugin for SessionLogPlugin {
    fn name(&self) -> &'static str {
        "session-log-deepseek"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = ctx
            .get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("session-log-deepseek requires the agents service"))?;
        ctx.provide(
            SESSION_LOG_UPLOAD_SERVICE,
            Arc::new(SessionLogUpload(self.config.enabled.clone())),
        )?;
        let service = SessionLogDeepSeekService::new(self.config.clone());
        let resolver = Arc::new(Resolver((*agents).clone()));
        let prepare: PrepareExtensions = Arc::new(move |request| {
            let service = service.clone();
            let resolver = resolver.clone();
            Box::pin(async move {
                let prepared = service
                    .prepare(
                        request.session_id.as_deref(),
                        request.purpose.as_deref(),
                        resolver.as_ref(),
                    )
                    .map_err(|error| error.to_string())?;
                let mut fields = Map::new();
                let accept: Arc<
                    dyn Fn() -> dsh_llm_llm_deepseek::units::u087b::types::BoxFutureSend<
                            Result<(), String>,
                        > + Send
                        + Sync,
                > = match prepared {
                    Some(prepared) => {
                        fields.insert(EXTENSION_FIELD.to_owned(), prepared.wire_value());
                        let prepared = Arc::new(prepared);
                        Arc::new(move || {
                            let prepared = prepared.clone();
                            Box::pin(async move {
                                prepared.accept();
                                Ok(())
                            })
                        })
                    }
                    None => Arc::new(|| Box::pin(async { Ok(()) })),
                };
                Ok(PreparedDeepSeekLlmApiExtensions { fields, accept })
            })
        });
        self.hub.set(Some(prepare));
        let hub = self.hub.clone();
        ctx.effect(move || async move {
            hub.set(None);
        })?;
        Ok(())
    }
}

struct SessionLogFactory {
    hub: Arc<RequestExtensionsHub>,
    required: [String; 1],
}

impl NativeFactory for SessionLogFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mut resolved = Config::default();
        if let Some(object) = config.as_object() {
            if let Some(enabled) = object.get("enabled") {
                resolved.enabled = VolatileBool::new(
                    enabled
                        .as_bool()
                        .ok_or_else(|| anyhow!("session-log-deepseek: enabled must be a boolean"))?,
                );
            }
            if let Some(max_bytes) = object.get("maxBytes") {
                let bytes = max_bytes
                    .as_u64()
                    .ok_or_else(|| anyhow!("session-log-deepseek: maxBytes must be a positive integer"))?;
                resolved = resolved.with_max_bytes(bytes).map_err(|error| anyhow!("{error}"))?;
            }
        }
        let _ = serde_json::Value::Null;
        Ok(Arc::new(SessionLogPlugin {
            hub: self.hub.clone(),
            config: resolved,
        }))
    }
}

/// Register the session-log factory over `hub`.
pub fn register_session_log_factory(registry: &mut Registry, hub: Arc<RequestExtensionsHub>) {
    registry.register_default(
        "@deepseek-ai/dsh-session-log-deepseek",
        Arc::new(SessionLogFactory {
            hub,
            required: ["agents".into()],
        }),
    );
}
