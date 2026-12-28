//! A plugin that keeps DSH's commands out of its own chats, as ds-bot does.
use super::super::agent_plane_bridge::tests::ONE_WORKER;
use super::super::agent_plane_bridge::{install_agent_plane_bridge, install_agent_tool_bridge};
use super::super::host_events::install_host_events;
use super::*;
use dsh_api_gateway::TypertGateway;
use dsh_cordis::js_bridge::{
    EvalScope, JS_BRIDGE_SERVICE_KEY, JS_COMMAND_MIRROR_SERVICE_KEY, JsBridge, JsBridgePlugin, JsCommandMirrorService,
    JsCompatFacade, JsPluginSpec, NodeJsBridge,
};
use dsh_cordis::{Context, Plugin, Runtime};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror;
use dsh_interaction_commands::units::u007c::js_mirror::CommandRuntimeMirror;
use dsh_interaction_commands::units::u007c::{CommandDefinition, CommandHandler, CommandResult};
use dsh_prelude::tokio;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Services(Arc<CommandRuntime>, Arc<LiveAgentRegistry>, Arc<TypertGateway>, Mutex<Option<Context>>);

#[async_trait]
impl Plugin for Services {
    fn name(&self) -> &'static str {
        "services"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide("commands", self.0.clone())?;
        ctx.provide("agents", self.1.clone())?;
        ctx.provide("typertGateway", self.2.clone())?;
        *self.3.lock().unwrap() = Some(ctx.clone());
        Ok(())
    }
}

struct Runs;

#[async_trait]
impl CommandHandler for Runs {
    async fn invoke(&self, _: CommandInvocation) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        Ok(CommandResult::Success { text: Some("the app ran it".into()), source_event_seq: None })
    }
}

/// Every command of the chat "bot" gets a refusing variant. The plugin repeats
/// that on a change it did not make itself, which it knows by a flag it sets
/// while it registers.
const PLUGIN: &str = r#"
export const name = 'shield';
export const inject = ['agents', 'commands'];
export function apply(ctx) {
  const seen = globalThis.__shield = { registered: 0, others: 0, refused: [] };
  let applying = false, commands, agent, lifts = [];
  const sync = () => {
    applying = true;
    try {
      for (const lift of lifts) lift();
      lifts = [];
      for (const { name, definitionId, input } of commands.list(agent)) {
        try {
          lifts.push(commands.register({
            name, description: 'Not here', ...(definitionId && { definitionId }), ...(input && { input }),
            handler: ({ rawInput }) => ({ kind: 'error', text: `/${name}${rawInput} does not run here.` }),
          }));
          seen.registered += 1;
        } catch (error) { seen.refused.push(error.message); }
      }
    } finally { applying = false; }
  };
  ctx.on('agent/created', (event) => {
    if (event.agent.id !== 'bot') return;
    agent = event.agent;
    agent.ctx.plugin({ apply(child) { commands = child.get('commands'); sync(); } });
  });
  ctx.on('commands/change', () => {
    if (applying || commands === undefined) return;
    seen.others += 1;
    sync();
  });
  // Its own command for every chat, once it is asked to.
  new Promise((resolve) => { globalThis.__add = resolve; }).then(() => {
    const before = seen.others;
    ctx.commands.register({ name: 'own', description: 'For everyone', handler: () => ({ kind: 'success', text: 'the plugin ran it' }) });
    seen.inside = seen.others - before;
  });
}
"#;

fn command(name: &str) -> CommandDefinition {
    CommandDefinition {
        definition_id: None,
        name: name.into(),
        description: format!("Host {name}"),
        input: None,
        record_input: None,
        handler: Arc::new(Runs),
    }
}

async fn until(what: &str, mut reached: impl FnMut() -> bool) {
    for _ in 0..500 {
        if reached() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("not in time: {what}");
}

/// The app's plugin process with its commands and chats, one of them open.
struct Rig {
    bridge: Arc<NodeJsBridge>,
    agents: LiveAgentRegistry,
    commands: Arc<CommandRuntime>,
    runtime: Runtime,
    directory: tempfile::TempDir,
    /// How often the windows heard that the commands changed.
    windows: Arc<AtomicUsize>,
    _registered: Vec<dsh_interaction_commands::units::u007c::CommandRegistration>,
}

impl Rig {
    async fn new(names: &[&str]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let (subagents, agents, _) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let commands = Arc::new(CommandRuntime::new());
        let _registered = names.iter().map(|name| commands.register(command(name), None).unwrap()).collect();
        let gateway = Arc::new(TypertGateway::new(
            dsh_api_gateway::GatewayConfig::resolve(None).unwrap(),
            Arc::new(dsh_api_gateway::admission::OwnerOnlyAccess),
        ));
        let windows = Arc::new(AtomicUsize::new(0));
        let told = windows.clone();
        gateway.remote_event_broker().observe_notifications(move |event, _| {
            if event == "commands/change" {
                told.fetch_add(1, Ordering::SeqCst);
            }
        });

        let services = Services(commands.clone(), Arc::new(agents.clone()), gateway, Mutex::default());
        let mut runtime = Runtime::new();
        runtime.mount(&services).await.unwrap();
        let ctx = services.3.lock().unwrap().clone().unwrap();
        let mirror = Arc::new(JsCommandMirrorService(CommandRuntimeMirror::new(commands.clone())));
        ctx.provide(JS_COMMAND_MIRROR_SERVICE_KEY, mirror.clone()).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
        install_agent_tool_bridge(&bridge, bridge.clone(), ToolRegistryMirror::new(ToolRegistry::new()), Some(mirror), agents.clone());
        bridge.add_host_service_handler(Arc::new(CommandsBridgeHandler::new(ctx.weak_services())));
        ctx.provide(JS_BRIDGE_SERVICE_KEY, Arc::new(JsCompatFacade::new(bridge.clone()))).unwrap();
        install_host_events(&bridge, &runtime);
        Self { bridge, agents, commands, runtime, directory, windows, _registered }
    }

    async fn mount(&mut self, name: &str, source: &str) {
        let file = self.directory.path().join(format!("{name}.mjs"));
        std::fs::write(&file, source).unwrap();
        self.runtime.mount(&JsBridgePlugin::new(JsPluginSpec::new(name, file.to_string_lossy()))).await.unwrap();
    }

    fn open(&self, chat: &str) {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(chat), 1), Vec::new()).unwrap();
        self.agents.activate(session, AgentOptions::default()).unwrap();
    }
}

/// dsh-vision-router sets a new chat up only if it hears that the chat is new
/// and may be cancelled.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_hears_whether_a_chat_is_new_and_when_it_ends() {
    let _turn = ONE_WORKER.lock().await;
    let mut rig = Rig::new(&[]).await;
    rig.mount("hears", r#"
export function apply(ctx) {
  const heard = globalThis.__heard = {};
  ctx.on('agent/created', ({ agent, source, signal }) => {
    const chat = heard[agent.id] = { source, ended: signal.aborted };
    signal.addEventListener('abort', () => { chat.ended = true; });
  });
}
"#).await;
    rig.open("new");
    let stored = rig.agents.get(&"new".to_owned().into()).unwrap();
    stored.append_event("team/mode", json!({ "enabled": true })).unwrap();
    let session = LiveSession::new(SessionHeader::new(SessionId::from("stored"), 1), stored.events_from(0)).unwrap();
    rig.agents.activate(session, AgentOptions::default()).unwrap();
    let heard = async |wanted: Value| {
        let mut seen = Value::Null;
        for _ in 0..500 {
            seen = rig.bridge.eval_expression("globalThis.__heard", &EvalScope::default()).await.unwrap().into_json();
            if seen == wanted {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(seen, wanted);
    };
    heard(json!({ "new": { "source": "startup", "ended": false }, "stored": { "source": "resume", "ended": false } })).await;
    assert!(rig.agents.dispose_if_same(&stored));
    heard(json!({ "new": { "source": "startup", "ended": true }, "stored": { "source": "resume", "ended": false } })).await;
}

/// The oracle announces a chat once, when it opens. A plugin that someone
/// switches on later reads the list for those before it, however long its
/// module takes to load.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_switched_on_later_reads_the_open_chats() {
    let _turn = ONE_WORKER.lock().await;
    for load in ["", "await new Promise((resolve) => setTimeout(resolve, 300));"] {
        let mut rig = Rig::new(&[]).await;
        rig.open("before");
        rig.mount("late", &format!(
            r#"
export const name = 'late';
export const inject = ['agents'];
{load}
export function apply(ctx) {{
  const seen = globalThis.__late = {{ open: ctx.agents.list().map((agent) => agent.id).sort(), told: [] }};
  ctx.on('agent/created', ({{ agent }}) => {{ seen.told.push(agent.id); }});
}}
"#
        )).await;
        rig.open("after");
        let scope = EvalScope::new();
        let seen = async || rig.bridge.eval_expression("globalThis.__late", &scope).await.unwrap().into_json();
        for _ in 0..500 {
            if seen().await["told"].as_array().unwrap().iter().any(|chat| chat == "after") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(seen().await, json!({ "open": ["before", "parent"], "told": ["after"] }), "{load}");
        rig.bridge.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_keeps_the_commands_out_of_one_chat() {
    let _turn = ONE_WORKER.lock().await;
    let mut rig = Rig::new(&["export", "goal"]).await;
    rig.mount("shield", PLUGIN).await;
    rig.open("bot");
    rig.open("other");
    let Rig { bridge, agents, commands, windows, .. } = &rig;
    let scope = EvalScope::new();

    let bot = ScopeKey::new("bot");
    let shown = |name: &str| commands.find(Some(&bot), name).map(|command| command.description);
    let shielded = |name: &str| shown(name).as_deref() == Some("Not here");
    until("both commands are shielded", || shielded("export") && shielded("goal")).await;
    let run = async |chat: &str, line: &str| {
        let (_controller, signal) = AbortController::new();
        let agent = Arc::new(HandlerAgent(ScopeKey::new(chat)));
        json!(commands.execute(agent, line, &[], &signal).await.unwrap().unwrap().result)
    };
    assert_eq!(run("bot", "/export all").await, json!({ "kind": "error", "text": "/export all does not run here." }));
    assert_eq!(run("other", "/export all").await, json!({ "kind": "success", "text": "the app ran it" }));
    let seen = async || bridge.eval_expression("globalThis.__shield", &scope).await.unwrap().into_json();
    assert_eq!(seen().await, json!({ "registered": 2, "others": 0, "refused": [] }));

    // A change by the app is told once, also when more follows from it.
    let added = commands.register(command("fresh"), None).unwrap();
    until("the new command is shielded", || shielded("fresh")).await;
    assert_eq!(seen().await, json!({ "registered": 5, "others": 1, "refused": [] }));
    drop(added);
    until("the removed command is gone", || shown("fresh").is_none()).await;
    assert_eq!(seen().await, json!({ "registered": 7, "others": 2, "refused": [] }));

    // The plugin's own is told inside its call, and not again by the app.
    bridge.eval_expression("globalThis.__add()", &scope).await.unwrap();
    until("the plugin's own command is shielded", || shielded("own")).await;
    let expected = json!({ "registered": 10, "others": 3, "refused": [], "inside": 1 });
    assert_eq!(seen().await, expected);
    assert_eq!(run("other", "/own").await, json!({ "kind": "success", "text": "the plugin ran it" }));

    // The windows hear of all of it: two shields, the app's command and its
    // shield, the end of both, the plugin's command and its shield.
    until("the windows are told", || windows.load(Ordering::SeqCst) == 8).await;

    // Idle, nothing goes on. A later change comes after all that was under way.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(seen().await, expected);
    assert_eq!(windows.load(Ordering::SeqCst), 8);

    // The chat's end takes its commands along, and no other's.
    agents.dispose(&SessionId::from("bot")).unwrap();
    assert_eq!(shown("export").as_deref(), Some("Host export"));
    assert_eq!(shown("own").as_deref(), Some("For everyone"));
    until("the windows are told of the end", || windows.load(Ordering::SeqCst) == 11).await;
    bridge.shutdown().await.unwrap();
}
