//! Native owner for the rc.4 agentLoop worker facade. No startup Agents and
//! no secondary SessionController activation: publish each fresh Agent once.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::super::agent_plane_bridge::agent_facts;
use dsh_api_session_controller::units::u002::presets::{BoundPresetScope, open_preset_scope};
use dsh_cordis::{WeakServices, js_bridge::JsHostServiceHandler};
use dsh_core_agent::{Agent, CancelCause, LiveAgentRegistry, units::u031b::AgentOptions};
use dsh_core_session::{SessionHeader, units::u023a::SessionStore};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::{
    async_trait,
    serde_json::{self, Value, json},
    uuid::Uuid,
};
use dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry;
use dsh_session_session_persistence::SessionPersistenceRuntime;
use tokio::sync::RwLock;

#[derive(serde::Deserialize)]
struct Create {
    id: String,
    cwd: Option<String>,
    /// The complete header of `agents.create`, instead of `id` and `cwd`.
    header: Option<SessionHeader>,
    /// Continue the stored log instead of starting one.
    #[serde(default)]
    stored: bool,
    /// The creator wrote the stored log itself, so the Session is new.
    #[serde(default)]
    new: bool,
    /// The creator sets the agent up next, and then calls `agentLoop/setUp`.
    #[serde(default)]
    setup: bool,
    options: Value,
}

struct Owned {
    agent: Arc<Agent>,
    persistence: Option<Arc<SessionPersistenceRuntime>>,
    /// The creator may mount a preset on the agent at any time.
    _preset: Option<BoundPresetScope>,
}

#[derive(Default)]
struct Ownership {
    generation: u64,
    closed: bool,
    leases: HashMap<String, Owned>,
}

pub struct NativeAgentLoopService {
    services: WeakServices,
    agents: Arc<LiveAgentRegistry>,
    sessions: Arc<SessionStore>,
    budget: u64,
    owners: Mutex<Ownership>,
    // Concurrent creates can proceed. Only factory shutdown waits for them.
    transactions: RwLock<()>,
}

impl NativeAgentLoopService {
    pub(super) fn new(
        services: WeakServices,
        agents: Arc<LiveAgentRegistry>,
        sessions: Arc<SessionStore>,
        budget: u64,
    ) -> Self {
        Self {
            services,
            agents,
            sessions,
            budget,
            owners: Mutex::default(),
            transactions: RwLock::default(),
        }
    }
    pub fn agents(&self) -> &LiveAgentRegistry {
        &self.agents
    }
    pub fn sessions(&self) -> &SessionStore {
        &self.sessions
    }
    pub fn max_parallel_tool_calls(&self) -> u64 {
        self.budget
    }

    async fn create(&self, request: Create) -> Result<Value, String> {
        let _transaction = self.transactions.read().await;
        let generation = {
            let owners = self.owners.lock().unwrap();
            if owners.closed {
                return Err("agent loop is not active".into());
            }
            owners.generation
        };
        if request.id.is_empty() || !request.options.is_object() {
            return Err("invalid agent creation request".into());
        }
        let depth = request
            .options
            .get("subagentDepth")
            .map(|n| {
                n.as_u64()
                    .filter(|n| *n <= dsh_core::ids::MAX_SAFE_INTEGER)
                    .ok_or("invalid subagentDepth")
            })
            .transpose()?;
        let options: AgentOptions =
            serde_json::from_value(request.options).map_err(|e| e.to_string())?;
        options.validate()?;
        let header = request.header.unwrap_or_else(|| {
            let now = dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64;
            let mut header = SessionHeader::new(request.id.into(), now);
            header.cwd = request.cwd;
            header
        });
        let id = header.id.clone();
        if self.agents.get(&id).is_some() {
            return Err(format!("agent already registered: {id}"));
        }
        let persistence = self
            .services
            .get::<SessionPersistenceRuntime>("sessionPersistenceRuntime");
        let session = if let Some(runtime) = &persistence {
            let opened = if request.stored {
                runtime.resume_session(&id).await
            } else {
                runtime.create_session(header).await
            };
            let opened = opened.map_err(|e| e.to_string())?;
            if request.new {
                opened.mark_new_fork();
            }
            opened
        } else {
            self.sessions
                .create(header, Vec::new())
                .map_err(|e| e.to_string())?
        };
        let result = Agent::compose_with_depth(session.clone(), options, depth)
            .map_err(|error| error.to_string())
            .and_then(|agent| {
                let preset = self.follow_preset(&agent)?;
                let registered = if request.setup {
                    self.agents.register_for_setup(agent.clone())
                } else {
                    self.agents.register(agent.clone())
                };
                registered.map_err(|error| error.to_string())?;
                Ok((agent, preset))
            });
        let (agent, preset) = match result {
            Ok(agent) => agent,
            Err(error) => {
                if let Some(runtime) = persistence {
                    let _ = runtime.close_session(&id).await;
                } else {
                    self.sessions.remove_if_same(&session);
                }
                return Err(error);
            }
        };
        let facts = agent_facts(&agent);
        let owned = Owned { agent, persistence, _preset: preset };
        {
            let mut owners = self.owners.lock().unwrap();
            if !owners.closed && generation == owners.generation && !owned.agent.is_disposed() {
                let lease = Uuid::new_v4().to_string();
                owners.leases.insert(lease.clone(), owned);
                return Ok(json!({"lease":lease,"agent":facts}));
            }
        }
        self.release(owned).await;
        Err("agent loop is not active".into())
    }

    fn follow_preset(&self, agent: &Agent) -> Result<Option<BoundPresetScope>, String> {
        let Some(presets) = self.services.get::<AgentPresetRegistry>("agentPresets") else {
            return Ok(None);
        };
        let tools = self.services.get::<ToolRegistry>("tools").map(|tools| tools.scope_graph());
        open_preset_scope(&presets, agent.scope_key(), tools.as_ref()).map(Some)
    }

    fn detach(&self, owned: &Owned) {
        if self.agents.dispose_if_same(&owned.agent) && owned.persistence.is_none() {
            self.sessions.remove_if_same(&owned.agent.session());
        }
    }

    async fn release(&self, owned: Owned) {
        self.detach(&owned);
        // The persistence lifecycle observer owns the close and durable flush.
        if let Some(runtime) = owned.persistence {
            runtime.wait_for_closes(&owned.agent.id()).await;
        }
    }

    fn take_all(&self, closing: bool) -> HashMap<String, Owned> {
        let mut owners = self.owners.lock().unwrap();
        owners.closed |= closing;
        owners.generation += 1;
        std::mem::take(&mut owners.leases)
    }

    pub(super) async fn shutdown(&self) {
        let leases = self.take_all(true);
        let _done = self.transactions.write().await;
        for (_, owned) in leases {
            self.release(owned).await;
        }
    }
}

pub(in crate::units::u093a) struct AgentLoopBridge(pub(in crate::units::u093a) WeakServices);
impl AgentLoopBridge {
    fn active(&self) -> Result<Arc<NativeAgentLoopService>, String> {
        self.0
            .get("agentLoop")
            .ok_or_else(|| "agent loop is not active".into())
    }
}

#[async_trait]
impl JsHostServiceHandler for AgentLoopBridge {
    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "agentLoop/config").then(|| {
            self.active()
                .map(|service| json!(service.max_parallel_tool_calls()))
        })
    }
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "agentLoop/create" => self
                .active()?
                .create(serde_json::from_value(params).map_err(|e| e.to_string())?)
                .await
                .map(Some),
            "agentLoop/setUp" => {
                let lease = params["lease"].as_str().ok_or("missing agent lease")?;
                let service = self.active()?;
                let agent = service.owners.lock().unwrap().leases.get(lease).map(|owned| owned.agent.clone());
                if let Some(agent) = agent {
                    service.agents.set_up(&agent);
                }
                Ok(Some(Value::Null))
            }
            "agentLoop/stop" => {
                let lease = params["lease"].as_str().ok_or("missing agent lease")?;
                if let Ok(service) = self.active() {
                    let agent = service.owners.lock().unwrap().leases.get(lease).map(|owned| owned.agent.clone());
                    if let Some(agent) = agent {
                        // A queue that cannot be written does not keep the turn running.
                        let _ = agent.cancel(CancelCause::Disposed, false);
                    }
                }
                Ok(Some(Value::Null))
            }
            "agentLoop/dispose" => {
                let lease = params["lease"].as_str().ok_or("missing agent lease")?;
                if let Ok(service) = self.active() {
                    let owned = service.owners.lock().unwrap().leases.remove(lease);
                    if let Some(owned) = owned {
                        service.release(owned).await;
                    }
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }
    fn idle_pin(&self) -> Option<String> {
        let active = self.active().ok()?;
        let busy = !active.owners.lock().unwrap().leases.is_empty()
            || active.transactions.try_write().is_err();
        busy.then(|| "agentLoop.create".into())
    }
    fn worker_exited(&self) {
        if let Ok(service) = self.active() {
            for (_, owned) in service.take_all(false) {
                service.detach(&owned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AgentLoopFactory, AgentRegistryPlugin, NativeFactory, SessionStorePlugin};
    use super::*;
    use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin, Runtime};
    use dsh_prelude::anyhow::Result;
    use dsh_core::events::EventEnvelope;
    use dsh_core_agent::AgentLifecycleEdge;
    use dsh_core_session::units::u023a::append_plugin_record;
    use dsh_preset_agent_preset_registry::units::u103b::{Definition, MountedPreset, PresetMounter};
    use dsh_session_session_persistence::SessionAccess;
    use dsh_session_session_persistence_jsonl::{
        JsonlCompression,
        units::u020b::{Config, JsonlSessionPersistence, JsonlSessionPersistencePlugin},
    };

    #[tokio::test]
    async fn native_factory_owns_only_its_exact_worker_generation() {
        let mut runtime = Runtime::new();
        let bridge = AgentLoopBridge(runtime.weak_services());
        assert!(
            bridge
                .call_sync("agentLoop/config", &Value::Null)
                .unwrap()
                .is_err()
        );
        runtime
            .mount(&SessionStorePlugin {
                store: SessionStore::new(),
            })
            .await
            .unwrap();
        runtime
            .mount(&AgentRegistryPlugin {
                registry: LiveAgentRegistry::new(),
            })
            .await
            .unwrap();
        let factory = AgentLoopFactory(Default::default());
        assert!(factory.create(json!({"maxParallelToolCalls":0})).is_err());
        let plugin = factory
            .create(json!({"maxParallelToolCalls":7, "agents":[{"id":"ignored"}, "legacy"]}))
            .unwrap();
        runtime.mount(plugin.as_ref()).await.unwrap();
        let active = bridge.active().unwrap();
        assert!(active.agents().list().is_empty());
        assert_eq!(
            bridge.call_sync("agentLoop/config", &Value::Null).unwrap(),
            Ok(json!(7))
        );
        for invalid in [
            json!({"maxTokens":0}),
            json!({"subagentDepth":-1}),
            json!({"subagentDepth":9007199254740992u64}),
        ] {
            assert!(
                bridge
                    .call("agentLoop/create", json!({"id":"bad", "options":invalid}))
                    .await
                    .is_err()
            );
            assert!(active.sessions().get(&"bad".into()).is_none());
        }
        let set_up = Arc::new(Mutex::new(0));
        let count = set_up.clone();
        active.agents().observe_setup(move |_| *count.lock().unwrap() += 1);
        let request = json!({"id":"own", "options":{}, "setup":true});
        let own = bridge.call("agentLoop/create", request).await.unwrap().unwrap();
        assert_eq!(*set_up.lock().unwrap(), 0, "its creator is not done");
        bridge.call("agentLoop/setUp", json!({"lease":own["lease"]})).await.unwrap();
        assert_eq!(*set_up.lock().unwrap(), 1);
        bridge.call("agentLoop/dispose", json!({"lease":own["lease"]})).await.unwrap();
        let options = json!({"provider":"offline","model":"fixture","reasoningEffort":"high","maxTokens":123,"subagentDepth":2});
        let request = json!({"id":"loop-test", "options":options,"cwd":"/fixture"});
        let created = bridge
            .call("agentLoop/create", request.clone())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created["agent"]["options"], options);
        assert_eq!(created["agent"]["cwd"], "/fixture");
        let id = "loop-test".into();
        let original = active.agents().get(&id).unwrap();
        assert_eq!(original.delegation_depth(), 2);
        assert_eq!(original.header().delegation_depth, None);
        assert!(bridge.idle_pin().is_some());
        // Stopping ends its turn, not the agent.
        let turn = original.begin_driver_turn(1).unwrap();
        bridge.call("agentLoop/stop", json!({"lease":created["lease"]})).await.unwrap();
        assert_eq!(turn.cancelled().await, CancelCause::Disposed);
        original.end_driver_turn(1);
        assert!(!original.is_disposed());
        assert!(
            bridge
                .call("agentLoop/create", request.clone())
                .await
                .is_err()
        );
        assert!(active.agents().dispose_if_same(&original));
        assert!(active.sessions().remove_if_same(&original.session()));
        let mut header = SessionHeader::new(id.clone(), 1);
        header.delegation_depth = Some(5);
        let next = active.sessions().create(header, vec![]).unwrap();
        let other = Agent::compose_with_depth(next, AgentOptions::default(), Some(1)).unwrap();
        active.agents().register(other.clone()).unwrap();
        assert_eq!(other.delegation_depth(), 5);
        assert!(!active.sessions().remove_if_same(&original.session()));
        bridge
            .call("agentLoop/dispose", json!({"lease":created["lease"]}))
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&active.agents().get(&id).unwrap(), &other));
        assert!(bridge.idle_pin().is_none());
        active.agents().dispose_if_same(&other);
        active.sessions().remove_if_same(&other.session());
        bridge
            .call("agentLoop/create", request.clone())
            .await
            .unwrap();
        bridge.worker_exited();
        assert!(active.agents().get(&id).is_none());
        assert!(active.sessions().get(&id).is_none());
        bridge.call("agentLoop/create", request).await.unwrap();
        runtime.shutdown().await;
        assert!(active.agents().get(&id).is_none());
        assert!(active.sessions().get(&id).is_none());
        assert!(bridge.active().is_err());
    }

    struct Storage(SessionPersistenceRuntime);

    #[async_trait]
    impl Plugin for Storage {
        fn name(&self) -> &'static str {
            "storage"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(SessionPersistenceRuntime::SERVICE_KEY, Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    /// A plugin stores the copy of a Session before the agent opens it.
    #[tokio::test]
    async fn a_copy_that_a_plugin_stored_is_a_new_session() {
        let root = tempfile::tempdir().unwrap();
        let backend = JsonlSessionPersistence::open_root(root.path(), JsonlCompression::None).unwrap();
        let (store, registry) = (SessionStore::new(), LiveAgentRegistry::new());
        let storage = SessionPersistenceRuntime::with_stores(Arc::new(backend), store.clone(), registry.clone());
        let mut runtime = Runtime::new();
        let bridge = AgentLoopBridge(runtime.weak_services());
        runtime.mount(&SessionStorePlugin { store }).await.unwrap();
        runtime.mount(&AgentRegistryPlugin { registry }).await.unwrap();
        runtime.mount(&Storage(storage.clone())).await.unwrap();
        let plugin = AgentLoopFactory(Default::default()).create(json!({})).unwrap();
        runtime.mount(plugin.as_ref()).await.unwrap();

        for (id, new, source) in [("copy", true, "startup"), ("reopened", false, "resume")] {
            let mut header = SessionHeader::new(id.into(), 1);
            header.is_seeded = true;
            let seed: Vec<EventEnvelope> = serde_json::from_value(json!([
                { "type": "turn/start", "seq": 0, "time": 1, "data": { "turn": 1 } },
                { "type": "session/end-seed", "seq": 1, "time": 1, "data": { "inherited": true } },
            ])).unwrap();
            storage.create_session_with_seed(header.clone(), seed, Some(serde_json::from_value(json!(1)).unwrap()), None).await.unwrap();
            storage.close_session(&id.into()).await.unwrap();
            let request = json!({ "id": id, "header": header, "stored": true, "new": new, "options": {} });
            let created = bridge.call("agentLoop/create", request).await.unwrap().unwrap();
            assert_eq!(created["agent"]["source"], source, "{id}");
        }
    }

    struct Events(Arc<EventPlane>);

    #[async_trait]
    impl Plugin for Events {
        fn name(&self) -> &'static str {
            "events"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(EVENT_PLANE_SERVICE_KEY, self.0.clone())?;
            Ok(())
        }
    }

    /// The session controller also removes the Session of a disposed agent.
    /// Once `dispose` answers, the plugin can open the stored log at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_can_reopen_a_chat_as_soon_as_it_is_disposed() {
        let root = tempfile::tempdir().unwrap();
        let (store, registry) = (SessionStore::new(), LiveAgentRegistry::new());
        let mut runtime = Runtime::new();
        let bridge = AgentLoopBridge(runtime.weak_services());
        runtime.mount(&Events(Arc::new(EventPlane::new()))).await.unwrap();
        runtime.mount(&SessionStorePlugin { store: store.clone() }).await.unwrap();
        runtime.mount(&AgentRegistryPlugin { registry: registry.clone() }).await.unwrap();
        let config = Config { root: root.path().display().to_string(), compression: None, list_concurrency: None };
        runtime.mount(&JsonlSessionPersistencePlugin::new(config)).await.unwrap();
        let plugin = AgentLoopFactory(Default::default()).create(json!({})).unwrap();
        runtime.mount(plugin.as_ref()).await.unwrap();
        registry.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Disposed {
                store.remove(&agent.id());
            }
        });

        let storage = runtime.get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY).unwrap();
        let id = "again".into();
        for round in 0..20 {
            let request = json!({ "id": "again", "stored": round > 0, "options": {} });
            let created = bridge.call("agentLoop/create", request).await.unwrap().unwrap();
            let session = registry.get(&id).unwrap().session();
            append_plugin_record(&session, "plugin:test", json!({ "text": "x".repeat(200_000) })).unwrap();
            bridge.call("agentLoop/dispose", json!({ "lease": created["lease"] })).await.unwrap();
            let writer = storage.backend().open(&id, SessionAccess::Write).await;
            writer.unwrap_or_else(|error| panic!("round {round}: {error}")).close().await.unwrap();
        }
    }

    struct Presets;
    struct Mounted;

    #[async_trait]
    impl PresetMounter for Mounted {
        async fn mount(&self, _: &Context, _: &Definition) -> Result<Arc<dyn MountedPreset>> {
            Ok(Arc::new(Mounted))
        }
    }

    #[async_trait]
    impl MountedPreset for Mounted {
        async fn diagnostic(&self) -> Option<String> {
            None
        }
        fn bind(&self, _: &Context) -> Result<()> {
            Ok(())
        }
        async fn dispose(&self) {}
        fn service(&self, _: &str) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
            None
        }
    }

    #[async_trait]
    impl Plugin for Presets {
        fn name(&self) -> &'static str {
            "presets"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            let presets = AgentPresetRegistry::new(Arc::new(Mounted), "standard".into(), None);
            let presets = Arc::new(presets);
            let standard = Definition {
                id: "standard".into(),
                name: None,
                description: None,
                order: None,
                plugins: json!([]),
            };
            presets.register(ctx, standard).await?;
            ctx.provide("agentPresets", presets)?;
            ctx.provide("tools", Arc::new(ToolRegistry::new()))?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_preset_mounted_later_supplies_the_agents_tools() {
        let mut runtime = Runtime::new();
        let bridge = AgentLoopBridge(runtime.weak_services());
        let store = SessionStore::new();
        runtime.mount(&SessionStorePlugin { store }).await.unwrap();
        let registry = LiveAgentRegistry::new();
        runtime.mount(&AgentRegistryPlugin { registry }).await.unwrap();
        runtime.mount(&Presets).await.unwrap();
        let plugin = AgentLoopFactory(Default::default()).create(json!({})).unwrap();
        runtime.mount(plugin.as_ref()).await.unwrap();

        let request = json!({"id":"bare", "options":{}});
        let created = bridge.call("agentLoop/create", request).await.unwrap().unwrap();
        let agent = bridge.active().unwrap().agents().get(&"bare".into()).unwrap();
        let scope = agent.scope_key();
        let presets = runtime.get::<AgentPresetRegistry>("agentPresets").unwrap();
        let graph = runtime.get::<ToolRegistry>("tools").unwrap().scope_graph();
        assert_eq!(graph.scope_chain_of(Some(scope)), [scope]);

        presets.recompose_external(scope.id(), "standard").await.unwrap();
        let layer = presets.generation_key_for_scope(scope.id()).unwrap();
        let chain: Vec<_> = graph.scope_chain_of(Some(scope)).iter().map(|key| key.id()).collect();
        assert_eq!(chain, [scope.id(), layer]);

        let lease = json!({"lease":created["lease"]});
        bridge.call("agentLoop/dispose", lease).await.unwrap();
        // The preset's lease closes on a task of its own.
        for _ in 0..100 {
            if presets.generation_key_for_scope(scope.id()).is_none() {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(presets.generation_key_for_scope(scope.id()).is_none());
        assert_eq!(graph.scope_chain_of(Some(scope)), [scope]);
    }
}
