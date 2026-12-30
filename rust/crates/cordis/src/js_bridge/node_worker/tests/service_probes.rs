//! Live service probes. A name in EvalScope, a serialized service descriptor or
//! a successful remote call cannot substitute for another plugin invoking it.

use super::*;

mod agent_commands;
mod agent_loop;
mod analytics;
mod approval_choice;
mod browser_mods;
mod client_config;
mod client_graph;
mod compaction;
mod cua_access;
mod exec_hosts;
mod fork_session;
mod forge_services;
mod host_hooks;
mod import_limits;
mod agent_scope;
mod agent_setup;
mod frozen;
mod fs_copies;
mod import_only;
mod last_answers;
mod given_up_registrations;
mod included_tools;
mod log_exclusions;
mod newer_names;
mod optional_hosts;
mod pi_ai;
mod plan_mode;
mod pruner;
mod runtime_services;
mod service_events;
mod session_data;
mod session_registry;
mod session_services;
mod share_accounts;
mod speech;
mod terminal_controller;
mod subagent_providers;
mod team_mode;
mod terminals;
mod tool_changes;
mod tool_guidance;
mod tool_restrictions;
mod typert_definitions;
mod typert_gateway;
mod unscoped_tools;
mod web_answers;

/// Worker script caching happens in Rust, before the worker sees EvalScope.
/// Re-enter this one test with a private home instead of changing the parallel
/// test process's environment. The completion marker also catches a stale test
/// filter (libtest considers zero matching tests a success).
async fn isolated(test: &str, probe: impl Future<Output = ()>) {
    isolated_child(test, probe, false).await;
}

/// Only explicitly ignored oracle probes receive the user-selected public
/// package tree. No build-time stage path or inherited profile is involved.
async fn isolated_stage(test: &str, probe: impl Future<Output = ()>) {
    isolated_child(test, probe, true).await;
}

async fn isolated_child(test: &str, probe: impl Future<Output = ()>, oracle: bool) {
    const CHILD: &str = "DSH_CORDIS_ISOLATED_PROBE";
    let module = module_path!().split_once("::").unwrap().1;
    let name = format!("{module}::{test}");
    if std::env::var(CHILD).as_deref() == Ok(name.as_str()) {
        time::timeout(Duration::from_secs(40), probe)
            .await
            .expect("service probe stalled");
        fs::write("probe-completed", name).unwrap();
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", &name])
        .env_clear()
        .env(CHILD, &name)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .current_dir(home.path())
        .kill_on_drop(true);
    if oracle {
        let stage = std::env::var_os("DSH_RC4_STAGE").expect("set DSH_RC4_STAGE to the stage root");
        let stage = std::path::Path::new(&stage)
            .canonicalize()
            .expect("DSH_RC4_STAGE must point to the stage root");
        assert!(stage.join("node_modules/@deepseek-ai").is_dir());
        child.arg("--ignored").env("DSH_RC4_STAGE", stage);
    }
    for var in ["HOME", "USERPROFILE", "DSH_HOME", "TMPDIR", "TMP", "TEMP"] {
        child.env(var, home.path());
    }
    let status = time::timeout(Duration::from_secs(55), child.status())
        .await
        .expect("isolated test timed out")
        .unwrap();
    assert!(status.success(), "{name} failed: {status}");
    assert_eq!(
        fs::read_to_string(home.path().join("probe-completed")).unwrap(),
        name
    );
}

struct Fixture {
    bridge: NodeJsBridge,
    scope: EvalScope,
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            bridge: NodeJsBridge::default(),
            scope: EvalScope::new()
                .with_cwd(dir.path())
                .with_dsh_home(dir.path()),
            dir,
        }
    }

    async fn activate(&self, file: &str, source: &str) -> String {
        let path = self.dir.path().join(file);
        fs::write(&path, source).unwrap();
        let spec = JsPluginSpec::new(file, path.to_string_lossy());
        self.bridge
            .activate_plugin(&spec, &self.scope)
            .await
            .unwrap_or_else(|err| panic!("{file}: {err}"))
            .activation_id
    }

    async fn dispose(&self, activation: &str) {
        let report = self.bridge.dispose_plugin(activation).await.unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }
}

#[tokio::test]
async fn stale_effect_disposers_never_repeat_owner_teardown() {
    isolated("stale_effect_disposers_never_repeat_owner_teardown", async {
        let f = Fixture::new();
        let owner = f.activate("owner.mjs", r#"
export async function apply(ctx) {
  const state = globalThis.disposalProbe = { calls: [], stale: [] };
  async function register(scope, label) {
    const record = () => { state.calls.push(label); };
    const first = scope.effect(() => record);
    state.stale.push(scope.effect(() => record), first);
    await first();
    await first();
  }
  await register(ctx, 'root');
  await ctx.plugin(async child => { await register(child, 'child'); }).await();
}
"#).await;
        f.dispose(&owner).await;
        let check = f.activate("check.mjs", r#"
import assert from 'node:assert/strict';
export async function apply() {
  const { calls, stale } = globalThis.disposalProbe;
  assert.deepEqual(calls, ['root', 'child', 'child', 'root']);
  for (const dispose of stale) await dispose();
  assert.deepEqual(calls, ['root', 'child', 'child', 'root']);
}
"#).await;
        f.dispose(&check).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

// Use the repository's provider, not a mock of the methods being tested. Node
// strips erasable types in .mts outside node_modules. Only replace the Cordis /
// Typert base and omit its RPC decorators; no workspace JS dependencies or
// installed plugins are loaded. Browser dispatch is tested separately.
fn accounts_provider() -> String {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/client/ui-connector-account/src/index.ts"
    ));
    let import = "import { Remote, TypertRemoteService } from '@deepseek-ai/dsh-typert-protocol'";
    assert!(source.contains(import));
    source
        .replace(import, SERVICE_BASE)
        .replace("  @Remote({ mode: 'stream' })\n", "")
        .replace("  @Remote\n", "")
}

const SERVICE_BASE: &str = r#"
class TypertRemoteService {
  constructor(ctx, name) {
    this.ctx = ctx;
    this.name = name;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
    ctx.reflect.provide(name, this);
    // Probe accessor resolution on the activation context, not a made-up
    // implementation of the host's Typert invocation stack.
    ctx.accessor('invocation', {get: () => undefined});
    this.typertRemote = {serviceKey: name, namespace: name};
  }
}
"#;

const WATCHER: &str = r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('connectorAccounts'), undefined);
  const p = globalThis.probe = { observed: 0, refreshed: 0, stopped: 0, calls: [] };
  p.ready = ctx.inject(['connectorAccounts'], async scope => {
    const registry = scope.connectorAccounts;
    assert.equal(registry.ctx, scope);
    const controller = new AbortController();
    scope.effect(() => () => controller.abort());
    const stream = registry.watch(controller.signal);
    p.next = () => stream.next();
    assert.deepEqual(await p.next(), {done: false, value: {accounts: []}});
    p.watching = true;
  });
}
"#;

const REGISTRAR: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = globalThis.probe;
  await p.ready;
  assert.equal(p.watching, true);
  await ctx.inject(['connectorAccounts'], scope => {
    const registry = scope.connectorAccounts;
    assert.equal(registry.ctx, scope);
    const account = { internal: 'source-only' };
    let view = {account}, changed;
    const source = {
      observe(f) { p.observed++; changed = f; return () => { p.stopped++; changed = undefined; }; },
      snapshot() { return view; },
      refresh() { p.refreshed++; },
      start(kind) {
        p.calls.push(kind);
        if (view.operation) throw new Error('operation already running');
        view = {account, operation: {id: 'op1', kind, phase: 'waiting', cancellable: true}};
        changed(); changed();
        return 'op1';
      },
      async cancel(id) {
        assert.equal(id, view.operation.id);
        await Promise.resolve();
        p.calls.push(id);
        view = {account, result: {id, kind: 'connect', outcome: 'cancelled'}};
        changed();
      },
    };
    const text = {en: 'Example'};
    const registration = {
      key: 'one', packageName: '@fixture/one', source,
      copy: {title: text, hint: text, activation: {title: text, body: text, connect: text}},
      operations: [{kind: 'connect', notice: {en: 'Connected'}}],
      present(v) {
        assert.equal(v.account, account);
        return {phase: v.operation ? 'connecting' : 'disconnected', status: text, buttons: [], notes: []};
      },
    };
    scope.effect(() => {
      const withdraw = registry.register(registration);
      assert.equal(typeof withdraw, 'function');
      p.stale ??= withdraw;
      return withdraw;
    });
    assert.throws(() => registry.register(registration), /already registered/);
    assert.throws(() => registry.register({...registration, key: 'two'}), /already has an account/);
  });
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['connectorAccounts'];
export async function apply(ctx) {
  const p = globalThis.probe;
  const name = 'connectorAccounts';
  assert.equal(ctx.isolate(name).get(name), undefined);
  assert.equal(ctx.reflect.props.invocation.type, 'accessor');
  assert.equal(ctx.invocation, undefined);
  assert.equal(ctx.reflect.get(name).ctx, ctx);
  const registry = ctx.connectorAccounts;
  assert.equal(registry.ctx, ctx);
  assert.deepEqual([p.observed, p.refreshed, p.stopped], [1, 1, 0]);
  const entry = async () => {
    const {done, value} = await p.next();
    assert.equal(done, false);
    assert.equal(value.accounts.length, 1);
    const [account] = value.accounts;
    assert.equal(account.key, 'one');
    assert.equal(account.packageName, '@fixture/one');
    assert.equal(account.copy.title.en, 'Example');
    assert.ok(!JSON.stringify(value).includes('source-only'));
    return account;
  };
  assert.equal((await entry()).display.phase, 'disconnected');
  await assert.rejects(registry.start('one', 'other'), /no page operation/);
  await assert.rejects(async () => registry.cancel('missing', 'op1'), /not registered/);
  assert.equal(await registry.start('one', 'connect'), 'op1');
  const pending = await entry();
  assert.equal(pending.display.phase, 'connecting');
  assert.deepEqual(pending.operation, {id: 'op1'});
  await assert.rejects(registry.start('one', 'connect'), /operation already running/);
  await registry.cancel('one', 'op1');
  assert.deepEqual(p.calls, ['connect', 'connect', 'op1']);
  assert.deepEqual((await entry()).result, {id: 'op1'});
  p.consumed = true;
}
"#;

#[tokio::test]
async fn connector_accounts_serves_live_injected_consumers() {
    isolated("connector_accounts_serves_live_injected_consumers", async {
        let f = Fixture::new();
        let watcher = f.activate("watch.mjs", WATCHER).await;
        let provider = f.activate("registry.mts", &accounts_provider()).await;
        let owner = f.activate("register.mjs", REGISTRAR).await;
        let caller = f.activate("consume.mjs", CONSUMER).await;
        f.dispose(&caller).await;
        f.dispose(&owner).await;
        let check = f
            .activate(
                "withdrawn.mjs",
                r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = globalThis.probe;
  assert.equal(p.consumed, true);
  assert.equal(p.stopped, 1);
  assert.deepEqual(await p.next(), {done: false, value: {accounts: []}});
  await assert.rejects(ctx.connectorAccounts.start('one', 'connect'), /not registered/);
}
"#,
            )
            .await;
        f.dispose(&check).await;
        let replacement = f.activate("register.mjs", REGISTRAR).await;
        let check = f
            .activate(
                "replaced.mjs",
                r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = globalThis.probe;
  p.stale();
  assert.deepEqual([p.observed, p.refreshed, p.stopped], [2, 2, 1]);
  assert.equal((await p.next()).value.accounts.length, 1);
  p.pending = p.next();
}
"#,
            )
            .await;
        f.dispose(&check).await;
        f.dispose(&provider).await;
        f.dispose(&replacement).await;
        let check = f
            .activate(
                "unpublished.mjs",
                r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = globalThis.probe;
  assert.equal(ctx.get('connectorAccounts'), undefined);
  assert.equal(ctx.reflect.props.invocation, undefined);
  assert.equal((await p.pending).done, true);
  assert.equal(p.stopped, 2);
  p.completed = true;
}
"#,
            )
            .await;
        assert_eq!(
            f.bridge
                .eval_expression("globalThis.probe.completed", &f.scope)
                .await
                .unwrap(),
            EvalValue::Value(json!(true))
        );
        f.dispose(&check).await;
        f.dispose(&watcher).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}
