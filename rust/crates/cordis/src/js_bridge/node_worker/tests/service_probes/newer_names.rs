//! Service names in the form of 0.4.0: `remote:settings` for `remote.settings`,
//! `std:timer` and `ctx.std.timer` for `timer`.

use super::*;

const EARLIER: &str = r#"
export function apply(ctx) {
  ctx.provide('remote.probe', { name: 'probe' });
  ctx.provide('timer', { name: 'timer' });
}
"#;

const NEWER: &str = r#"
export const inject = ['remote:probe', 'std:timer'];
export function apply(ctx) {
  const seen = {
    get: ctx.get('remote:probe').name,
    property: ctx['remote:probe'].name,
    earlier: ctx.get('remote.probe').name,
    timer: ctx.get('std:timer').name,
    std: ctx.std.timer.name,
    missing: ctx.std.other === undefined,
    declared: Object.keys(ctx.fiber.inject),
  };
  ctx.provide('seen', seen);
  ctx.inject({ 'remote:probe': {}, 'late:one': {} }, (inner) => { seen.late = inner.get('late:one'); });
  ctx.provide('own:part', 1);
  // It starts after this one, so it reads the later value.
  ctx.plugin({ inject: ['own:part'], apply(child) { seen.nested = [child.get('own:part'), child['own:part']]; } });
  ctx.set('own:part', 2);
  seen.own = [ctx.get('own:part'), ctx.get('own.part')];
  const apart = ctx.isolate('remote:probe');
  apart.provide('remote:probe', { name: 'apart' });
  seen.apart = [apart.get('remote.probe').name, ctx.get('remote:probe').name];
}
"#;

const LATE: &str = "export function apply(ctx) { ctx.provide('late.one', 'here'); }";

#[tokio::test]
async fn a_plugin_may_name_services_as_0_4_0_does() {
    let dir = probe_dir("newer-names");
    let bridge = NodeJsBridge::default();
    for (name, source) in [("earlier", EARLIER), ("newer", NEWER), ("late", LATE)] {
        fs::write(dir.join(format!("{name}.mjs")), source).unwrap();
        let spec = JsPluginSpec::new(name, format!("./{name}.mjs")).with_base_url(dir.to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &EvalScope::new()).await.unwrap();
    }
    let seen = bridge.eval_expression("ctx.get('seen')", &EvalScope::new()).await.unwrap();
    assert_eq!(
        seen,
        EvalValue::Value(json!({
            "get": "probe", "property": "probe", "earlier": "probe", "timer": "timer", "std": "timer", "missing": true,
            "declared": ["remote.probe", "timer"], "late": "here", "nested": [2, 2], "own": [2, 2], "apart": ["apart", "probe"],
        }))
    );
    bridge.shutdown().await;
    fs::remove_dir_all(&dir).ok();
}

const WORKING: &str = r#"
const log = globalThis.__work = [];
export function apply(ctx) {
  const part = (name) => ({
    apply(child) {
      child.effect(() => () => { log.push(`${name} taken back`); });
      const { signal } = child.fiber;
      signal.addEventListener('abort', () => { log.push(`${name} ending`); });
      void child.fiber.task(async () => {
        await new Promise((resolve) => signal.addEventListener('abort', () => setTimeout(resolve, 20)));
        log.push(`${name} task done`);
      });
    },
  });
  part('plugin').apply(ctx);
  ctx.provide('parts', { child: ctx.plugin(part('child')), inner: ctx.inject([], part('inner').apply), fiber: ctx.fiber });
}
"#;

#[tokio::test]
async fn a_plugin_ends_after_its_tasks() {
    let f = Fixture::new();
    let plugin = f.activate("working.mjs", WORKING).await;
    let ask = async |code: &str| f.bridge.eval_expression(code, &f.scope).await.unwrap();
    let steps = async |part: &str, lines: [&str; 3]| {
        let said = ask(&format!("globalThis.__work.filter((line) => line.startsWith('{part}'))")).await;
        assert_eq!(said, EvalValue::Value(json!(lines)));
    };
    ask("(globalThis.__parts = ctx.get('parts'), null)").await;

    ask("Promise.resolve(globalThis.__parts.child).then((fiber) => fiber.dispose()).then(() => null)").await;
    steps("child", ["child ending", "child task done", "child taken back"]).await;
    ask("Promise.resolve(globalThis.__parts.inner).then((fiber) => fiber.dispose()).then(() => null)").await;
    steps("inner", ["inner ending", "inner task done", "inner taken back"]).await;
    f.dispose(&plugin).await;
    steps("plugin", ["plugin ending", "plugin task done", "plugin taken back"]).await;
    let after = ask(
        "[globalThis.__parts.fiber.signal.aborted, (() => { try { globalThis.__parts.fiber.task(() => 1); } catch (error) { return error.code; } })()]",
    )
    .await;
    assert_eq!(after, EvalValue::Value(json!([true, "INACTIVE_EFFECT"])));
    f.bridge.shutdown().await.unwrap();
}

// The service of 0.3.0 in short: each call says who asked.
const FORGE: &str = r#"
export default class ForgeService {
  constructor(ctx) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
    ctx.reflect.provide('forge', this);
  }
  describe(forge) { return `${forge} for ${this.ctx.asker}`; }
  async readReview(ref, sha) { return `review ${ref} ${sha} for ${this.ctx.asker}`; }
  viewerSources() { return ['probe']; }
  latest(ref) { return `latest ${ref} for ${this.ctx.asker}`; }
}
"#;

const REVIEWER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge', 'forge:review', 'forge:status', 'forge:viewer'];
export async function apply(root) {
  const ctx = root.extend({ asker: 'reviewer' });
  assert.equal(await ctx.forge.review.read('r1', 'abc'), 'review r1 abc for reviewer');
  assert.equal(await ctx.forge.readReview('r1', 'abc'), 'review r1 abc for reviewer');
  assert.equal(ctx.forge.status.latest('r1'), 'latest r1 for reviewer');
  assert.equal(ctx['forge:status'].latest('r1'), 'latest r1 for reviewer');
  assert.deepEqual(ctx.get('forge:viewer').sources(), ['probe']);
  assert.equal(ctx.forge.describe('probe'), 'probe for reviewer');
  globalThis.__reviewed = true;
}
"#;

#[tokio::test]
async fn the_parts_of_the_forge_service_answer_as_in_0_4_0() {
    let f = Fixture::new();
    let package = "node_modules/@deepseek-ai/dsh-experimental-forge";
    fs::create_dir_all(f.dir.path().join(package)).unwrap();
    let forge = f.activate(&format!("{package}/index.mjs"), FORGE).await;
    let reviewer = f.activate("reviewer.mjs", REVIEWER).await;
    let reviewed = f.bridge.eval_expression("globalThis.__reviewed", &f.scope).await.unwrap();
    assert_eq!(reviewed, EvalValue::Value(json!(true)));
    f.dispose(&reviewer).await;
    f.dispose(&forge).await;
    f.bridge.shutdown().await.unwrap();
}

// The service of 0.4.0 in short: it brings the parts itself.
const DIVIDED_FORGE: &str = r#"
const part = (ctx, name, members) => {
  const service = { ctx, ...members };
  Object.defineProperty(service, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
  ctx.reflect.provide(name, service);
};
export default class ForgeService {
  constructor(ctx) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
    ctx.reflect.provide('forge', this);
    const held = this.held = new Map();
    part(ctx, 'forge:review', { async read(ref, sha) { return `${await held.get('probe').review.read(ref, sha)} for ${this.ctx.asker}`; } });
    part(ctx, 'forge:status', { latest(ref) { return `latest ${ref} for ${this.ctx.asker}`; } });
    part(ctx, 'forge:viewer', { sources() { return [...held.values()].filter((one) => one.viewer).map((one) => one.forge); } });
  }
  register(provider) { this.held.set(provider.forge, provider); }
  async findByHead(...args) { return await this.held.get('probe').findByHead(...args); }
}
"#;

// A plugin of 0.3.0: flat members, and a lookup that throws.
const EARLIER_PROVIDER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge'];
export async function apply(root) {
  const ctx = root.extend({ asker: 'reviewer' });
  ctx.forge.register({
    forge: 'probe', hosts: ['fixture.invalid'], label: 'Probe', changeRequestNoun: 'request', prefix: 'review',
    async readReview(ref, sha) { return `${this.prefix} ${ref} ${sha}`; },
    async findByHead(repository) {
      if (repository === 'mine') return ['r1'];
      throw Object.assign(new Error('not signed in'), { code: 'auth' });
    },
  });
  assert.equal(await ctx.forge.readReview('r1', 'abc'), 'review r1 abc for reviewer');
  assert.equal(await ctx.forge.review.read('r1', 'abc'), 'review r1 abc for reviewer');
  assert.equal(ctx.forge.latest('r1'), 'latest r1 for reviewer');
  assert.deepEqual(ctx.forge.viewerSources(), []);
  assert.deepEqual(await ctx.forge.findByHead('mine', 'topic'), ['r1']);
  assert.deepEqual(await ctx.forge.findByHead('other', 'topic'), { code: 'auth', message: 'not signed in' });
  globalThis.__reviewed = true;
}
"#;

#[tokio::test]
async fn an_earlier_plugin_uses_the_divided_forge_service() {
    let f = Fixture::new();
    let package = "node_modules/@deepseek-ai/dsh-experimental-forge";
    fs::create_dir_all(f.dir.path().join(package)).unwrap();
    let forge = f.activate(&format!("{package}/index.mjs"), DIVIDED_FORGE).await;
    let plugin = f.activate("earlier.mjs", EARLIER_PROVIDER).await;
    let reviewed = f.bridge.eval_expression("globalThis.__reviewed", &f.scope).await.unwrap();
    assert_eq!(reviewed, EvalValue::Value(json!(true)));
    f.dispose(&plugin).await;
    f.dispose(&forge).await;
    f.bridge.shutdown().await.unwrap();
}

/// Finds one chat for "walrus" and never answers "slow".
struct Chats;

#[async_trait]
impl JsHostServiceHandler for Chats {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service == "sessionSearch/search" {
            assert_eq!(params["options"], json!({ "preferContentExcerpt": true }));
        }
        match (service, params["query"]["query"].as_str()) {
            ("sessionSearch/search", Some("slow")) => std::future::pending().await,
            ("sessionSearch/search", Some("walrus")) => {
                Ok(Some(json!({ "items": [{ "sessionId": "one" }], "hasMore": false, "complete": true })))
            }
            ("sessionSearch/search", _) => Ok(Some(json!({ "items": [], "hasMore": false, "complete": true }))),
            ("sessionSearch/searchSession", _) => {
                Err(json!({ "code": "SESSION_SEARCH_SESSION_NOT_FOUND", "message": "session \"x\" is not stored" }).to_string())
            }
            _ => Ok(None),
        }
    }

    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "sessionSearch/capabilities").then(|| Ok(json!({ "enabled": true, "indexedFields": ["title"], "maxLimit": 100 })))
    }
}

const SEARCHER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['sessionSearch'];
export async function apply(ctx) {
  const options = { preferContentExcerpt: true };
  const frames = async (query) => { const all = []; for await (const frame of ctx.sessionSearch.stream({ query }, options)) all.push(frame); return all; };
  assert.equal(ctx.sessionSearch.capabilities().enabled, true);
  const done = { hasMore: false, complete: true };
  assert.deepEqual(await ctx.sessionSearch.search({ query: 'walrus' }, options), { items: [{ sessionId: 'one' }], ...done });
  assert.deepEqual(await frames('walrus'), [{ type: 'matches', items: [{ sessionId: 'one' }] }, { type: 'done', ...done }]);
  assert.deepEqual(await frames('none'), [{ type: 'done', ...done }]);
  await assert.rejects(ctx.sessionSearch.searchSession({ sessionId: 'x', query: 'a' }), { code: 'SESSION_SEARCH_SESSION_NOT_FOUND' });
  const signal = AbortSignal.timeout(20);
  await assert.rejects(ctx.sessionSearch.search({ query: 'slow' }, { ...options, signal }), { code: 'SESSION_SEARCH_ABORTED' });
  await assert.rejects(ctx.sessionSearch.search({ query: 'walrus' }, { ...options, signal }), { code: 'SESSION_SEARCH_ABORTED' });
}
"#;

const WITHOUT_CHATS: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  assert.equal(ctx.sessionSearch.capabilities().enabled, false);
  await assert.rejects(ctx.sessionSearch.search({ query: 'walrus' }), { code: 'SESSION_SEARCH_DISABLED' });
}
"#;

const SEARCH_ERROR: &str = r#"
export class SessionSearchError extends Error {
  constructor(message, code, options) { super(message, options); this.code = code; }
}
"#;

// The model's search tool, which brings the package with the error class.
const SEARCH_TOOL: &str = r#"
import assert from 'node:assert/strict';
import { SessionSearchError } from '@deepseek-ai/dsh-session-search';
export async function apply(ctx) {
  const refused = (code) => (error) => error instanceof SessionSearchError && error.code === code;
  await assert.rejects(ctx.sessionSearch.searchSession({ sessionId: 'x', query: 'a' }), refused('SESSION_SEARCH_SESSION_NOT_FOUND'));
  const signal = AbortSignal.abort();
  await assert.rejects(ctx.sessionSearch.search({ query: 'walrus' }, { signal }), refused('SESSION_SEARCH_ABORTED'));
}
"#;

#[tokio::test]
async fn a_refused_search_is_an_error_of_the_plugins_own_package() {
    let mut f = Fixture::new();
    f.scope.service_names.push("sessionPersistence".into());
    f.bridge.add_host_service_handler(Arc::new(Chats));
    let scope = f.dir.path().join("node_modules/@deepseek-ai");
    let package = scope.join("dsh-session-search");
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(scope.join("dsh-tool-session-query/lib")).unwrap();
    let manifest = json!({ "name": "@deepseek-ai/dsh-session-search", "type": "module", "exports": "./index.js" });
    fs::write(package.join("package.json"), manifest.to_string()).unwrap();
    fs::write(package.join("index.js"), SEARCH_ERROR).unwrap();
    f.activate("node_modules/@deepseek-ai/dsh-tool-session-query/lib/index.mjs", SEARCH_TOOL).await;
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_plugin_searches_the_chats_as_in_0_4_0() {
    let mut f = Fixture::new();
    f.scope.service_names.push("sessionPersistence".into());
    f.activate("without.mjs", WITHOUT_CHATS).await;
    f.bridge.add_host_service_handler(Arc::new(Chats));
    f.activate("searcher.mjs", SEARCHER).await;
    f.bridge.shutdown().await.unwrap();
}

const REACHER: &str = r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  ctx.provide('lab.one', { name: 'first' });
  ctx.reflect.namespace('lab');
  assert.equal(ctx.lab.one.name, 'first');
  assert.equal(ctx.lab.two, undefined);
  assert.throws(() => ctx.reflect.namespace('std'), /already declared/);
  globalThis.__reached = true;
}
"#;

// The working directory service of before 0.4.0 in short.
const FOLDERS: &str = r#"
export function apply(ctx) {
  ctx.provide('workingDirectory', {
    async set(agent, path) { return path; },
    host: (session) => session?.host,
  });
}
"#;

const MOVER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['workingDirectory'];
export async function apply(ctx) {
  const directory = ctx.workingDirectory;
  const here = { session: {} };
  assert.equal(await directory.set(here, '/a'), '/a');
  assert.equal(await directory.set(here, '/a', undefined, null), '/a');
  await directory.setHost(here, null);
  const refused = { code: 'WORKING_DIRECTORY_INVALID', message: /another machine/ };
  await assert.rejects(directory.set(here, '/a', undefined, { id: 'box', cwd: '/a' }), refused);
  await assert.rejects(directory.setHost(here, { id: 'box', cwd: '/a' }), refused);
  await assert.rejects(directory.setHost({ session: { host: { id: 'box' } } }, null), refused);
  globalThis.__moved = true;
}
"#;

#[tokio::test]
async fn newer_names_do_what_they_say_or_refuse() {
    let f = Fixture::new();
    f.activate("reacher.mjs", REACHER).await;
    f.activate("folders.mjs", FOLDERS).await;
    f.activate("mover.mjs", MOVER).await;
    let done = f.bridge.eval_expression("[globalThis.__reached, globalThis.__moved]", &f.scope).await.unwrap();
    assert_eq!(done, EvalValue::Value(json!([true, true])));
    f.bridge.shutdown().await.unwrap();
}

#[test]
fn a_root_does_not_hide_a_tool_from_get_registration() {
    run_worker_module_driver(
        "newer-names-registration",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  hostServiceCall = async () => {};
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  const bash = { name: 'bash', description: 'bash', parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => '' };
  tools.register(bash);
  tools.setRoot({ get: () => undefined, getAll: () => [] });
  assert.equal(tools.get('bash'), undefined);
  assert.equal(tools.getRegistration('bash')?.execute, bash.execute);
  assert.equal(tools.getRegistration('other'), undefined);
  console.error('newer-names-registration-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "newer-names-registration-passed",
    );
}

#[test]
fn a_workspace_registry_answers_to_the_names_of_0_4_0() {
    run_worker_module_driver(
        "newer-names-workspaces",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const folder = fs.realpathSync(process.cwd());
  const row = { id: 'w', path: folder, otherFolders: ['/two'], title: 'here', createdAt: 'then', updatedAt: 'now', sessionIds: ['chat'] };
  hostRowsSync = () => ({ workspaces: [row], archivedSessionIds: [], pinnedSessionIds: [] });
  class WorkspaceRegistry { enqueueOperation() {} }
  const registry = new WorkspaceRegistry();
  routeWorkspacesThroughHost(registry);
  const workspace = registry.resolveBySession('chat');
  assert.equal(workspace.path, folder);
  assert.equal(registry.resolveBySession('other'), undefined);
  assert.equal(registry.environments.mainDirectory(workspace.defaultEnvironmentId), folder);
  const folders = [{ kind: 'dir', path: folder }, { kind: 'dir', path: '/two' }];
  assert.deepEqual(registry.environments.get('w').resources, folders);
  assert.equal((await registry.findByMainDirectory(folder))[0], workspace);
  assert.throws(() => registry.environments.mainDirectory('gone'), { code: 'ENVIRONMENT_UNKNOWN' });
  const asked = [];
  remoteInvoke = async (service, method, { request }) => {
    asked.push([service, method, request.environmentId]);
    if (request.resources.length === 0) throw new Error('an environment needs at least one directory');
    row.otherFolders = request.resources.slice(1).map((resource) => resource.path);
  };
  await assert.rejects(registry.environments.setResources('w', []), {
    code: 'ENVIRONMENT_RESOURCES_INVALID', message: 'an environment needs at least one directory',
  });
  assert.deepEqual((await registry.environments.setResources('w', [folders[0]])).resources, [folders[0]]);
  assert.deepEqual(asked, [['workspace', 'updateEnvironment', 'w'], ['workspace', 'updateEnvironment', 'w']]);

  // A registry of 0.4.0 reads environments of its own until it has started.
  const start = Symbol.for('cordis.init');
  const seen = [];
  const Service = class { constructor() { routeWorkspacesThroughHost(this); } };
  const Newer = { WorkspaceRegistry: class WorkspaceRegistry extends Service {
    environments;
    constructor() { super(); this.environments = { get: (id) => `own ${id}` }; }
    enqueueOperation() {}
    resolveBySession() { return 'own'; }
    async [start]() { seen.push(this.environments.get('w')); }
  } }.WorkspaceRegistry;
  const newer = new Newer();
  await newer[start]();
  assert.deepEqual(seen, ['own w']);
  assert.equal(newer.environments.mainDirectory('w'), folder);
  assert.equal(newer.resolveBySession('chat').id, 'w');
  console.error('newer-names-workspaces-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "newer-names-workspaces-passed",
    );
}

#[test]
fn plugins_hear_when_a_question_waits_for_the_person() {
    run_worker_module_driver(
        "newer-names-question",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const agent = mirrorAgent('chat');
  const heard = [];
  for (const name of ['agent/paused', 'agent/resumed']) {
    workerEvents.on(name, ({ agent: told, id, cancelled }) => { heard.push([name, told.id, id, cancelled ?? null]); });
  }
  const stopped = new AbortController();
  const ask = (answer, signal) => workerEvents.waterfall({}, 'user-questions/request', { agent, signal, questions: [] }, answer);
  assert.equal(await ask(async () => 'yes'), 'yes');
  await assert.rejects(ask(async () => { stopped.abort(); throw new Error('stopped'); }, stopped.signal), /stopped/);
  const ids = [heard[0][2], heard[2][2]];
  assert.notEqual(ids[0], ids[1]);
  assert.deepEqual(heard, [
    ['agent/paused', 'chat', ids[0], null], ['agent/resumed', 'chat', ids[0], null],
    ['agent/paused', 'chat', ids[1], null], ['agent/resumed', 'chat', ids[1], true],
  ]);
  // The questions service of 0.4.0 says both itself.
  serviceRegistry.userQuestions = { withPause() {} };
  await ask(async () => 'yes');
  assert.equal(heard.length, 4);
  console.error('newer-names-question-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "newer-names-question-passed",
    );
}
