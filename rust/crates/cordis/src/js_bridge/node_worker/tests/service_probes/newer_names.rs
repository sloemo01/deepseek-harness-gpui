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

#[tokio::test]
async fn a_plugin_searches_the_chats_as_in_0_4_0() {
    let mut f = Fixture::new();
    f.scope.service_names.push("sessionPersistence".into());
    f.activate("without.mjs", WITHOUT_CHATS).await;
    f.bridge.add_host_service_handler(Arc::new(Chats));
    f.activate("searcher.mjs", SEARCHER).await;
    f.bridge.shutdown().await.unwrap();
}
