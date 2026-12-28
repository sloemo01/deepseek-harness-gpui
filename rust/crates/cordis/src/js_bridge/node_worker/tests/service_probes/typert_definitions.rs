//! Strict definitions of plugins, those a package exports as `./typert`, and
//! the endpoints the Host may pass on from the app's page. Each probe that
//! needs `ctx.typert` runs with a double of the original's two rows, and once
//! more, ignored, with the original's packages.

use super::*;
use crate::js_bridge::{PageReply, PluginEndpoint};

mod stand_ins;

/// Codecs as generated ones behave: `parse` returns what the type declares,
/// and throws on anything else.
const CODECS: &str = r#"
const strict = (typeSymbol, parse, more) => ({ mode: 'strict', typeSymbol, create: () => ({ parse }), ...more });
const text = strict('demo#Text', (value) => { if (typeof value !== 'string') throw new TypeError('not a string'); return value; });
const count = strict('demo#Count', (value) => { if (!Number.isInteger(value)) throw new TypeError('not a whole number'); return value; });
const card = strict('demo#Card', ({ title, size = 1 }) => ({ title, size }));
const any = strict('demo#Any', (value) => value);
const json = (name, codec, more) => ({ name, wire: name, source: 'json', codec, ...more });
const invocation = (method, parameters, more) => ({
  id: `demo#board/${method}`, service: 'boardService', namespace: 'board', method,
  invocation: { kind: 'direct' }, parameters, result: any, ...more,
});
const model = { services: [], events: [], objects: [] };
const define = (name, invocations, more) => ({ package: name, face: 'host', schemas: [], model, invocations, ...more });
"#;

const BOARD: &str = r#"
class Board {
  constructor(ctx) {
    this.ctx = ctx;
    this.typertRemote = { service: this, serviceKey: 'boardService', namespace: 'board' };
    ctx.provide('boardService', this);
  }
  insert(title, card, note, signal) { return { title, card, note, signal: signal instanceof AbortSignal }; }
  open(item) { return item; }
  async *watch(from) {
    globalThis.watching = (globalThis.watching ?? 0) + 1;
    try {
      yield from;
      yield undefined;
      for await (const item of this.ctx.invocation.uplink()) yield { item, window: this.ctx.invocation.uplinkWindow };
      if (from !== 'finite') await new Promise((resolve) => this.ctx.invocation.signal.addEventListener('abort', resolve));
    } finally { globalThis.watching -= 1; }
  }
  bytes() { return { files: [new Uint8Array([1, 2]), 'x'], at: new Date(0) }; }
  nothing() {}
  odd() { return 1n; }
  async wait(signal) { globalThis.waiting = true; await new Promise((resolve) => signal.addEventListener('abort', resolve)); globalThis.waiting = signal.reason.message; }
  peer() { return this.ctx.invocation.peer; }
}
"#;

const STRICT: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['typert', 'typertGateway', 'connection'];
const refused = async (work) => {
  try { await work(); } catch ({ code, field, message }) { return [code, field, message.replace(/^typert gateway: board\/\w+: /, '')]; }
  assert.fail('the call must be refused');
};
export async function apply(ctx) {
  new Board(ctx);
  const { typert } = ctx;
  const peer = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const guest = ctx.connection.createPeer({ principal: { kind: 'device', id: 'd' } });
  const call = (method, args = {}, more = {}) => ctx.typertGateway.invoke({ namespace: 'board', method, args, peer, ...more });

  const item = { name: 'item', wire: 'itemId', source: 'lookup', lookup: 'boardItem', codec: text };
  const contribution = define('demo', [
    invocation('add', [json('title', text), json('card', card), json('note', text, { acceptsUndefined: true })],
      { implementation: 'insert', cancellation: { parameter: 'signal' } }),
    invocation('open', [item]),
  ]);
  const withdraw = typert.register(contribution);

  // Named arguments, checked and shaped by their codecs.
  assert.deepEqual(await call('add', { card: { title: 'c', extra: 1 }, title: 't' }),
    { title: 't', card: { title: 'c', size: 1 }, note: undefined, signal: true });
  assert.deepEqual(await refused(() => call('add', { title: 4, card: {} })), ['gateway/input-invalid', 'title', 'wire field "title" failed boundary validation']);
  assert.deepEqual(await refused(() => call('add', { title: 't' })),
    ['gateway/arguments-invalid', undefined, 'args fields do not match the descriptor: missing "card"']);
  assert.deepEqual(await refused(() => call('add', { title: 't', card: {}, signal: 1 })),
    ['gateway/arguments-invalid', undefined, 'args fields do not match the descriptor: unexpected "signal"']);
  assert.equal((await refused(() => call('add', { title: 't', card: { title: 'c' } }, { peer: guest })))[0], 'remote-access/denied');

  // A lookup of the plugin's own.
  assert.deepEqual(await refused(() => call('open', { itemId: 'a' })), ['gateway/lookup-unavailable', 'itemId', 'lookup provider "boardItem" is unavailable']);
  const provider = { parameter: 'item', wire: 'itemId', hostTypeSymbol: 'demo#Item', wireTypeSymbol: 'demo#Text' };
  const items = { a: { id: 'a', open: true }, broken: () => { throw new Error('unreadable'); } };
  const drop = typert.lookups.register('boardItem', { ...provider, resolve(id) { const found = items[id]; return typeof found === 'function' ? found() : found; } });
  assert.deepEqual(await call('open', { itemId: 'a' }), items.a);
  assert.deepEqual(await refused(() => call('open', { itemId: 'b' })),
    ['gateway/lookup-not-found', 'itemId', 'lookup provider "boardItem" did not resolve the requested identity']);
  assert.deepEqual(await refused(() => call('open', { itemId: 'broken' })), ['gateway/lookup-failed', 'itemId', 'lookup provider "boardItem" failed']);
  drop();
  typert.lookups.register('boardItem', { ...provider, resolve: () => 1 });

  // Withdrawn is not the same as never defined.
  await withdraw();
  assert.deepEqual(await refused(() => call('add', { title: 't', card: {} })),
    ['gateway/definition-unavailable', undefined, 'its strict definition was withdrawn and SRC fallback is forbidden']);
  typert.register(contribution);
  assert.equal(await call('open', { itemId: 'a' }), 1);

  // The same for the service a strict definition names.
  typert.register(define('astray', [invocation('lost', [], { service: 'absentService', namespace: 'astray', id: 'astray' })]));
  await assert.rejects(ctx.typertGateway.invoke({ namespace: 'astray', method: 'lost', args: {}, peer }), { code: 'gateway/service-unavailable' });
  typert.register(define('unbound', [invocation('add', [], { namespace: 'elsewhere', id: 'elsewhere' })]));
  await assert.rejects(ctx.typertGateway.invoke({ namespace: 'elsewhere', method: 'add', args: {}, peer }), { code: 'gateway/binding-invalid' });
  // Items of a declared uplink pass its codec.
  typert.register(define('uplinks', [invocation('watch', [json('from', text)], { mode: 'stream', uplink: { codec: count } })]));
  const read = [];
  const stream = await ctx.typertGateway.wireStream.open('board/watch', { args: { from: 'finite' } },
    (async function* () { yield 1; yield 'two'; })(), peer, new AbortController().signal);
  const failure = await (async () => { for await (const value of stream) read.push(value); })().catch((error) => error);
  assert.deepEqual([read, failure.code, failure.field], [['finite', undefined, { item: 1, window: undefined }], 'gateway/input-invalid', 'uplink']);
  globalThis.definitionsChecked = true;
}
"#;

/// One probe with the double, and the same with the original's packages.
macro_rules! with_registry {
    ($($name:ident, $original:ident: $probe:ident;)*) => {$(
        #[tokio::test]
        async fn $name() {
            isolated(concat!("typert_definitions::", stringify!($name)), async {
                let mut f = Fixture::new();
                f.registry(None).await;
                $probe(f).await;
            })
            .await;
        }

        #[tokio::test]
        #[ignore = "needs an explicit trusted DSH_RC4_STAGE"]
        async fn $original() {
            isolated_stage(concat!("typert_definitions::", stringify!($original)), async {
                let mut f = Fixture::new();
                f.registry(Some(std::env::var_os("DSH_RC4_STAGE").unwrap().into())).await;
                $probe(f).await;
            })
            .await;
        }
    )*};
}

with_registry! {
    strict_definitions_decide_a_plugins_remote_calls, original_strict_definitions: strict_definitions;
    a_packages_definitions_follow_its_row, original_package_definitions: package_definitions;
    a_bad_manifest_costs_the_plugin_its_definitions_only, original_bad_manifest: bad_manifest;
    a_plugin_adds_remote_methods_to_a_service_it_did_not_make, original_added_methods: added_methods;
}

async fn strict_definitions(f: Fixture) {
    let plugin = f.activate("strict.mjs", &format!("{CODECS}{BOARD}{STRICT}")).await;
    let checked = f.bridge.eval_expression("globalThis.definitionsChecked", &f.scope).await.unwrap();
    assert_eq!(checked.into_json(), json!(true));
    assert_eq!(f.bridge.plugin_endpoint("board/add"), Some(PluginEndpoint::Live));
    f.dispose(&plugin).await;
    f.settled("board/add", Some(PluginEndpoint::Withdrawn)).await;
    assert_eq!(f.bridge.plugin_endpoint("board/none"), None);
}

fn write(path: &std::path::Path, source: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}

impl Fixture {
    /// The rows of the profile that make `ctx.typert` and fill it.
    async fn registry(&mut self, original: Option<std::path::PathBuf>) {
        self.scope.service_names.extend(["typertGateway".into(), "connection".into(), "loader".into()]);
        self.scope.services.insert("profileContext".into(), json!({ "dir": self.dir.path() }));
        self.scope.services.insert("loader".into(), json!({ "entries": [{ "id": "registry", "name": "registry", "inject": [] }] }));
        let rows = match original {
            Some(stage) => ["registry", "loader"].map(|name| {
                JsPluginSpec::new(name, format!("@deepseek-ai/dsh-typert-{name}")).with_base_url(stage.join("profile.mjs").to_string_lossy())
            }),
            None => [("registry", include_str!("typert_definitions/registry.mjs")), ("loader", include_str!("typert_definitions/loader.mjs"))].map(|(name, source)| {
                let path = self.dir.path().join(format!("{name}.mjs"));
                fs::write(&path, source).unwrap();
                JsPluginSpec::new(name, path.to_string_lossy())
            }),
        };
        for row in rows {
            self.bridge.activate_plugin(&row, &self.scope).await.unwrap_or_else(|error| panic!("{}: {error}", row.id));
            self.scope.service_names.push("typert".into());
        }
    }

    /// The registry's loader works beside the rows, so its effect takes a moment.
    async fn settled(&self, endpoint: &str, state: Option<PluginEndpoint>) {
        for _ in 0..200 {
            if self.bridge.plugin_endpoint(endpoint) == state {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{endpoint} stays {:?}", self.bridge.plugin_endpoint(endpoint));
    }

    /// A package beside the profile, started as the row that names it.
    async fn package(&mut self, name: &str, files: &[(&str, &str)]) -> JsActivation {
        let root = self.dir.path().join("node_modules").join(name);
        for (file, source) in files {
            write(&root.join(file), source);
        }
        self.row(name).await
    }

    async fn row(&mut self, name: &str) -> JsActivation {
        let rows = self.scope.services.entry("loader".to_owned()).or_insert_with(|| json!({ "entries": [] }));
        rows["entries"].as_array_mut().unwrap().push(json!({ "id": name, "name": name, "inject": [] }));
        let spec = JsPluginSpec::new(name, name).with_base_url(self.dir.path().join("profile.mjs").to_string_lossy());
        self.bridge.activate_plugin(&spec, &self.scope).await.unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// What the Host sends once a reload of the profile is done.
    async fn profile(&self, rows: &[(&str, bool)]) {
        self.bridge.push_event("loader/entries", json!({ "entries": host_rows(rows), "reloaded": true })).await;
    }

    async fn page(&self, page: &str, more: Value) -> PageReply {
        let mut params = json!({ "page": page, "callId": page });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.bridge.page_remote(params, None).await.unwrap()
    }
}

fn package_json(name: &str, face: Value) -> String {
    let mut exports = json!({ ".": "./index.mjs", "./package.json": "./package.json" });
    if !face.is_null() {
        exports["./typert"] = face;
    }
    json!({ "name": name, "version": "1.0.0", "exports": exports }).to_string()
}

async fn package_definitions(mut f: Fixture) {
    let board = format!("{BOARD}export function apply(ctx) {{ new Board(ctx); }}");
    let face = format!("{CODECS}export const TYPERT = define('demo-board', [invocation('insert', [json('title', text)])]);");
    let manifest = package_json("demo-board", json!({ "types": "./t.d.ts", "default": "./typert.mjs" }));
    let files = [("package.json", manifest.as_str()), ("index.mjs", board.as_str()), ("typert.mjs", face.as_str())];
    let first = f.package("demo-board", &files).await;
    f.settled("board/insert", Some(PluginEndpoint::Live)).await;
    let insert = async |f: &Fixture, args: &str| f.page("call", json!({ "endpoint": "board/insert", "args": args })).await;
    assert_eq!(insert(&f, r#"{"title":"t"}"#).await.json.as_deref(), Some(r#"{"title":"t","signal":false}"#));
    assert_eq!(insert(&f, r#"{"title":2}"#).await.error.unwrap().code, "gateway/input-invalid");

    // The definition outlives a reload of the row, as in the original.
    f.dispose(&first.activation_id).await;
    assert_eq!(insert(&f, r#"{"title":"t"}"#).await.error.unwrap().code, "gateway/service-unavailable");
    let second = f.row("demo-board").await;
    assert_eq!(insert(&f, r#"{"title":2}"#).await.error.unwrap().code, "gateway/input-invalid");

    // A worker that slept has it again before the first call is answered.
    f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
    assert_eq!(f.bridge.plugin_endpoint("board/insert"), Some(PluginEndpoint::Live));
    assert_eq!(insert(&f, r#"{"title":2}"#).await.error.unwrap().code, "gateway/input-invalid");
    assert!(insert(&f, r#"{"title":"t"}"#).await.error.is_none());

    // Switched off in the profile it goes, and comes back with the row.
    f.dispose(&second.activation_id).await;
    f.profile(&[("demo-board", false)]).await;
    f.settled("board/insert", Some(PluginEndpoint::Withdrawn)).await;
    f.profile(&[("demo-board", true)]).await;
    let third = f.row("demo-board").await;
    f.settled("board/insert", Some(PluginEndpoint::Live)).await;
    assert!(insert(&f, r#"{"title":"t"}"#).await.error.is_none());

    // A plugin that is stopped while the worker sleeps leaves nothing behind.
    f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
    f.dispose(&third.activation_id).await;
    assert!(f.bridge.is_suspended());
    assert_eq!(f.bridge.plugin_endpoint("board/insert"), Some(PluginEndpoint::Withdrawn));
}

fn host_rows(rows: &[(&str, bool)]) -> Value {
    let row = |(name, on): &(&str, bool)| {
        let state = if *on { "active" } else { "none" };
        json!({ "id": name, "patchId": name, "name": name, "disabled": !on, "inject": [], "fiberState": state })
    };
    rows.iter().map(row).collect()
}

/// The Host's list of the rows, as a restarted worker reads it.
struct HostRows(std::sync::Mutex<Value>);

#[async_trait]
impl JsHostServiceHandler for HostRows {
    async fn call(&self, service: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(match service {
            "loader/entryConfigs" => Some(json!({})),
            "loader/entries" => Some(self.0.lock().unwrap().clone()),
            _ => None,
        })
    }
}

async fn bad_manifest(mut f: Fixture) {
    let rows = Arc::new(HostRows(Value::Null.into()));
    f.bridge.add_host_service_handler(rows.clone());
    let plugin = format!("{BOARD}export function apply(ctx) {{ new Board(ctx); }}");
    let face = format!("{CODECS}export const TYPERT = define('someone-else', [invocation('insert', [])]);");
    let manifest = package_json("demo-board", json!("./typert.mjs"));
    f.package("demo-board", &[("package.json", &manifest), ("index.mjs", &plugin), ("typert.mjs", &face)]).await;
    f.activate("other.mjs", "export function apply() { globalThis.started = true; }").await;
    let started = async |f: &Fixture| f.bridge.eval_expression("globalThis.started", &f.scope).await.unwrap().into_json();
    assert_eq!(started(&f).await, json!(true));
    assert_eq!(f.bridge.plugin_endpoint("board/insert"), None);
    // It must not keep the plugins from coming back either.
    *rows.0.lock().unwrap() = host_rows(&[("registry", true), ("loader", true), ("demo-board", true)]);
    f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
    f.bridge.eval_expression("1", &f.scope).await.unwrap();
    assert_eq!(started(&f).await, json!(true));
}

/// The page's calls, in the worker: results, bytes, streams and stop signals.
#[tokio::test]
async fn the_page_calls_a_plugins_methods_and_streams() {
    isolated("typert_definitions::the_page_calls_a_plugins_methods_and_streams", async {
        let mut f = Fixture::new();
        f.scope.service_names.extend(["typertGateway".into(), "connection".into()]);
        // Known by their markers alone.
        let markers = r#"
Object.defineProperty(Board.prototype, '@deepseek-ai/dsh-typert-protocol/remote-methods', { value: { version: 1, methods: [
  { method: 'bytes' }, { method: 'nothing' }, { method: 'odd' }, { method: 'wait' }, { method: 'peer' }, { method: 'watch', mode: 'stream' },
].map((marker) => ({ invocation: { kind: 'direct' }, ...marker })) } });
export function apply(ctx) { new Board(ctx); }
"#;
        f.activate("board.mjs", &format!("{BOARD}{markers}")).await;
        assert_eq!(f.bridge.plugin_endpoint("board/bytes"), Some(PluginEndpoint::Live));
        assert_eq!(f.bridge.plugin_endpoint("board/insert"), None);
        let global = async |f: &Fixture, name: &str| f.bridge.eval_expression(&format!("globalThis.{name} ?? null"), &f.scope).await.unwrap().into_json();

        let bytes = f.page("call", json!({ "endpoint": "board/bytes", "args": "{}" })).await;
        assert_eq!(bytes.json.as_deref(), Some(r#"{"files":[null,"x"],"at":"1970-01-01T00:00:00.000Z"}"#));
        assert_eq!((bytes.attachments[0].path.clone(), bytes.attachments[0].data.as_str()), (vec![json!("files"), json!(0)], "AQI="));
        let nothing = f.page("call", json!({ "endpoint": "board/nothing", "args": "{}" })).await;
        assert!(nothing.json.is_none() && nothing.error.is_none());
        let odd = f.page("call", json!({ "endpoint": "board/odd", "args": "{}" })).await.error.unwrap();
        assert_eq!((odd.code.as_str(), odd.message.contains("BigInt")), ("gateway/internal", true));
        let mode = f.page("call", json!({ "endpoint": "board/watch", "args": "{}" })).await.error.unwrap();
        assert_eq!(mode.code, "gateway/signature-invalid");
        let gone = f.page("call", json!({ "endpoint": "board/none", "args": "{}" })).await.error.unwrap();
        assert_eq!(gone.code, "gateway/invocation-unavailable");

        // The caller goes away.
        let stop = async {
            while global(&f, "waiting").await != json!(true) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            f.bridge.abort_invocation("call", Some("left".to_owned())).await.unwrap();
        };
        let (_, ()) = tokio::join!(f.page("call", json!({ "endpoint": "board/wait", "args": "{}" })), stop);
        assert_eq!(global(&f, "waiting").await, json!("left"));

        // A stream with items both ways, which pins the worker until it is closed.
        let window = json!({ "maxBytes": 9, "frameOverheadBytes": 1 });
        let open = json!({ "endpoint": "board/watch", "args": r#"{"from":"s"}"#, "uplinkWindow": window.clone() });
        let id = f.page("open", open).await.stream_id.unwrap();
        let on = |more: Value| { let mut params = more; params["streamId"] = json!(id); params };
        assert_eq!(f.page("next", on(json!({}))).await.json.as_deref(), Some(r#""s""#));
        let absent = f.page("next", on(json!({}))).await;
        assert!(absent.json.is_none() && !absent.done);
        let (sent, item) = tokio::join!(f.page("push", on(json!({ "item": "[4]" }))), f.page("next", on(json!({}))));
        assert!(!sent.done);
        let item: Value = dsh_prelude::serde_json::from_str(&item.json.unwrap()).unwrap();
        assert_eq!(item, json!({ "item": [4], "window": window }));
        let reason = f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap_err();
        assert!(reason.contains("Remote stream"), "{reason}");
        let (parked, _) = tokio::join!(f.page("next", on(json!({}))), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            f.page("close", on(json!({}))).await
        });
        assert!(parked.done || parked.error.is_some_and(|error| error.code == "gateway/cancelled"));
        assert_eq!(global(&f, "watching").await, json!(0));
        assert!(f.page("push", on(json!({ "item": "1" }))).await.done);

        // Asleep, the Host still knows what exists; a call restarts the plugin.
        f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
        assert!(f.bridge.is_suspended());
        assert_eq!(f.bridge.plugin_endpoint("board/bytes"), Some(PluginEndpoint::Live));
        assert_eq!(f.bridge.plugin_endpoint("board/none"), None);
        assert!(f.bridge.is_suspended());
        let woken = f.page("call", json!({ "endpoint": "board/bytes", "args": "{}" })).await;
        assert!(woken.error.is_none() && !f.bridge.is_suspended());
        assert_eq!(f.bridge.plugin_endpoint("board/bytes"), Some(PluginEndpoint::Live));
        // An operation on a stream of the run before it reaches no other stream.
        let stale = f.bridge.page_remote(on(json!({ "page": "next" })), Some(0)).await;
        assert!(stale.is_err());
    })
    .await;
}

/// Published plugins put methods on a service another row provides, bind it
/// and mark it themselves, and register the definitions by hand.
async fn added_methods(f: Fixture) {
    let shelf = f.activate("shelf.mjs", r#"
class Shelf {
  constructor(ctx) { this.ctx = ctx; this.name = 'shelf'; ctx.provide('shelf', this); }
  list() { return ['kept']; }
}
export function apply(ctx) { new Shelf(ctx); }
"#).await;
    assert_eq!(f.bridge.plugin_endpoint("shelf/purge"), None);
    let extension = f.activate("extension.mjs", &format!("{CODECS}{}", r#"
export const inject = ['shelf', 'typert'];
const markers = '@deepseek-ai/dsh-typert-protocol/remote-methods';
export function apply(ctx) {
  const { shelf } = ctx;
  const raw = Reflect.get(shelf, Symbol.for('cordis.original')) ?? shelf;
  if (raw.typertRemote !== undefined) throw new Error('bound already');
  raw.typertRemote = { service: raw, serviceKey: raw.name, namespace: raw.name };
  shelf.purge = async function (ids, signal) { return { ids, left: this.list(), same: this.typertRemote.service.name, stop: signal instanceof AbortSignal }; };
  Object.defineProperty(Object.getPrototypeOf(raw), markers, { configurable: true,
    value: { version: 1, methods: ['purge', 'count'].map((method) => ({ method, invocation: { kind: 'direct' } })) } });
  Object.getPrototypeOf(raw).count = function () { return this.list().length; };
  ctx.get('typert').register(define('extension', [
    invocation('purge', [json('ids', any)], { id: 'e#purge', service: 'shelf', namespace: 'shelf', cancellation: { parameter: 'signal' } }),
  ]));
  ctx.effect(() => () => {
    delete raw.typertRemote; delete shelf.purge; delete Object.getPrototypeOf(raw)[markers];
  });
}
"#)).await;
    let purged = f.page("call", json!({ "endpoint": "shelf/purge", "args": r#"{"ids":["a"]}"# })).await;
    assert_eq!(purged.json.as_deref(), Some(r#"{"ids":["a"],"left":["kept"],"same":"shelf","stop":true}"#), "{:?}", purged.error);
    let counted = f.page("call", json!({ "endpoint": "shelf/count", "args": "{}" })).await;
    assert_eq!(counted.json.as_deref(), Some("1"), "{:?}", counted.error);
    f.dispose(&extension).await;
    f.settled("shelf/purge", Some(PluginEndpoint::Withdrawn)).await;
    f.settled("shelf/count", None).await;
    f.dispose(&shelf).await;
}
