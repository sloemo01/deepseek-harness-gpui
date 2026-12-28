use std::sync::Arc;

use dsh_cordis::js_bridge::{
    EvalScope, JS_COMMAND_MIRROR_SERVICE_KEY, JS_TOOL_MIRROR_SERVICE_KEY, JsBridge, JsCommandCapture, JsCommandMirror,
    JsCommandMirrorService, JsToolCapture, JsToolMirror, JsToolMirrorService, NodeJsBridge,
};
use dsh_cordis::{Context, Plugin};
use dsh_interaction_user_approval::units::u009c::{ApprovalConfig, ApprovalPlugin, ApprovalPolicy};
use dsh_prelude::anyhow::Result;
use dsh_prelude::serde_json::{Value, json};
use dsh_preset_agent_preset_registry::units::u103b::{Registry as Presets, RosterRow, SERVICE};
use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection, SessionProjectionRegistry};
use dsh_vendor_loader::units::u101b::{LegacyModule, LegacyResolver, Registry, activate_with};

use super::super::presets::{LoaderPresetMounter, register_presets};
use super::super::session_persistence_bridge::SessionPersistenceBridgeProvider;

struct Files(String);

impl LegacyResolver for Files {
    fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
        Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
    }
}

/// The app with one preset of its own and a plugin that starts before it.
async fn start(directory: &std::path::Path, plugin: &str) -> (dsh_vendor_loader::units::u101b::Booted, Arc<NodeJsBridge>) {
    start_beside(directory, plugin, &[]).await
}

/// [`start`], with further parts of the app.
async fn start_beside(
    directory: &std::path::Path,
    plugin: &str,
    parts: &[&dyn Plugin],
) -> (dsh_vendor_loader::units::u101b::Booted, Arc<NodeJsBridge>) {
    std::fs::write(directory.join("plugin.mjs"), plugin).unwrap();
    std::fs::write(directory.join("part.mjs"), "export function apply() {}").unwrap();
    let files = || {
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Files(directory.to_string_lossy().into_owned())));
        registry
    };
    let bridge = Arc::new(NodeJsBridge::default());
    let mut registry = files();
    let mounter = LoaderPresetMounter::new(files(), bridge.clone(), EvalScope::default());
    register_presets(&mut registry, Arc::new(mounter)).unwrap();

    let calls = SessionPersistenceBridgeProvider { bridge: bridge.clone(), profile_dir: None };
    let loaded = activate_with(
        vec![
            json!({ "id": "registry", "name": "@deepseek-ai/dsh-agent-preset-registry", "config": { "default": "one" } }),
            json!({ "id": "definition", "name": "@deepseek-ai/dsh-agent-preset",
                "config": { "id": "one", "plugins": [{ "id": "own", "name": "./part.mjs" }] } }),
            json!({ "id": "plugin", "name": "./plugin.mjs" }),
        ],
        &registry,
        bridge.clone(),
        EvalScope::default(),
        &[],
        &[&[&calls as &dyn Plugin], parts].concat(),
    )
    .await
    .unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    (loaded, bridge)
}

/// A plugin's preset is registered once the app has started.
async fn registered(presets: &Presets, id: &str) -> RosterRow {
    loop {
        if let Some(row) = presets.roster().await.into_iter().find(|row| row.id == id) {
            return row;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// dsh-plus copies the default preset for each of its bots while it starts.
/// The app's presets start after every installed plugin.
#[tokio::test]
async fn a_starting_plugin_copies_a_preset_of_the_app() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let copies = r#"
export const inject = ['agentPresets'];
export async function apply(ctx) {
  const { content } = await ctx.agentPresets.readDocument(ctx.agentPresets.defaultId);
  await ctx.agentPresets.register({ id: 'bot', name: `Bot of ${content.includes('./part.mjs')}`, plugins: [{ id: 'part', name: './part.mjs' }] });
}
"#;
    let (loaded, _) = start(directory.path(), copies).await;
    let bot = registered(&loaded.runtime.get::<Presets>(SERVICE).unwrap(), "bot").await;
    assert_eq!((bot.name.as_deref(), bot.broken), (Some("Bot of true"), None));
    loaded.runtime.shutdown().await;
}

/// dsh-follow leases the scope of its chat modes as it registers them, and
/// later refuses to answer in a mode that has another one.
#[tokio::test]
async fn a_starting_plugin_leases_the_scope_of_its_own_preset() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let keeps = r#"
export const inject = ['agentPresets'];
export async function apply({ agentPresets }) {
  const scopeOf = async (id) => {
    const lease = await agentPresets.acquireScope(id);
    await lease[Symbol.asyncDispose]();
    return lease.key;
  };
  const { plugins } = agentPresets.definitions.get('one').config;
  await agentPresets.register({ id: 'mine', name: 'Mine', plugins });
  const listed = agentPresets.definitions.get('mine').config.name;
  const first = await scopeOf('mine');
  const { id, broken } = await agentPresets.resolve('mine');
  const nobody = await scopeOf('nobody').catch((error) => error.message);
  const remove = await agentPresets.register({ id: 'brief', name: 'Brief', plugins });
  await scopeOf('brief');
  await remove();
  const gone = await scopeOf('brief').catch((error) => error.message);
  globalThis.__mine = async () => ({ listed, id, broken, nobody, gone, same: first === await scopeOf('mine') });
}
"#;
    let (loaded, bridge) = start(directory.path(), keeps).await;
    let presets = loaded.runtime.get::<Presets>(SERVICE).unwrap();
    assert_eq!(registered(&presets, "mine").await.broken, None);
    let seen = bridge.eval_expression("globalThis.__mine()", &EvalScope::default()).await.unwrap().into_json();
    let expected = json!({
        "listed": "Mine", "id": "mine", "same": true,
        "nobody": "Unknown agent preset: nobody", "gone": "Unknown agent preset: brief",
    });
    assert_eq!(seen, expected);
    assert!(presets.roster().await.iter().all(|row| row.id != "brief"));
    loaded.runtime.shutdown().await;
}

/// dsh-follow answers its chats in the app's own preset. It leases that
/// preset's scope while it starts and later compares the key.
#[tokio::test]
async fn a_starting_plugin_leases_the_scope_of_a_preset_of_the_app() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let keeps = r#"
export const inject = ['agentPresets'];
export async function apply({ agentPresets }) {
  const scopeOf = async (id) => {
    const lease = await agentPresets.acquireScope(id);
    await lease[Symbol.asyncDispose]();
    return lease.key;
  };
  const known = agentPresets.definitions.has('one');
  const { id, broken } = await agentPresets.resolve('one');
  const first = await scopeOf('one');
  const again = first === await scopeOf('one');
  globalThis.__one = async () => ({ known, id, broken, again, same: first === await scopeOf('one') });
}
"#;
    let (loaded, bridge) = start(directory.path(), keeps).await;
    let presets = loaded.runtime.get::<Presets>(SERVICE).unwrap();
    assert_eq!(registered(&presets, "one").await.broken, None);
    let seen = bridge.eval_expression("globalThis.__one()", &EvalScope::default()).await.unwrap().into_json();
    assert_eq!(seen, json!({ "known": true, "id": "one", "again": true, "same": true }));
    loaded.runtime.shutdown().await;
}

/// dsh-agent-control-center reads the approval policy while it starts and
/// shows "unknown" when nobody answers.
#[tokio::test]
async fn a_starting_plugin_reads_the_configured_approval_policy() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let reads = r#"
export const inject = ['approval'];
export function apply({ approval }) {
  const seen = [approval.config.policy, approval.effectivePolicy({ id: 'chat', events: [] })];
  globalThis.__policy = () => seen;
}
"#;
    let approval = ApprovalPlugin::new(ApprovalConfig { policy: Some(ApprovalPolicy::Never) });
    let (loaded, bridge) = start_beside(directory.path(), reads, &[&approval]).await;
    let seen = bridge.eval_expression("globalThis.__policy()", &EvalScope::default()).await.unwrap().into_json();
    assert_eq!(seen, json!(["never", "never"]));
    loaded.runtime.shutdown().await;
}

/// The names of the tools and commands of plugins that the app has.
#[derive(Clone, Default)]
struct Held(Arc<std::sync::Mutex<Vec<String>>>);

impl Held {
    fn add(&self, name: &str) -> Box<dyn FnOnce() + Send> {
        self.0.lock().unwrap().push(name.to_owned());
        let (held, name) = (self.clone(), name.to_owned());
        Box::new(move || held.0.lock().unwrap().retain(|held| *held != name))
    }

    async fn become_(&self, names: &[&str]) {
        for _ in 0..400 {
            if *self.0.lock().unwrap() == names {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert_eq!(*self.0.lock().unwrap(), names);
    }
}

impl JsToolMirror for Held {
    fn mirror_tool(&self, tool: &JsToolCapture, _: Arc<dyn JsBridge>) -> Result<Box<dyn FnOnce() + Send>, String> {
        Ok(self.add(&tool.name))
    }
}

impl JsCommandMirror for Held {
    fn mirror_command(&self, command: &JsCommandCapture, _: Arc<dyn JsBridge>) -> Result<Box<dyn FnOnce() + Send>, String> {
        Ok(self.add(&command.name))
    }
}

#[dsh_prelude::async_trait]
impl Plugin for Held {
    fn name(&self) -> &'static str {
        "held"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("tools", Arc::new(()))?;
        ctx.provide("commands", Arc::new(()))?;
        ctx.provide(JS_TOOL_MIRROR_SERVICE_KEY, Arc::new(JsToolMirrorService(Arc::new(self.clone()))))?;
        ctx.provide(JS_COMMAND_MIRROR_SERVICE_KEY, Arc::new(JsCommandMirrorService(Arc::new(self.clone()))))?;
        Ok(())
    }
}

/// dsh-hive-panel refuses its own configuration, after it began to load the
/// plugin with its tools. The original keeps a plugin whose start failed until
/// its row ends, so the tools come.
#[tokio::test]
async fn a_plugin_that_did_not_start_may_still_add_plugins() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let fails = r#"
export const inject = ['tools', 'commands'];
const seen = globalThis.__seen = [];
const tool = (name) => ({
  name, description: name, parameters: { type: 'object', properties: {} },
  output: { schema: { type: 'string' }, render: () => [] }, execute: async () => name,
});
const attempt = (what, run) => {
  try { run(); seen.push(`${what}: ok`); } catch (error) { seen.push(`${what}: ${error.code ?? error.message}`); }
};
export function apply(ctx) {
  seen.length = 0;
  ctx.tools.register(tool('before'));
  const add = (when) => () => {
    attempt(`${when}, plugin`, () => ctx.plugin({
      name: 'part',
      inject: ['tools'],
      apply(part) {
        part.tools.register(tool(`part ${when}`));
        part.effect(() => () => seen.push(`${when}, ended`));
      },
    }));
    attempt(`${when}, tool`, () => ctx.tools.register(tool(`own ${when}`)));
    attempt(`${when}, command`, () => ctx.commands.register({ name: 'own', description: 'own', handler() {} }));
  };
  queueMicrotask(add('at once'));
  setTimeout(add('later'), 20);
  throw new Error('no such program');
}
"#;
    std::fs::write(directory.path().join("plugin.mjs"), fails).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    let mut registry = Registry::default();
    registry.set_legacy_resolver(Arc::new(Files(directory.path().to_string_lossy().into_owned())));
    let held = Held::default();
    let calls = SessionPersistenceBridgeProvider { bridge: bridge.clone(), profile_dir: None };
    let row = |disabled: bool| vec![json!({ "id": "plugin", "name": "./plugin.mjs", "disabled": disabled })];
    let loaded =
        activate_with(row(false), &registry, bridge.clone(), EvalScope::default(), &[], &[&held, &calls]).await.unwrap();
    let not_running = || loaded.live.rows().not_running().into_iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(loaded.warnings.len(), 1);
    assert!(loaded.warnings[0].message.contains("no such program"), "{:?}", loaded.warnings);
    assert_eq!((not_running(), loaded.live.running().len()), (vec!["plugin".to_owned()], 0));
    held.become_(&["part later"]).await;
    let seen = async || bridge.eval_expression("globalThis.__seen", &EvalScope::default()).await.unwrap().into_json();
    let inactive = |service: &str| format!("cannot get required service \"{service}\" in inactive context");
    let expected = json!([
        "at once, plugin: INACTIVE_EFFECT", "at once, tool: INACTIVE_EFFECT", "at once, command: INACTIVE_EFFECT",
        "later, plugin: ok", format!("later, tool: {}", inactive("tools")), format!("later, command: {}", inactive("commands")),
    ]);
    assert_eq!(seen().await, expected);

    // A reload that leaves the row alone leaves the plugin alone.
    assert!(loaded.live.reconcile(row(false)).await.unwrap().warnings.is_empty());
    held.become_(&["part later"]).await;
    loaded.live.reconcile(row(true)).await.unwrap();
    held.become_(&[]).await;
    assert_eq!(seen().await.as_array().unwrap().last().unwrap(), "later, ended");
    assert!(not_running().is_empty());
    assert_eq!(loaded.live.reconcile(row(false)).await.unwrap().warnings.len(), 1);
    held.become_(&["part later"]).await;
    loaded.runtime.shutdown().await;
    held.become_(&[]).await;
}

/// @lemoncat7/dsh-partner starts again after it moved its data.
#[tokio::test]
async fn a_plugin_restarts_itself_with_its_tools() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let restarts = r#"
export const inject = ['tools', 'commands'];
const seen = globalThis.__seen = [];
let starts = 0;
export function apply(ctx) {
  const start = ++starts;
  ctx.effect(() => () => seen.push(`ended ${start}`));
  if (start === 3) throw new Error('no such program');
  ctx.tools.register({
    name: `tool ${start}`, description: 'own', parameters: { type: 'object', properties: {} },
    output: { schema: { type: 'string' }, render: () => [] }, execute: async () => 'own',
  });
  globalThis.__restart = () => ctx.fiber.restart().then(() => 'started', (error) => error.message);
}
"#;
    std::fs::write(directory.path().join("plugin.mjs"), restarts).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    let mut registry = Registry::default();
    registry.set_legacy_resolver(Arc::new(Files(directory.path().to_string_lossy().into_owned())));
    let held = Held::default();
    let calls = SessionPersistenceBridgeProvider { bridge: bridge.clone(), profile_dir: None };
    let row = vec![json!({ "id": "plugin", "name": "./plugin.mjs" })];
    let loaded = activate_with(row, &registry, bridge.clone(), EvalScope::default(), &[], &[&held, &calls]).await.unwrap();
    let ask = async |what: &str| bridge.eval_expression(what, &EvalScope::default()).await.unwrap().into_json();
    held.become_(&["tool 1"]).await;
    assert_eq!(ask("globalThis.__restart()").await, "started");
    held.become_(&["tool 2"]).await;
    let refused = ask("globalThis.__restart()").await;
    assert!(refused.as_str().unwrap().contains("no such program"), "{refused}");
    held.become_(&[]).await;
    assert_eq!(ask("globalThis.__seen").await, json!(["ended 1", "ended 2", "ended 3"]));
    assert_eq!(loaded.live.rows().not_running().len(), 1);
    loaded.runtime.shutdown().await;
}

/// Shows what the Host adds to a state.
struct Preset;

impl SessionProjection for Preset {
    fn id(&self) -> &str {
        "permissions"
    }
    fn version(&self) -> u32 {
        2
    }
    fn initial_state(&self) -> Value {
        json!({ "preset": null })
    }
    fn apply(&self, state: &Value, _: &ProjectionEvent) -> Value {
        state.clone()
    }
    fn validate_state(&self, state: &Value) -> bool {
        state.is_object()
    }
    fn has_wire_view(&self) -> bool {
        true
    }
    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(json!({ "currentValue": state["preset"].as_str().unwrap_or("custom") }))
    }
}

#[test]
fn the_worker_gets_the_host_s_view_of_a_state() {
    let shipped = SessionProjectionRegistry::new();
    shipped.register_projection(Arc::new(Preset));
    let view = |key: &str, ver: u32, val: Value| {
        super::view(&shipped, &json!({ "key": key, "row": { "ver": ver, "seq": 0, "val": val } })).unwrap()
    };
    assert_eq!(view("permissions", 2, json!({ "preset": "auto" })), json!({ "currentValue": "auto" }));
    assert_eq!(view("permissions", 2, json!({ "preset": null })), json!({ "currentValue": "custom" }));
    assert_eq!(view("permissions", 1, json!({ "preset": "auto" })), Value::Null, "another version");
    assert_eq!(view("permissions", 2, json!("auto")), Value::Null, "another shape");
    assert_eq!(view("unknown", 2, json!({})), Value::Null);
}
