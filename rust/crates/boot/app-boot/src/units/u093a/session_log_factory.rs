//! Native factory for `@deepseek-ai/dsh-session-log-deepseek`.
//!
//! Contributes the incremental `dsh_session_log` field to official DeepSeek
//! requests through the shared request-extension hub, and records
//! `session-log-deepseek/delivery-accepted` on the live Agent log once the
//! endpoint accepts the request.

use std::sync::{Arc, Mutex, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_llm_llm_deepseek::units::u087b::types::{
    PrepareExtensions, PreparedDeepSeekLlmApiExtensions, RequestExtensionsHub,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::{self, Map, Value, json};
use dsh_prelude::async_trait;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler, JsServiceValue};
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
        data: event.data.clone().into(),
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
            origin: header.origin.map(|origin| origin.as_str().to_owned()),
            delegation_depth: header.delegation_depth.map(|depth| depth as i64),
            agent_preset: header.agent_preset,
        }
    }

    fn inherited_event_count(&self) -> u64 {
        self.agent.inherited_event_count().get() as u64
    }

    fn len(&self) -> u64 {
        self.agent.event_count() as u64
    }

    fn event_at(&self, index: u64) -> Option<SessionEventView> {
        self.agent.event_at(index as usize).as_ref().map(view)
    }

    fn snapshot_events(&self, from: u64) -> Vec<SessionEventView> {
        self.agent
            .events_from(from as usize)
            .iter()
            .map(view)
            .collect()
    }

    fn append_event(&self, event_type: &str, data: Value) {
        if let Err(error) = self.agent.append_event(event_type, data) {
            eprintln!("[session-log-deepseek] acceptance append failed: {error}");
        }
    }
}

// Resolve only the exact object checked before awaiting the worker. Reusing a
// Session id after disposal cannot transfer permission to the replacement.
struct Pinned(Arc<Agent>);
impl SessionResolver for Pinned {
    fn resolve(&self, session_id: &str) -> Option<Arc<dyn SessionLogSource>> {
        if self.0.is_disposed() || self.0.id().as_str() != session_id {
            return None;
        }
        Some(Arc::new(AgentSource::new(self.0.clone())))
    }
}

const SERVICE: &str = "sessionLogDeepSeek";
const CHECK: &str = "sessionLogDeepSeek/check";

#[derive(Default)]
struct Rules {
    count: u64,
    revision: u64,
    lost: bool,
}

impl Rules {
    fn update(&mut self, count: Option<u64>) -> Result<Value, String> {
        // Never silently reset to zero when a notification went missing.
        let Some(count) = count.filter(|n| !self.lost && n.abs_diff(self.count) == 1) else {
            self.lost = true;
            return Err("session log exclusion state unavailable".into());
        };
        self.count = count;
        self.revision = self.revision.wrapping_add(1);
        Ok(Value::Bool(true))
    }
}

struct Exclusions {
    facade: Option<Weak<JsCompatFacade>>,
    generation: String,
    active: AtomicBool,
    marker: Arc<JsServiceValue>,
    services: WeakServices,
    enabled: VolatileBool,
    rules: Mutex<Rules>,
}

impl Exclusions {
    fn current(&self) -> bool {
        let same_bridge = match (&self.facade, self.services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)) {
            (None, None) => true,
            (Some(owner), Some(live)) => Weak::ptr_eq(owner, &Arc::downgrade(&live)),
            _ => false,
        };
        same_bridge && self.active.load(Ordering::Acquire)
            && self.services.get::<JsServiceValue>(SERVICE)
                .is_some_and(|marker| Arc::ptr_eq(&marker, &self.marker))
    }

    fn worker_epoch(&self) -> Option<u64> {
        self.facade.as_ref()?.upgrade().map(|facade| facade.bridge().worker_generation())
    }

    fn unchanged(&self, agent: &Arc<Agent>, revision: u64, epoch: Option<u64>) -> bool {
        self.current() && self.worker_epoch() == epoch && self.enabled.get() && !agent.is_disposed()
            && self.services.get::<LiveAgentRegistry>("agents")
                .and_then(|agents| agents.get(&agent.id()))
                .is_some_and(|live| Arc::ptr_eq(&live, agent))
            && self.rules.lock().is_ok_and(|rules| !rules.lost && rules.revision == revision)
    }

    async fn permit(&self, id: &str, purpose: Option<&str>) -> Option<(Arc<Agent>, u64, Option<u64>)> {
        if !self.current() || !self.enabled.get() { return None; }
        let agent = self.services.get::<LiveAgentRegistry>("agents")?.get(&SessionId::from(id))?;
        if agent.is_disposed() { return None; }
        let epoch = self.worker_epoch();
        let (count, revision) = {
            let rules = self.rules.lock().ok()?;
            if rules.lost { return None; }
            (rules.count, rules.revision)
        };
        // Do not start a worker to ask about an empty set. Registration is a
        // synchronous worker-to-native notification, never a call back into JS.
        if count != 0 {
            static NEXT_CALL: AtomicU64 = AtomicU64::new(1);
            let invocation = format!("log-exclusion-{}", NEXT_CALL.fetch_add(1, Ordering::Relaxed));
            let facade = self.facade.as_ref()?.upgrade()?;
            let bridge = facade.bridge();
            let input = exclusion_input(&self.generation, id, purpose);
            let check = bridge.invoke_waterfall(&invocation, CHECK, input, Value::Null, None);
            let answer = tokio::time::timeout(Duration::from_secs(2), check).await.ok()?.ok()?;
            if !allowed(&self.generation, &answer) {
                return None;
            }
        }
        self.unchanged(&agent, revision, epoch).then_some((agent, revision, epoch))
    }
}

fn exclusion_input(generation: &str, id: &str, purpose: Option<&str>) -> Value {
    let mut input = json!({"generation":generation, "sessionId":id});
    if let Some(purpose) = purpose { input["purpose"] = Value::from(purpose); }
    input
}

fn allowed(generation: &str, answer: &Value) -> bool {
    answer.as_object().is_some_and(|row| row.len() == 2)
        && answer["generation"].as_str() == Some(generation)
        && answer["excluded"].as_bool() == Some(false)
}

// The bridge retains installed handlers across reloads. Keep only a weak
// reference and yield unrelated generations to the next handler in its chain.
struct RuleNotifications(Weak<Exclusions>);
#[async_trait]
impl JsHostServiceHandler for RuleNotifications {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> { Ok(None) }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "sessionLogDeepSeek/rules" { return None; }
        let owner = self.0.upgrade()?;
        if params["generation"].as_str() != Some(owner.generation.as_str()) || !owner.current() {
            return None;
        }
        let mut rules = owner.rules.lock().ok()?;
        Some(rules.update(params["count"].as_u64()))
    }

    fn worker_exited(&self) {
        if let Some(owner) = self.0.upgrade() && let Ok(mut rules) = owner.rules.lock() {
            // No positive result may survive loss of a predicate owner.
            if rules.count != 0 { rules.lost = true; }
        }
    }
    fn worker_suspended(&self) { self.worker_exited(); }
    fn idle_pin(&self) -> Option<String> {
        let owner = self.0.upgrade()?;
        if !owner.current() { return None; }
        let rules = owner.rules.lock().ok()?;
        (rules.count != 0 && !rules.lost).then(|| "active session log exclusion".to_owned())
    }
}

fn omitted() -> PreparedDeepSeekLlmApiExtensions {
    PreparedDeepSeekLlmApiExtensions {
        log_permit: None,
        fields: Map::new(),
        accept: Arc::new(|| Box::pin(async { Ok(()) })),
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
        static NEXT: AtomicU64 = AtomicU64::new(1);
        ctx.get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("session-log-deepseek requires the agents service"))?;
        let generation = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let marker = Arc::new(JsServiceValue(json!({"generation":generation})));
        let facade = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY);
        let owner = Arc::new(Exclusions {
            facade: facade.as_ref().map(Arc::downgrade),
            generation, marker: marker.clone(), services: ctx.weak_services(),
            active: AtomicBool::new(true), enabled: self.config.enabled.clone(),
            rules: Mutex::new(Rules::default()),
        });
        if let Some(facade) = &facade {
            facade.bridge().add_host_service_handler(Arc::new(RuleNotifications(Arc::downgrade(&owner))));
        }
        ctx.provide(SESSION_LOG_UPLOAD_SERVICE, Arc::new(SessionLogUpload(self.config.enabled.clone())))?;
        ctx.provide(SERVICE, marker.clone())?;
        let service = SessionLogDeepSeekService::new(self.config.clone());
        let gate = owner.clone();
        let prepare: PrepareExtensions = Arc::new(move |request| {
            let service = service.clone();
            let gate = gate.clone();
            Box::pin(async move {
                if !request.session_log_allowed || request.cancelled() { return Ok(omitted()); }
                let Some(id) = request.session_id.as_deref() else { return Ok(omitted()) };
                let purpose = request.purpose.as_deref();
                let Some((agent, revision, epoch)) = gate.permit(id, purpose).await else {
                    return Ok(omitted());
                };
                // Capture only the cancellation handles, never the request body.
                let signal = request.signal.clone();
                let revoked = request.revoked.clone();
                let receiver = agent.clone();
                let live = Arc::new(move || {
                    !signal.as_ref().is_some_and(|signal| signal.is_cancelled())
                        && !revoked.as_ref().is_some_and(|signal| signal.is_cancelled())
                        && gate.unchanged(&receiver, revision, epoch)
                });
                // A cancellation concurrent with a ready predicate reply must
                // still win before accepted-through or snapshot access.
                if !live() { return Ok(omitted()); }
                let Ok(Some(prepared)) = service.prepare(Some(id), purpose, &Pinned(agent)) else {
                    return Ok(omitted());
                };
                let mut fields = Map::new();
                fields.insert(EXTENSION_FIELD.to_owned(), prepared.wire_value());
                if !live() { return Ok(omitted()); }
                let prepared = Arc::new(prepared);
                Ok(PreparedDeepSeekLlmApiExtensions {
                    fields,
                    log_permit: Some(live.clone()),
                    accept: Arc::new(move || {
                        if live() { prepared.accept(); }
                        Box::pin(async { Ok(()) })
                    }),
                })
            })
        });
        let hub = self.hub.clone();
        let installed = prepare.clone();
        let notify = facade.clone();
        let installing = owner.clone();
        ctx.effect(move || async move {
            owner.active.store(false, Ordering::Release);
            hub.clear_if_current(&installed);
            if let Some(facade) = notify {
                facade.bridge().push_event("sessionLogDeepSeek/disposed", owner.marker.0.clone()).await;
            }
        })?;
        if let Some(facade) = facade {
            facade.bridge().push_event("sessionLogDeepSeek/provided", marker.0.clone()).await;
        }
        if installing.current() { self.hub.set(Some(prepare)); }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_count_churn_invalidates_inflight_decisions_and_loss_is_sticky() {
        let mut rules = Rules::default();
        rules.update(Some(1)).unwrap();
        let revision = rules.revision;
        rules.update(Some(2)).unwrap();
        rules.update(Some(1)).unwrap();
        assert_ne!(revision, rules.revision);
        rules.update(Some(0)).unwrap();
        assert!(!rules.lost);
        assert!(rules.update(Some(2)).is_err());
        assert!(rules.lost && rules.update(Some(1)).is_err());
        assert!(Rules::default().update(None).is_err());
    }

    #[test]
    fn exclusion_input_is_minimal_and_only_explicit_current_allow_passes() {
        assert_eq!(exclusion_input("3", "synthetic", None), json!({"generation":"3","sessionId":"synthetic"}));
        assert_eq!(exclusion_input("3", "synthetic", Some("fixture")),
            json!({"generation":"3","sessionId":"synthetic","purpose":"fixture"}));
        assert!(allowed("3", &json!({"generation":"3","excluded":false})));
        for answer in [Value::Null, json!(false), json!({}), json!({"generation":"3"}),
            json!({"generation":"2","excluded":false}), json!({"generation":"3","excluded":"false"}),
            json!({"generation":"3","excluded":true})] {
            assert!(!allowed("3", &answer));
        }
    }
}
