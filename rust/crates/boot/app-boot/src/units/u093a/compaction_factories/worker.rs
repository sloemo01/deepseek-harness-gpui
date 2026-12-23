//! Scoped JS callers share the exact native compaction engine (including its
//! idle-task lock and durable log). Never initiate a model call on the sync
//! channel: a worker-backed model might itself need that worker to progress.
use super::{COMPACTION_SERVICE, CompactionSettings, ManualFailure};
use dsh_api_session_controller::units::u002::compaction::NativeCompaction;
use dsh_compaction_compaction_basic::units::u032a::{CompactionTrigger, ManualCompactionErrorCode};
use dsh_cordis::js_bridge::{
    JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler, JsServiceValue,
};
use dsh_cordis::{Cancellation, Context, WeakServices};
use dsh_core::ids::SessionId;
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_prelude::{
    anyhow, async_trait,
    futures::future::BoxFuture,
    serde_json::{self, Value, json},
    tokio,
    uuid::Uuid,
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub(in crate::units::u093a) const MARKER: &str = "compaction.workerBridge";
const MAX_CLAIMS: usize = 64;
const MAX_HANDOFF: Duration = Duration::from_secs(30);
type Answer = Result<Value, String>;
type Work = BoxFuture<'static, Answer>;

pub(super) fn install(ctx: &Context, settings: &Arc<CompactionSettings>) -> anyhow::Result<()> {
    let Some(bridge) = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) else {
        return Ok(());
    };
    bridge
        .bridge()
        .add_host_service_handler(bind(ctx, settings)?);
    Ok(())
}

fn bind(ctx: &Context, settings: &Arc<CompactionSettings>) -> anyhow::Result<Arc<Handler>> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let generation = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let marker = Arc::new(JsServiceValue(
        json!({"nativeCompaction":true,"generation":generation}),
    ));
    let owner = Arc::new(Owner {
        settings: Arc::downgrade(settings),
        services: ctx.weak_services(),
        lifetime: ctx.cancellation(),
        marker: marker.clone(),
        pool: Mutex::new(Pool::default()),
    });
    let weak = Arc::downgrade(&owner);
    let observer = weak.clone();
    ctx.on_service::<LiveAgentRegistry>("agents", move |agents| {
        let observer = observer.clone();
        agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Disposed
                && let Some(owner) = observer.upgrade()
            {
                owner.disposed(agent);
            }
        });
    })?;
    ctx.effect(move || async move {
        owner.reset(true);
    })?;
    ctx.provide(MARKER, marker)?;
    Ok(Arc::new(Handler {
        generation,
        owner: weak,
    }))
}

fn coded(code: &str, message: &str) -> String {
    json!({"code":code,"message":message}).to_string()
}
fn stale() -> String {
    coded(
        "gateway/service-unavailable",
        "compaction provider or Agent is no longer active",
    )
}
fn cancelled() -> String {
    coded("cancelled", "compaction request was cancelled")
}
fn failure(error: ManualFailure) -> String {
    use ManualCompactionErrorCode as Code;
    match error {
        ManualFailure::Unexpected(message) => message,
        ManualFailure::Expected(e) => coded(
            match e.code {
                Code::Busy => "busy",
                Code::Changed => "changed",
                Code::Cancelled => "cancelled",
                Code::Summary => "summary",
                Code::Commit => "commit",
                Code::Persistence => "persistence",
            },
            &e.message,
        ),
    }
}
fn text<'a>(p: &'a Value, k: &str) -> Result<&'a str, String> {
    p[k].as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("invalid compaction {k}"))
}
fn sequence(p: &Value, k: &str) -> Result<i64, String> {
    p[k].as_i64()
        .filter(|v| (0..=9_007_199_254_740_991).contains(v))
        .ok_or_else(|| format!("invalid compaction {k}"))
}

fn reserve_work(
    engine: &Arc<NativeCompaction>,
    p: &Value,
    signal: CancellationToken,
) -> Result<Work, String> {
    let engine = engine.clone();
    match text(p, "operation")? {
        "compactNow" => {
            let command = p
                .get("sourceCommandId")
                .map(|_| text(p, "sourceCommandId").map(str::to_owned))
                .transpose()?;
            // This constructor claims maintenance synchronously, before the
            // worker regains control. Dropping the unpolled job releases it.
            let reserved = engine.reserve_manual(command, signal).map_err(failure)?;
            Ok(Box::pin(async move {
                serde_json::to_value(reserved.await.map_err(failure)?).map_err(|e| e.to_string())
            }))
        }
        "compactIfNeeded" => {
            let trigger = match text(p, "trigger")? {
                "pressure" => CompactionTrigger::Pressure,
                "context-overflow" => CompactionTrigger::ContextOverflow,
                _ => return Err("invalid compaction trigger".into()),
            };
            Ok(Box::pin(async move {
                let result = engine
                    .compact_if_needed(trigger, signal)
                    .await
                    .map_err(failure)?;
                serde_json::to_value(result).map_err(|e| e.to_string())
            }))
        }
        "compactRegion" => {
            let start = sequence(p, "start")?;
            let end = sequence(p, "end")?;
            Ok(Box::pin(async move {
                let result = engine
                    .compact_region(start, end, signal)
                    .await
                    .map_err(failure)?;
                serde_json::to_value(result).map_err(|e| e.to_string())
            }))
        }
        _ => Err("unknown compaction operation".into()),
    }
}

struct Claim {
    agent: Weak<Agent>,
    engine: Weak<NativeCompaction>,
    signal: CancellationToken,
    // None after the sole consumer has taken ownership; cancellation still
    // reaches it while its transaction is settling.
    work: Option<Work>,
}
impl Drop for Claim {
    fn drop(&mut self) {
        self.signal.cancel();
    }
}
#[derive(Default)]
struct Pool {
    closed: bool,
    epoch: u64,
    claims: HashMap<String, Claim>,
}
struct Owner {
    services: WeakServices,
    lifetime: Cancellation,
    marker: Arc<JsServiceValue>,
    settings: Weak<CompactionSettings>,
    pool: Mutex<Pool>,
}
impl Owner {
    fn settings(&self) -> Result<Arc<CompactionSettings>, String> {
        if self.lifetime.is_cancelled()
            || !self
                .services
                .get::<JsServiceValue>(MARKER)
                .is_some_and(|m| Arc::ptr_eq(&m, &self.marker))
        {
            return Err(stale());
        }
        self.services
            .get::<CompactionSettings>(COMPACTION_SERVICE)
            .filter(|settings| self.settings.ptr_eq(&Arc::downgrade(settings)))
            .ok_or_else(stale)
    }
    fn lookup(&self, id: &SessionId) -> Result<Arc<Agent>, String> {
        self.services
            .get::<LiveAgentRegistry>("agents")
            .and_then(|agents| agents.get(id))
            .filter(|agent| !agent.is_disposed())
            .ok_or_else(stale)
    }
    fn validate(&self, agent: &Arc<Agent>, engine: &Weak<NativeCompaction>) -> Result<(), String> {
        if !Arc::ptr_eq(agent, &self.lookup(&agent.id())?)
            || !self
                .settings()?
                .engine_for_live_agent(agent)
                .is_some_and(|live| engine.ptr_eq(&Arc::downgrade(&live)))
        {
            return Err(stale());
        }
        Ok(())
    }
    fn reserve(self: &Arc<Self>, p: &Value) -> Answer {
        let epoch = {
            let pool = self.pool.lock().map_err(|_| stale())?;
            if pool.closed || pool.claims.len() >= MAX_CLAIMS {
                return Err(stale());
            }
            pool.epoch
        };
        let id = SessionId::from(text(p, "agentId")?);
        let scope = text(p, "scopeKey")?;
        let agent = self.lookup(&id)?;
        if agent.scope_key().id().to_string() != scope {
            return Err(stale());
        }
        let engine = self
            .settings()?
            .engine_for_live_agent(&agent)
            .ok_or_else(stale)?;
        let signal = CancellationToken::new();
        let work = reserve_work(&engine, p, signal.clone())?;
        let claim = Claim {
            agent: Arc::downgrade(&agent),
            engine: Arc::downgrade(&engine),
            signal: signal.clone(),
            work: Some(work),
        };
        let reservation = Uuid::new_v4().to_string();
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| stale())?;
        {
            let mut pool = self.pool.lock().map_err(|_| stale())?;
            if pool.closed
                || pool.epoch != epoch
                || pool.claims.len() >= MAX_CLAIMS
                || agent.is_disposed()
                || self.lifetime.is_cancelled()
            {
                return Err(stale());
            }
            pool.claims.insert(reservation.clone(), claim);
        }
        // A lost synchronous reply cannot leave the Agent in maintenance
        // forever. The deadline only covers handoff, never a running summary.
        let weak = Arc::downgrade(self);
        let id = reservation.clone();
        runtime.spawn(async move {
            tokio::select! {
                _ = signal.cancelled()=>return,
                _ = tokio::time::sleep(MAX_HANDOFF)=>{},
            }
            if let Some(owner) = weak.upgrade() {
                owner.release(&id, true);
            }
        });
        Ok(json!({"reservationId":reservation}))
    }
    fn release(&self, id: &str, only_pending: bool) {
        let removed = {
            let mut pool = self.pool.lock().unwrap_or_else(|e| e.into_inner());
            if only_pending && pool.claims.get(id).is_some_and(|c| c.work.is_none()) {
                return;
            }
            pool.claims.remove(id)
        };
        // Dropping an idle claim can wake queued user input. Never hold the
        // registry lock while doing so.
        drop(removed);
    }
    fn disposed(&self, agent: &Arc<Agent>) {
        let ids = self
            .pool
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .claims
            .iter()
            .filter(|(_, c)| c.agent.ptr_eq(&Arc::downgrade(agent)))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in ids {
            self.release(&id, false);
        }
    }
    fn reset(&self, close: bool) {
        let claims = {
            let mut pool = self.pool.lock().unwrap_or_else(|e| e.into_inner());
            pool.closed |= close;
            pool.epoch = pool.epoch.wrapping_add(1);
            std::mem::take(&mut pool.claims)
        };
        drop(claims);
    }
    async fn run(&self, id: &str) -> Answer {
        let (work, signal, agent, engine) = {
            let mut pool = self.pool.lock().map_err(|_| stale())?;
            let claim = pool.claims.get_mut(id).ok_or_else(cancelled)?;
            (
                claim.work.take().ok_or_else(cancelled)?,
                claim.signal.clone(),
                claim.agent.clone(),
                claim.engine.clone(),
            )
        };
        let _guard = Running { owner: self, id };
        let agent = agent.upgrade().ok_or_else(stale)?;
        self.validate(&agent, &engine)?;
        if signal.is_cancelled() {
            return Err(cancelled());
        }
        // Running jobs own their marker pair through settlement even if the
        // transport drops this reply. Running::drop then signals cancellation
        // rather than aborting the underlying region/automatic future.
        let result = tokio::spawn(work)
            .await
            .map_err(|error| error.to_string())?;
        if signal.is_cancelled() {
            return Err(cancelled());
        }
        self.validate(&agent, &engine)?;
        result
    }
}
struct Running<'a> {
    owner: &'a Owner,
    id: &'a str,
}
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.owner.release(self.id, false);
    }
}
struct Handler {
    generation: String,
    owner: Weak<Owner>,
}
impl Handler {
    fn matches(&self, p: &Value) -> bool {
        p["generation"].as_str() == Some(self.generation.as_str())
    }
    fn reset(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.reset(false);
        }
    }
}
#[async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, p: Value) -> Result<Option<Value>, String> {
        if service != "compaction/run" || !self.matches(&p) {
            return Ok(None);
        }
        let owner = self.owner.upgrade().ok_or_else(stale)?;
        owner.run(text(&p, "reservationId")?).await.map(Some)
    }
    fn call_sync(&self, service: &str, p: &Value) -> Option<Answer> {
        let op = service.strip_prefix("compaction/")?;
        if !self.matches(p) {
            return None;
        }
        let owner = self.owner.upgrade();
        Some(match op {
            "current" => Ok(owner
                .filter(|owner| owner.settings().is_ok())
                .map(|owner| owner.marker.0.clone())
                .unwrap_or(Value::Null)),
            "reserve" => owner.ok_or_else(stale).and_then(|owner| owner.reserve(p)),
            "cancel" => text(p, "reservationId").map(|id| {
                if let Some(owner) = owner {
                    owner.release(id, false);
                }
                Value::Null
            }),
            _ => return None,
        })
    }
    fn worker_exited(&self) {
        self.reset();
    }
    fn worker_suspended(&self) {
        self.reset();
    }
    fn idle_pin(&self) -> Option<String> {
        let owner = self.owner.upgrade()?;
        let pool = owner.pool.lock().ok()?;
        (!pool.claims.is_empty()).then(|| "pending compaction".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_session_controller::units::u002::compaction::CompactionHost;
    use dsh_cordis::{Plugin, Runtime};
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_agent_loop::{Failure, ModelAdapter, ModelRoute, PreparedModel};
    use dsh_core_session::units::u023a::LiveSession;

    struct NoModel;
    #[async_trait]
    impl ModelAdapter for NoModel {
        async fn prepare(
            &self,
            _: &ModelRoute,
            _: &dsh_core_agent_loop::Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            panic!("a reservation must never start model work");
        }
    }
    struct Harness;
    #[async_trait]
    impl Plugin for Harness {
        fn name(&self) -> &'static str {
            "test-compaction"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let settings = Arc::new(CompactionSettings::default());
            ctx.provide(COMPACTION_SERVICE, settings.clone())?;
            ctx.provide("test.handler", bind(ctx, &settings)?)?;
            // Test a late-provided registry too.
            ctx.provide("agents", Arc::new(LiveAgentRegistry::default()))?;
            Ok(())
        }
    }
    #[tokio::test]
    async fn exact_agent_claim_survives_neither_disposal_nor_worker_loss() {
        let mut runtime = Runtime::new();
        runtime.mount(&Harness).await.unwrap();
        let handler = runtime.get::<Handler>("test.handler").unwrap();
        let agents = runtime.get::<LiveAgentRegistry>("agents").unwrap();
        let settings = runtime
            .get::<CompactionSettings>(COMPACTION_SERVICE)
            .unwrap();
        let activate = || {
            let session = LiveSession::new(
                SessionHeader::new(SessionId::from("synthetic"), 0),
                Vec::new(),
            )
            .unwrap();
            let agent = agents.activate(session, AgentOptions::default()).unwrap();
            let host = CompactionHost::new(
                agent.clone(),
                Arc::new(NoModel),
                Some(settings.clone()),
                None,
                None,
            );
            host.current().unwrap();
            (agent, host)
        };
        let (agent, _host) = activate();
        let marker = runtime.get::<JsServiceValue>(MARKER).unwrap();
        let mut args = json!({"operation":"compactNow","generation":marker.0["generation"],"agentId":"synthetic","scopeKey":agent.scope_key().id().to_string()});
        let reserve = |input: &Value| handler.call_sync("compaction/reserve", input).unwrap();
        let ticket = |input: &Value| json!({"generation":marker.0["generation"],"reservationId":reserve(input).unwrap()["reservationId"]});
        assert!(
            handler
                .call_sync("compaction/current", &json!({"generation":"wrong"}))
                .is_none()
        );
        assert_eq!(
            handler
                .call_sync("compaction/current", &args)
                .unwrap()
                .unwrap(),
            marker.0
        );
        let first = ticket(&args);
        assert!(agent.begin_maintenance().is_err());
        assert!(handler.idle_pin().is_some());
        // A competing manual call must throw before returning a ticket,
        // not reject a later async run or allocate another idle pin.
        let busy = reserve(&args).unwrap_err();
        assert_eq!(
            serde_json::from_str::<Value>(&busy).unwrap()["code"],
            "busy"
        );
        assert!(agent.begin_maintenance().is_err());
        handler
            .call_sync("compaction/cancel", &first)
            .unwrap()
            .unwrap();
        assert!(handler.call("compaction/run", first).await.is_err());
        assert!(agent.begin_maintenance().is_ok());
        let abandoned = ticket(&args);
        handler.worker_exited();
        assert!(agent.begin_maintenance().is_ok());
        assert!(handler.call("compaction/run", abandoned).await.is_err());
        let old = ticket(&args);
        assert!(agents.dispose_if_same(&agent));
        assert!(handler.idle_pin().is_none());
        let (next, _replacement) = activate();
        assert!(reserve(&args).is_err());
        assert!(handler.call("compaction/run", old).await.is_err());
        args["scopeKey"] = json!(next.scope_key().id().to_string());
        let _unclaimed = ticket(&args);
        assert!(next.begin_maintenance().is_err());
        runtime.shutdown().await;
        assert!(next.begin_maintenance().is_ok());
        assert!(
            handler
                .call_sync("compaction/current", &args)
                .unwrap()
                .unwrap()
                .is_null()
        );
        assert!(reserve(&args).is_err());
        assert!(next.events().is_empty());
    }
}
