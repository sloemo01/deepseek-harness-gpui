//! Optional providers: load the repository implementations, not service-name
//! projections. No installed plugins, agents, browser, or model are needed.
use super::*;

async fn check(f: &Fixture, file: &str, body: &str) {
    let source = format!(
        "import assert from 'node:assert/strict';\nexport async function apply(ctx) {{\n{body}\n globalThis.checked = {file:?};\n}}"
    );
    let id = f.activate(file, &source).await;
    assert_eq!(
        f.bridge
            .eval_expression("globalThis.checked", &f.scope)
            .await
            .unwrap(),
        EvalValue::Value(json!(file)),
    );
    f.dispose(&id).await;
}

#[tokio::test]
async fn browser_use_registration_belongs_to_the_consumer() {
    isolated("browser_mods::browser_use_registration_belongs_to_the_consumer", async {
        let f = Fixture::new();
        let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"),
            "/../../../packages/browser-use/browser-use/src/index.ts"));
        let provider = source.replace("import { Context, Service } from '@deepseek-ai/cordis'",
            &format!("{SERVICE_BASE}\nconst Service = TypertRemoteService;"));
        let registry = f.activate("browser.mts", &provider).await;
        let owner = f.activate("owner.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.browserUse.providerName, undefined);
  globalThis.releaseFirst = ctx.browserUse.register('first');
  assert.equal(typeof globalThis.releaseFirst, 'function');
}
"#).await;
        check(&f, "conflict.mjs", r#"
  assert.equal(ctx.browserUse.providerName, 'first');
  for (const name of ['first', 'other']) {
    assert.throws(() => ctx.browserUse.register(name), /browser use provider "first" is already registered/);
  }
"#).await;
        f.dispose(&owner).await;
        check(&f, "replacement.mjs", r#"
  assert.equal(ctx.browserUse.providerName, undefined);
  const release = ctx.browserUse.register('second');
  await globalThis.releaseFirst();
  assert.equal(ctx.browserUse.providerName, 'second');
  await release();
  assert.equal(ctx.browserUse.providerName, undefined);
"#).await;
        f.dispose(&registry).await;
        check(&f, "gone.mjs", "assert.equal(ctx.get('browserUse'), undefined);").await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

macro_rules! mods_source {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../packages/experimental/claude-code-mods/src/",
            $file,
            ".ts"
        ))
    };
}

// Node's .mts loader erases types but not constructor parameter properties.
// Lower only those declarations to assignments; leave the actual methods,
// hook dispatch, renderer, action table and disposal paths intact.
fn mods_provider(f: &Fixture) -> String {
    let chain = mods_source!("chain")
        .replace("'@deepseek-ai/dsh-util-values'", "'./util-values.ts'")
        .replace("constructor(readonly ms: number, private readonly now: () => number = () => performance.now()) {",
                 "constructor(ms, now = () => performance.now()) { this.ms = ms; this.now = now;");
    let engine = mods_source!("engine")
        .replace("constructor(readonly reason: string) {\n    super(reason)",
                 "constructor(reason) {\n    super(reason); this.reason = reason;")
        .replace("constructor(private readonly report: (line: string) => void, private readonly owner: string) {}",
                 "constructor(report, owner) { this.report = report; this.owner = owner; }")
        .replace("constructor(private readonly options: ModsEngineOptions<B>) {}",
                 "constructor(options) { this.options = options; }");
    let surfaces = mods_source!("surfaces").replace(
        "constructor(private readonly host: SurfaceHost) {}",
        "constructor(host) { this.host = host; }",
    );
    let util = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/util/values/src/index.ts"
    ));
    let util = util.split_once("export { PartialArguments,").unwrap().0;
    for (file, source) in [
        ("chain", chain.as_str()),
        ("engine", engine.as_str()),
        ("surfaces", surfaces.as_str()),
        ("util-values", util),
        ("module", mods_source!("module")),
        ("matcher", mods_source!("matcher")),
        ("values", mods_source!("values")),
        ("api", mods_source!("api")),
        ("elements", mods_source!("elements")),
        ("tool-names", mods_source!("tool-names")),
    ] {
        fs::write(
            f.dir.path().join(format!("{file}.mts")),
            source.replace(".ts'", ".mts'"),
        )
        .unwrap();
    }
    // Avoid importing external SDKs and the host-operation adapter (storage,
    // processes, tools). Nothing in the drawing below calls those operations.
    let index = mods_source!("index")
        .lines()
        .filter(|line| {
            !(line.starts_with("import ")
                && (line.contains("'@deepseek-ai/") || line.contains("'./host-ops.ts'")))
                && !line.starts_with("export {")
                && !line.trim_start().starts_with("@Remote")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace(".ts'", ".mts'")
        .replace(
            "constructor(private readonly report: (line: string) => void) {}",
            "constructor(report) { this.report = report; }",
        );
    let peers = r#"
const brandString = value => value;
const FiberState = { UNLOADING: 5 };
const z = { object: () => undefined, number: () => ({ default: n => n }), string: () => String, dict: () => Object };
const createHostOps = () => Object.create(null);
"#;
    format!("{SERVICE_BASE}\n{peers}\n{index}")
}

#[tokio::test]
async fn claude_code_mods_dispatches_a_live_band_and_unloads() {
    isolated("browser_mods::claude_code_mods_dispatches_a_live_band_and_unloads", async {
        let f = Fixture::new();
        let peers = f.activate("peers.mjs", r#"
export function apply(ctx) {
  const agent = { id: 'test', session: { id: 'test', header: {} } };
  ctx.provide('agents', { get: id => id === agent.id ? agent : undefined });
  ctx.provide('workingDirectory', { ensure: async () => process.cwd() });
}
"#).await;
        let provider = f.activate("mods.mts", &mods_provider(&f)).await;
        let owner = f.activate("mod-owner.mjs", r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const service = ctx.claudeCodeMods;
  let count = 0;
  const unload = await service.add({ name: 'counter', version: '1', register(on) {
    on('ui.render', {component: 'AbovePrompt'}, ($, event) => {
      const { Button } = $.ui.resolve(event);
      return Button({label: `count ${count}`, onPress: () => { count++; }});
    });
  }});
  ctx.effect(() => unload);
  assert.deepEqual(service.mods.map(mod => mod.name), ['counter']);
}
"#).await;
        check(&f, "press.mjs", r#"
  const service = ctx.claudeCodeMods;
  const agent = ctx.agents.get('test');
  await assert.rejects(service.add({name: 'counter', register() {}}), /already loaded/);
  await assert.rejects(service.add({name: 'broken', register() {throw new Error('bad fixture')}}), /hooks module did not load/);
  assert.deepEqual(service.mods.map(mod => mod.name), ['counter']);
  const dropSecond = await service.add({name: 'second', register() {}});
  assert.deepEqual(service.mods.map(mod => mod.name), ['counter', 'second']);
  await dropSecond();
  const controller = new AbortController();
  const stream = service.watchBand(agent, controller.signal);
  const first = (await stream.next()).value;
  assert.equal(first.tree[0].props.label, 'count 0');
  const action = first.tree[0].actionId;
  const next = await service.pressBand(agent, first.generation, action);
  assert.equal(next.tree[0].props.label, 'count 1');
  assert.ok(next.generation > first.generation);
  assert.deepEqual((await stream.next()).value, next);
  assert.deepEqual(await service.pressBand(agent, first.generation, action), next);
  assert.deepEqual(await service.pressBand(agent, next.generation, 'missing'), next);
  controller.abort();
  assert.equal((await stream.next()).done, true);
"#).await;
        f.dispose(&owner).await;
        check(&f, "unloaded.mjs", r#"
  const service = ctx.claudeCodeMods;
  assert.deepEqual(service.mods, []);
  const unload = await service.add({name: 'counter', register() {}});
  await unload();
  assert.deepEqual(service.mods, []);
"#).await;
        let watcher = f.activate("watch.mjs", r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const stream = ctx.claudeCodeMods.watchBand(ctx.agents.get('test'), new AbortController().signal);
  assert.equal((await stream.next()).done, false);
  globalThis.closing = stream.next();
}
"#).await;
        f.dispose(&provider).await;
        check(&f, "gone.mjs", r#"
  assert.equal(ctx.get('claudeCodeMods'), undefined);
  assert.equal((await globalThis.closing).done, true);
"#).await;
        f.dispose(&watcher).await;
        f.dispose(&peers).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
