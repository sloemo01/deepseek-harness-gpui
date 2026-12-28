//! Events of the Host's own services, for the plugins that listen to them.
//!
//! The worker reports the names its plugins listen to; nothing else crosses.
//! One queue keeps the events in the order their services raised them, and a
//! listened event starts a worker that had stopped while idle.
use std::sync::{Arc, Mutex};

use super::subagent_service::NativeSubagentService;

use dsh_api_gateway::TypertGateway;
use dsh_api_gateway::units::u001::host_events::TypertRemoteEventFrame;
use dsh_api_remotes::units::u010b::{API_REMOTE_FORWARDED_EVENTS, resource_readers};
use dsh_core_system_prompt::units::u042a::SystemPrompt;
use dsh_cordis::js_bridge::{JsBridge, JsBridgeError, NodeJsBridge, is_worker_change, repeat_worker_change};
use dsh_cordis::{EVENT_PLANE_SERVICE_KEY, EventError, EventPlane, Runtime};
use dsh_credentials_authorization::units::u005b::AuthorizationService;
use dsh_credentials_credentials_local::units::u005b::{
    CredentialStoreEvent, LocalCredentialProvider,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_goal_goal::units::u039b::runtime::{GoalRuntime, SERVICE as GOALS};
use dsh_interaction_commands::units::u007c::CommandRuntime;
use dsh_mcp_mcp_manager::plugin::MCP_MANAGER_SERVICE_NAME;
use dsh_mcp_mcp_manager::units::u109b::McpServerManager;
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio::{self, sync::broadcast::{Receiver, error::RecvError}, sync::mpsc};
use dsh_preset_agent_preset_registry::units::u103b::ToolsChangeNotice;
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_skill_skill::plugin::SKILLS_CHANGE_EVENT;
use dsh_storage_storage_domain::units::u032c::{DOMAIN_CHANGED_EVENT, DomainChanged};

/// Client notifications a plugin may listen to as well. Missing from the
/// Client's list: what the worker raises itself, and the credential events,
/// which come from the store.
const NOTIFICATIONS: [&str; 19] = [
    "agent-preset/selected",
    "api-session/activity",
    "api-session/added",
    "api-session/error",
    "api-session/removed",
    "api-session/status",
    "deepseek-account/model-sign-in-required",
    "deepseek-account/session-expired",
    "goal/activation-changed",
    "llm/models-updated",
    "permission-presets/catalog-changed",
    "plugin-manager/changed",
    "plugin-manager/install-log",
    "plugin-manager/install-state",
    "plugin-manager/update-state",
    "plugin-market/changed",
    "prompt-suggestion/ready",
    "settings/document-updated",
    "web/providers-changed",
];

/// What a plugin may announce to the app's windows itself with `ctx.emit`.
/// Requests and the events of settings and credentials stay the Host's.
const ANNOUNCEMENTS: [&str; 10] = [
    "agent-preset/selected",
    "api-session/activity",
    "api-session/added",
    "api-session/error",
    "api-session/removed",
    "api-session/status",
    "commands/change",
    "llm/adapters-updated",
    "llm/models-updated",
    "plugin-manager/changed",
];

pub(crate) const EARLY_CREDENTIAL_CHANGES: &str = "credentials.changes";

/// What the credential store has announced since it opened. Plugins start, and
/// may store a key, before [`install_host_events`] runs.
pub(crate) struct EarlyCredentialChanges(Mutex<Option<Receiver<CredentialStoreEvent>>>);

impl EarlyCredentialChanges {
    pub(crate) fn of(store: &LocalCredentialProvider) -> Self {
        Self(Mutex::new(Some(store.subscribe())))
    }
}

/// Sends events to the worker, in order.
#[derive(Clone)]
pub struct HostEvents {
    bridge: Arc<NodeJsBridge>,
    queue: mpsc::UnboundedSender<Value>,
}

impl HostEvents {
    fn start(bridge: Arc<NodeJsBridge>) -> Self {
        let (queue, mut events) = mpsc::unbounded_channel::<Value>();
        let worker = bridge.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                worker.push_event("host/event", event).await;
            }
        });
        Self { bridge, queue }
    }

    /// Queue one event if a plugin listens to it. Never waits, so a service may
    /// call this while it holds its own lock.
    pub fn send(&self, name: &str, args: impl FnOnce() -> Vec<Value>) {
        if self.bridge.listens_to(name) {
            let _ = self.queue.send(json!({ "name": name, "args": args() }));
        }
    }

    /// As [`Self::send`], for an event whose listeners receive the live agent.
    fn send_for(&self, agent: &str, name: &str, args: impl FnOnce() -> Vec<Value>) {
        if self.bridge.listens_to(name) {
            let _ = self
                .queue
                .send(json!({ "name": name, "agentId": agent, "args": args() }));
        }
    }
}

/// Connect the mounted services' events to the worker's plugins.
pub fn install_host_events(bridge: &Arc<NodeJsBridge>, runtime: &Runtime) -> HostEvents {
    let events = HostEvents::start(bridge.clone());
    if let Some(store) = runtime.get::<LocalCredentialProvider>("credentials.local") {
        // The store's own feed: a plugin's sign-in commits without passing the
        // settings page's writer.
        let early = runtime
            .get::<EarlyCredentialChanges>(EARLY_CREDENTIAL_CHANGES)
            .and_then(|early| early.0.lock().expect("early credential changes poisoned").take());
        let (events, mut changes) = (events.clone(), early.unwrap_or_else(|| store.subscribe()));
        tokio::spawn(async move {
            loop {
                match changes.recv().await {
                    Ok(CredentialStoreEvent::RecordUpdated(key)) => {
                        events.send("credentials/record-updated", || {
                            vec![json!(key.to_string())]
                        });
                    }
                    Ok(CredentialStoreEvent::ReferenceUpdated(reference)) => {
                        events.send("credentials/reference-updated", || {
                            vec![json!(reference.to_string())]
                        });
                    }
                    Err(RecvError::Lagged(missed)) => {
                        dsh_prelude::tracing::warn!(
                            missed,
                            "credential changes were not told to plugins"
                        );
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
    }
    let broker = runtime
        .get::<TypertGateway>("typertGateway")
        .map(|gateway| gateway.remote_event_broker());
    if let Some(broker) = &broker {
        let events = events.clone();
        broker.observe_notifications(move |name, args| {
            if NOTIFICATIONS.contains(&name) && !is_worker_change() {
                events.send(name, || args.to_vec());
            }
        });
        let windows = broker.clone();
        bridge.add_notify_listener(Arc::new(move |notify| {
            let announced = ANNOUNCEMENTS.into_iter().find(|name| notify["event"] == *name);
            let entry = API_REMOTE_FORWARDED_EVENTS.iter().find(|entry| Some(entry.event) == announced);
            if let (Some(entry), Some(args)) = (entry, notify["args"].as_array()) {
                let frame = TypertRemoteEventFrame {
                    event: entry.event.to_owned(),
                    args: args.clone(),
                    resources: resource_readers(entry),
                };
                // The plugins heard it inside `ctx.emit`.
                repeat_worker_change(|| windows.publish(frame));
            }
        }));
    }
    if let Some(goals) = runtime.get::<GoalRuntime>(GOALS) {
        let changed = events.clone();
        goals.on_changed(move |agent, change| {
            changed.send_for(agent, "goal/changed", || {
                let mut payload =
                    json!({ "operation": change.operation.as_str(), "ref": change.r#ref });
                if let Some(goal) = &change.goal {
                    payload["goal"] = json!(goal);
                }
                vec![payload]
            });
        });
        if let Some(broker) = broker.clone() {
            goals.on_activation_changed(move |session, goal| {
                let mut payload = json!({ "sessionId": session });
                if let Some((id, revision, activation)) = goal {
                    payload["goal"] =
                        json!({ "id": id, "revision": revision, "activation": activation });
                }
                broker.publish_notification("goal/activation-changed", vec![payload]);
            });
        }
    }
    if let Some(subagents) = runtime.get::<NativeSubagentService>("subagents.runtime") {
        let events = events.clone();
        subagents.observe_runs(move |root, name, info| events.send_for(root, name, || vec![info]));
    }
    if let Some(plane) = runtime.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
        let events = events.clone();
        plane.event::<String>("timeline/priority").observe(
            move |session: &String| -> Result<(), EventError> {
                events.send_for(session, "timeline/priority", Vec::new);
                Ok(())
            },
        );
    }
    if let Some(plane) = runtime.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
        // Events of the services the app's windows are not told about.
        for name in ["deepseek-account/signed-out", "plugin-manager/operation"] {
            let events = events.clone();
            plane.event::<Vec<Value>>(name).observe(move |args: &Vec<Value>| -> Result<(), EventError> {
                events.send(name, || args.clone());
                Ok(())
            });
        }
    }
    if let Some(plane) = runtime.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
        let events = events.clone();
        plane.event::<DomainChanged>(DOMAIN_CHANGED_EVENT).observe(
            move |change: &DomainChanged| -> Result<(), EventError> {
                events.send(DOMAIN_CHANGED_EVENT, || vec![json!(change)]);
                Ok(())
            },
        );
    }
    if let Some(plane) = runtime.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
        let events = events.clone();
        plane.event::<()>(SKILLS_CHANGE_EVENT).observe(move |_: &()| -> Result<(), EventError> {
            events.send(SKILLS_CHANGE_EVENT, Vec::new);
            Ok(())
        });
    }
    if let Some(mcp) = runtime.get::<McpServerManager>(MCP_MANAGER_SERVICE_NAME) {
        let (events, mut changes) = (events.clone(), mcp.subscribe_status());
        tokio::spawn(async move {
            loop {
                match changes.recv().await {
                    Ok((server, status)) => events.send("mcp-manager/status", || vec![json!(server), json!(status)]),
                    Err(RecvError::Lagged(missed)) => {
                        dsh_prelude::tracing::warn!(missed, "server status changes were not told to plugins");
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
    }
    if let Some(authorization) = runtime.get::<AuthorizationService>("authorization") {
        let events = events.clone();
        authorization.on_settled(Arc::new(move |key, settlement| {
            events.send("authorization/settled", || vec![json!(key.to_string()), json!(settlement)]);
        }));
    }
    if let Some(tools) = runtime.get::<ToolRegistry>("tools") {
        let events = events.clone();
        tools.on_change(Arc::new(move || {
            if !is_worker_change() {
                events.send("tools/change", Vec::new);
            }
        }));
    }
    if let Some(plane) = runtime.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
        // A preset changed which tools its agents have.
        let events = events.clone();
        plane.event::<ToolsChangeNotice>("tools/change").observe(move |_: &ToolsChangeNotice| -> Result<(), EventError> {
            events.send("tools/change", Vec::new);
            Ok(())
        });
    }
    if let Some(commands) = runtime.get::<CommandRuntime>("commands") {
        // The app's windows hear of every change; the plugins know their own.
        let (events, broker) = (events.clone(), broker);
        let listener = commands.on_change(Arc::new(move || {
            if let Some(broker) = &broker {
                broker.publish_notification("commands/change", Vec::new());
            }
            if !is_worker_change() {
                events.send("commands/change", Vec::new);
            }
        }));
        // For as long as the commands themselves live.
        std::mem::forget(listener);
    }
    if let Some(prompt) = runtime.get::<SystemPrompt>("systemPrompt") {
        let events = events.clone();
        prompt.on_change(Arc::new(move || events.send("system-prompt/change", Vec::new)));
    }
    if let Some(persistence) = runtime.get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY) {
        let bridge = Arc::downgrade(bridge);
        persistence.on_flush(Arc::new(move |session| {
            let bridge = bridge.upgrade();
            Box::pin(async move {
                match bridge {
                    Some(bridge) => join_flush(&bridge, &session.to_string()).await,
                    None => Ok(false),
                }
            })
        }));
    }
    events
}

/// How long a save waits for the plugins that take part in it. The original
/// waits without end. The chat itself is written meanwhile, by the Host, so
/// giving up costs no part of it.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// Run the plugins' `session/flush` listeners and wait for them. One that
/// fails, fails the flush; one that takes too long or a worker that went away
/// does not. A late listener keeps running.
async fn join_flush(bridge: &NodeJsBridge, session: &str) -> Result<bool, String> {
    const FLUSH: &str = "session/flush";
    if !bridge.listens_to(FLUSH) {
        return Ok(false);
    }
    let call = format!("{FLUSH}:{session}:{}", dsh_prelude::uuid::Uuid::new_v4());
    let listeners = bridge.invoke_waterfall(&call, FLUSH, json!({ "sessionId": session }), json!(0), None);
    let Ok(answer) = tokio::time::timeout(PATIENCE, listeners).await else {
        dsh_prelude::tracing::warn!("plugins did not finish their part of saving a chat within {PATIENCE:?}");
        return Ok(false);
    };
    match answer {
        Ok(listeners) => Ok(listeners.as_u64().unwrap_or(0) > 0),
        Err(JsBridgeError::CallbackFailed { message, .. }) => Err(message),
        Err(error) => {
            dsh_prelude::tracing::warn!("plugins did not take part in saving a chat: {error}");
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::session_header::SessionHeader;
    use super::super::factories::CredentialsLocalFactory;
    use dsh_core_agent::LiveAgentRegistry;
    use dsh_core_session::units::u023a::SessionStore;
    use dsh_core_system_prompt::units::u042a::PromptSection;
    use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec};
    use dsh_cordis::{Context, Plugin};
    use dsh_core_tools::units::u022b::{DefineToolOptions, define_tool};
    use dsh_credentials_credentials::units::u007a::{CredentialProvider, CredentialRef};
    use dsh_interaction_commands::units::u007c::{CommandDefinition, CommandHandler, CommandInvocation, CommandResult};
    use dsh_mcp_mcp_manager::units::u109b::{
        CancellationToken, ManagedServerEntries, McpClientHost, McpManagedServerEntry, McpProbeResult, McpServerInstance,
    };
    use dsh_prelude::serde_json;
    use dsh_session_session_persistence_jsonl::codec::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::{Config, JsonlSessionPersistencePlugin};
    use dsh_vendor_loader::units::u101b::NativeFactory;

    struct Services(Arc<EventPlane>, SystemPrompt, SessionStore, LiveAgentRegistry);

    #[dsh_prelude::async_trait]
    impl Plugin for Services {
        fn name(&self) -> &'static str {
            "services"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide(EVENT_PLANE_SERVICE_KEY, self.0.clone())?;
            ctx.provide("systemPrompt", Arc::new(self.1.clone()))?;
            ctx.provide("sessions", Arc::new(self.2.clone()))?;
            ctx.provide("agents", Arc::new(self.3.clone()))?;
            Ok(())
        }
    }

    const PLUGIN: &str = r#"
export function apply(ctx) {
  const seen = globalThis.__seen = [];
  ctx.on('domain/changed', (change) => { seen.push(['domain', change]); });
  ctx.on('system-prompt/change', () => { seen.push(['prompt']); });
  ctx.on('session/flush', async (session) => {
    await new Promise((resolve) => setTimeout(resolve, 40));
    seen.push(['flush', session.id]);
    if (globalThis.__stuck) await new Promise(() => {});
    if (globalThis.__full) throw new Error('disk is full');
  });
}
"#;

    /// All that is on disk below `directory`.
    fn stored(directory: &std::path::Path) -> String {
        std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| if path.is_dir() { stored(&path) } else { std::fs::read_to_string(&path).unwrap_or_default() })
            .collect()
    }

    /// The storage, prompt and saving events of native services reach a real
    /// worker, and saving a chat waits for the plugins, also in a Host that
    /// is bound later.
    #[test]
    fn the_worker_passes_on_what_plugins_may_announce() {
        for name in ANNOUNCEMENTS {
            assert!(dsh_cordis::js_bridge::host_hears(name), "{name}");
        }
    }

    #[tokio::test]
    async fn native_changes_reach_plugins_and_saving_waits_for_them() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("probe.mjs"), PLUGIN).unwrap();
        let (plane, prompt) = (Arc::new(EventPlane::new()), SystemPrompt::new());
        let (sessions, agents) = (SessionStore::new(), LiveAgentRegistry::new());
        let mut runtime = Runtime::new();
        runtime
            .mount(&Services(plane.clone(), prompt.clone(), sessions.clone(), agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: directory.path().join("chats").display().to_string(),
                compression: Some(JsonlCompression::None),
                list_concurrency: None,
            }))
            .await
            .unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        install_host_events(&bridge, &runtime);
        let profile = runtime.get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY).unwrap();
        let host = SessionPersistenceRuntime::with_stores(profile.backend(), sessions, agents);
        profile.bind_host(&host);
        let chat = host
            .create_session(SessionHeader {
                version: SESSION_FORMAT_VERSION,
                id: "chat".into(),
                created_at: 1_700_000_000_000,
                is_seeded: false,
                cwd: Some("/tmp".into()),
                parent_session: None,
                origin: None,
                delegation_depth: Some(0),
                agent_preset: None,
            })
            .await
            .unwrap();
        assert!(host.flush_session(&chat).await.unwrap(), "saved without a listener");

        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("probe", "./probe.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        bridge.push_event("agents/snapshot", json!([{ "id": "chat" }])).await;
        for _ in 0..100 {
            if bridge.listens_to("session/flush") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        prompt.section_until_disposed(None, PromptSection::static_text("a", 1, "a")).unwrap();
        for change in [
            DomainChanged::Put { domain: "workspace".into(), table: String::new(), key: String::new(), value: json!({ "initialized": true }) },
            DomainChanged::Deleted { domain: "schedule".into(), table: "tasks".into(), key: "t1".into() },
        ] {
            plane.event::<DomainChanged>(DOMAIN_CHANGED_EVENT).emit(&change).unwrap();
        }
        assert!(host.flush_session(&chat).await.unwrap());
        assert!(profile.flush_session(&chat).await.unwrap());
        let expected = json!([
            ["prompt"],
            ["domain", { "operation": "put", "domain": "workspace", "table": "", "key": "", "value": { "initialized": true } }],
            ["domain", { "operation": "deleted", "domain": "schedule", "table": "tasks", "key": "t1" }],
            ["flush", "chat"],
            ["flush", "chat"],
        ]);
        assert_eq!(bridge.eval_expression("globalThis.__seen", &scope).await.unwrap().into_json(), expected);

        // A listener that never answers does not hold the save, which is
        // complete, and it takes part again once it answers.
        bridge.eval_expression("globalThis.__stuck = true", &scope).await.unwrap();
        let record = json!({ "text": "said while a plugin hangs" });
        dsh_core_session::units::u023a::append_plugin_record(&chat, "plugin:probe/said", record).unwrap();
        let started = std::time::Instant::now();
        assert!(host.flush_session(&chat).await.unwrap());
        assert!(started.elapsed() < PATIENCE * 3, "{:?}", started.elapsed());
        let saved = stored(&directory.path().join("chats"));
        assert!(saved.contains("said while a plugin hangs"), "{saved}");
        bridge.eval_expression("globalThis.__stuck = false", &scope).await.unwrap();

        bridge.eval_expression("globalThis.__full = true", &scope).await.unwrap();
        let refused = host.flush_session(&chat).await.unwrap_err();
        assert!(refused.to_string().contains("disk is full"), "{refused}");
        bridge.shutdown().await.unwrap();
        assert!(host.flush_session(&chat).await.unwrap(), "a worker that is gone does not stop a chat from being saved");
        host.close_all().await.unwrap();
        runtime.shutdown().await;
    }

    /// Connects no server.
    struct NoServers;

    #[dsh_prelude::async_trait]
    impl McpClientHost for NoServers {
        fn validate(&self, _: &str, _: &McpManagedServerEntry) -> Result<(), String> {
            Ok(())
        }
        async fn mount(&self, _: &str, _: &McpManagedServerEntry) -> Result<Arc<dyn McpServerInstance>, String> {
            Err("not connected".into())
        }
        async fn probe(&self, _: &str, _: &McpManagedServerEntry, _: CancellationToken) -> Result<McpProbeResult, String> {
            Err("not connected".into())
        }
    }

    struct Announcers(Arc<EventPlane>, Arc<McpServerManager>, Arc<TypertGateway>);

    #[dsh_prelude::async_trait]
    impl Plugin for Announcers {
        fn name(&self) -> &'static str {
            "announcers"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide(EVENT_PLANE_SERVICE_KEY, self.0.clone())?;
            ctx.provide(MCP_MANAGER_SERVICE_NAME, self.1.clone())?;
            ctx.provide("typertGateway", self.2.clone())?;
            Ok(())
        }
    }

    /// Native tools and slash commands that come and go are told to plugins.
    #[tokio::test]
    async fn tool_and_command_changes_reach_plugins() {
        struct Catalogs(Arc<ToolRegistry>, Arc<CommandRuntime>);
        #[dsh_prelude::async_trait]
        impl Plugin for Catalogs {
            fn name(&self) -> &'static str {
                "catalogs"
            }
            async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
                ctx.provide("tools", self.0.clone())?;
                ctx.provide("commands", self.1.clone())?;
                Ok(())
            }
        }
        struct Silent;
        #[dsh_prelude::async_trait]
        impl CommandHandler for Silent {
            async fn invoke(&self, _: CommandInvocation) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
                Ok(CommandResult::Success { text: None, source_event_seq: None })
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let listen = r#"
export function apply(ctx) {
  const seen = globalThis.__catalogs = [];
  for (const name of ['tools/change', 'commands/change']) ctx.on(name, (...args) => { seen.push([name, ...args]); });
}
"#;
        std::fs::write(directory.path().join("listen.mjs"), listen).unwrap();
        let (tools, commands) = (Arc::new(ToolRegistry::new()), Arc::new(CommandRuntime::new()));
        let mut runtime = Runtime::new();
        runtime.mount(&Catalogs(tools.clone(), commands.clone())).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        install_host_events(&bridge, &runtime);
        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("listen", "./listen.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let seen = async |count: usize| {
            let mut seen = Value::Null;
            for _ in 0..100 {
                seen = bridge.eval_expression("globalThis.__catalogs", &scope).await.unwrap().into_json();
                if seen.as_array().is_some_and(|seen| seen.len() >= count) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            seen
        };
        for _ in 0..100 {
            if bridge.listens_to("tools/change") && bridge.listens_to("commands/change") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let tool = define_tool(DefineToolOptions {
            name: "echo".into(),
            description: "Echo".into(),
            parameters: json!({}),
            output_schema: json!({ "type": "string" }),
            render: Arc::new(|_, _| Ok(Vec::new())),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(|_, _| Box::pin(async { Ok(Value::Null) })),
            project_content: None,
            finalize_content: None,
            present_call: None,
            present_result: None,
        });
        let tool = tools.register(Arc::new(tool.unwrap())).unwrap();
        assert_eq!(seen(1).await, json!([["tools/change"]]));
        drop(tool);
        assert_eq!(seen(2).await, json!([["tools/change"], ["tools/change"]]));
        let command = CommandDefinition {
            definition_id: None,
            name: "say".into(),
            description: "Say".into(),
            input: None,
            record_input: None,
            handler: Arc::new(Silent),
        };
        drop(commands.register(command, None).unwrap());
        let all = json!([["tools/change"], ["tools/change"], ["commands/change"], ["commands/change"]]);
        assert_eq!(seen(4).await, all);
        bridge.shutdown().await.unwrap();
    }

    /// A changed skill, an MCP server's new status, a plugin change and an
    /// account that signed out or expired reach a plugin that listens.
    #[tokio::test]
    async fn skill_server_and_account_changes_reach_plugins() {
        let directory = tempfile::tempdir().unwrap();
        let listen = r#"
export function apply(ctx) {
  const seen = globalThis.__heard = [];
  for (const name of ['skills/change', 'mcp-manager/status', 'deepseek-account/session-expired', 'deepseek-account/signed-out', 'plugin-manager/operation']) {
    ctx.on(name, (...args) => { seen.push([name, ...args]); });
  }
}
"#;
        std::fs::write(directory.path().join("listen.mjs"), listen).unwrap();
        let entry = serde_json::from_value(json!({ "transport": "stdio", "command": "server", "enabled": false })).unwrap();
        let servers = McpServerManager::new(Arc::new(NoServers), ManagedServerEntries::from(vec![("files".to_owned(), entry)]));
        let servers = Arc::new(servers.unwrap());
        let gateway = Arc::new(TypertGateway::new(
            dsh_api_gateway::GatewayConfig::resolve(None).unwrap(),
            Arc::new(dsh_api_gateway::admission::OwnerOnlyAccess),
        ));
        let plane = Arc::new(EventPlane::new());
        let mut runtime = Runtime::new();
        runtime.mount(&Announcers(plane.clone(), servers.clone(), gateway.clone())).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        install_host_events(&bridge, &runtime);
        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("listen", "./listen.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        for _ in 0..100 {
            if bridge.listens_to("skills/change") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        plane.event::<()>(SKILLS_CHANGE_EVENT).emit(&()).unwrap();
        gateway.remote_event_broker().publish_notification("deepseek-account/session-expired", Vec::new());
        plane.event::<Vec<Value>>("deepseek-account/signed-out").emit(&Vec::new()).unwrap();
        plane.event::<Vec<Value>>("plugin-manager/operation").emit(&vec![json!({ "phase": "started" })]).unwrap();
        servers.start().await.unwrap();
        let mut heard = Value::Null;
        for _ in 0..100 {
            heard = bridge.eval_expression("globalThis.__heard", &scope).await.unwrap().into_json();
            if heard.as_array().is_some_and(|heard| heard.len() >= 5) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(
            heard,
            json!([
                ["skills/change"],
                ["deepseek-account/session-expired"],
                ["deepseek-account/signed-out"],
                ["plugin-manager/operation", { "phase": "started" }],
                ["mcp-manager/status", "files", { "state": "disabled" }],
            ])
        );
        bridge.shutdown().await.unwrap();
        runtime.shutdown().await;
    }

    /// A key a plugin stored while the application was still starting is told
    /// to the plugins that listen, once.
    #[tokio::test]
    async fn a_key_stored_during_the_start_reaches_plugins() {
        let directory = tempfile::tempdir().unwrap();
        let listen = r#"
export function apply(ctx) {
  const seen = globalThis.__keys = [];
  ctx.on('credentials/reference-updated', (key) => { seen.push(key); });
}
"#;
        std::fs::write(directory.path().join("listen.mjs"), listen).unwrap();
        let store = CredentialsLocalFactory
            .create(json!({
                "path": directory.path().join("credentials.yaml").display().to_string(),
                "dshHome": directory.path().display().to_string(),
                "watch": false,
            }))
            .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(store.as_ref()).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("listen", "./listen.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        for _ in 0..100 {
            if bridge.listens_to("credentials/reference-updated") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let keys = runtime.get::<LocalCredentialProvider>("credentials.local").unwrap();
        let store_key = async |name: &str| {
            keys.set(&CredentialRef::new(name).unwrap(), "test-value").await.unwrap();
        };

        store_key("DURING_THE_START").await;
        install_host_events(&bridge, &runtime);
        store_key("LATER").await;
        let mut heard = Value::Null;
        for _ in 0..100 {
            heard = bridge.eval_expression("globalThis.__keys", &scope).await.unwrap().into_json();
            if heard.as_array().is_some_and(|heard| heard.len() >= 2) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(heard, json!(["DURING_THE_START", "LATER"]));
        bridge.shutdown().await.unwrap();
        runtime.shutdown().await;
    }

    /// What a plugin announces reaches the windows once and the plugins once.
    #[tokio::test]
    async fn a_plugins_announcement_reaches_the_windows() {
        let directory = tempfile::tempdir().unwrap();
        let announce = r#"
export function apply(ctx) {
  const heard = globalThis.__heard = [];
  for (const name of ['llm/models-updated', 'api-session/removed']) ctx.on(name, (...args) => { heard.push([name, ...args]); });
  globalThis.__announce = () => {
    ctx.emit('settings/document-updated', 'llm');
    ctx.emit('approval/request', {});
    ctx.emit('llm/models-updated');
    ctx.emit('api-session/removed', 'gone');
  };
}
"#;
        std::fs::write(directory.path().join("announce.mjs"), announce).unwrap();
        let servers = Arc::new(McpServerManager::new(Arc::new(NoServers), ManagedServerEntries::from(vec![])).unwrap());
        let gateway = Arc::new(TypertGateway::new(
            dsh_api_gateway::GatewayConfig::resolve(None).unwrap(),
            Arc::new(dsh_api_gateway::admission::OwnerOnlyAccess),
        ));
        let mut runtime = Runtime::new();
        runtime.mount(&Announcers(Arc::new(EventPlane::new()), servers, gateway.clone())).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        install_host_events(&bridge, &runtime);
        let (windows, mut told) = mpsc::unbounded_channel();
        gateway.remote_event_broker().observe_notifications(move |name, args| {
            let _ = windows.send(json!([name, args]));
        });
        let scope = EvalScope::new();
        let spec = JsPluginSpec::new("announce", "./announce.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        for _ in 0..100 {
            if bridge.listens_to("api-session/removed") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        bridge.eval_expression("globalThis.__announce()", &scope).await.unwrap();
        assert_eq!(told.recv().await.unwrap(), json!(["llm/models-updated", []]));
        assert_eq!(told.recv().await.unwrap(), json!(["api-session/removed", ["gone"]]));
        // The Host's own still reaches the plugin, after any echo would have.
        gateway.remote_event_broker().publish_notification("llm/models-updated", vec![json!("host")]);
        let expected = json!([["llm/models-updated"], ["api-session/removed", "gone"], ["llm/models-updated", "host"]]);
        let mut heard = Value::Null;
        for _ in 0..100 {
            heard = bridge.eval_expression("globalThis.__heard", &scope).await.unwrap().into_json();
            if heard.as_array().is_some_and(|heard| heard.len() >= 3) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(heard, expected);
        bridge.shutdown().await.unwrap();
        runtime.shutdown().await;
    }
}
