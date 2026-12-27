//! A plugin's own Remote methods, asked by the window's page: the desktop
//! Host over HTTP and its stream socket, the real dispatcher, a real worker.

use super::*;
use dsh_api_gateway::units::u001::types::{Interactions, Principal, PrincipalKind};
use dsh_boot_app_boot::units::u093a::remote_service_bridge::{
    RemoteServiceBridge, RemoteServiceBridgeProvider,
};
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge, PluginEndpoint};
use futures::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

// Doubles of the original's two rows that make and fill `ctx.typert`.
const REGISTRY: &str = include_str!("../../../../../crates/cordis/src/js_bridge/node_worker/tests/service_probes/typert_definitions/registry.mjs");
const LOADER: &str = include_str!("../../../../../crates/cordis/src/js_bridge/node_worker/tests/service_probes/typert_definitions/loader.mjs");

/// The generated face of the package, written as the original's generator does.
const FACE: &str = r#"
const strict = (typeSymbol, parse) => ({ mode: 'strict', typeSymbol, create: () => ({ parse }) });
const text = strict('board#Text', (value) => { if (typeof value !== 'string') throw new TypeError('not a string'); return value; });
const size = strict('board#Size', (value) => { if (value === undefined || Number.isInteger(value)) return value; throw new TypeError('no size'); });
const card = strict('board#Card', ({ title, size = 1 }) => ({ title, size }));
const any = strict('board#Any', (value) => value);
const file = { ...any, encode: ({ name, data }, writeBytes) => ({ name, data: writeBytes(data, ['data']) }) };
const json = (name, codec, more) => ({ name, wire: name, source: 'json', codec, ...more });
const method = (name, parameters = [], more = {}) => ({
  id: `demo-board#${name}`, service: 'demoBoard', namespace: 'board', method: name,
  invocation: { kind: 'direct' }, parameters, result: any, ...more,
});
export const TYPERT = {
  package: 'demo-board', face: 'host', schemas: [], model: { services: [], events: [], objects: [] },
  invocations: [
    method('insert', [json('title', text), json('card', card), json('size', size, { acceptsUndefined: true })]),
    method('open', [{ name: 'item', wire: 'itemId', source: 'lookup', lookup: 'boardItem', codec: text }]),
    method('bytes', [], { result: file }), method('fail'), method('approve'),
    method('wait', [], { cancellation: { parameter: 'signal' } }),
    method('state'),
    method('watch', [json('from', text)], { mode: 'stream', uplink: { codec: any } }),
  ],
};
"#;

const PLUGIN: &str = r#"
export const inject = ['typert', 'typertGateway'];
const state = { open: 0, waiting: 0 };
class Board {
  constructor(ctx) {
    this.ctx = ctx;
    this.typertRemote = { service: this, serviceKey: 'demoBoard', namespace: 'board' };
    ctx.provide('demoBoard', this);
  }
  insert(title, card, size) { return { title, card, size: size ?? 'absent', owner: this.ctx.invocation.peer.principal.kind }; }
  open(item) { return item; }
  bytes() { return { name: 'a.bin', data: new Uint8Array([0, 255, 13, 10]) }; }
  fail() { throw Object.assign(new Error('the board is full'), { isDSHRemoteError: true, code: 'board/full', details: { limit: 3 } }); }
  async approve() {
    const args = { clientId: 'x', eventId: 'y', outcome: { kind: 'result', value: { allowed: true } } };
    return this.ctx.typertGateway.invoke({ namespace: '$events', method: 'result', args, peer: this.ctx.invocation.peer })
      .then(() => 'answered', (error) => error.code);
  }
  async wait(signal) {
    state.waiting += 1;
    await new Promise((resolve) => signal.addEventListener('abort', resolve));
    state.waiting -= 1;
  }
  state() { return state; }
  async *watch(from) {
    state.open += 1;
    try {
      yield { from };
      for await (const item of this.ctx.invocation.uplink()) yield { item };
      yield 'ended';
      await new Promise((resolve) => this.ctx.invocation.signal.addEventListener('abort', resolve));
    } finally { state.open -= 1; }
  }
}
// Names a method the app has as well, and one it lacks. Markers only.
class Credentials {
  constructor(ctx) {
    this.typertRemote = { service: this, serviceKey: 'demoCredentials', namespace: 'credentials' };
    ctx.provide('demoCredentials', this);
  }
  describe() { return 'the plugin answered'; }
  shout(word) { return word.toUpperCase(); }
}
Object.defineProperty(Credentials.prototype, '@deepseek-ai/dsh-typert-protocol/remote-methods', { value: {
  version: 1, methods: ['describe', 'shout'].map((method) => ({ method, invocation: { kind: 'direct' } })),
} });
export function apply(ctx) {
  new Board(ctx);
  new Credentials(ctx);
  ctx.typert.lookups.register('boardItem', {
    parameter: 'item', wire: 'itemId', hostTypeSymbol: 'board#Item', wireTypeSymbol: 'board#Text',
    resolve: (id) => id === 'a' ? { id, from: 'the lookup' } : undefined,
  });
}
"#;

async fn post(state: &Arc<HostState>, endpoint: &str, args: Value) -> (StatusCode, String, Vec<u8>) {
    let body = json!({ "type": "client-request", "rpcId": "r", "method": endpoint, "payload": { "args": args } });
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/{endpoint}"))
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = dsh_host::router(state.clone()).call(request).await.unwrap();
    let media = response.headers()[header::CONTENT_TYPE].to_str().unwrap().to_owned();
    (response.status(), media, to_bytes(response.into_body(), 64 * 1024).await.unwrap().to_vec())
}

async fn eventually(what: &str, mut reached: impl AsyncFnMut() -> bool) {
    for _ in 0..400 {
        if reached().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn the_page_reaches_the_remote_methods_of_plugins() {
    let root = tempfile::tempdir().unwrap();
    let package = root.path().join("node_modules/demo-board");
    std::fs::create_dir_all(&package).unwrap();
    let manifest = json!({ "name": "demo-board", "exports": { ".": "./index.mjs", "./typert": { "default": "./typert.mjs" } } });
    for (file, text) in [("package.json", manifest.to_string()), ("index.mjs", PLUGIN.into()), ("typert.mjs", FACE.into())] {
        std::fs::write(package.join(file), text).unwrap();
    }

    let bridge = Arc::new(NodeJsBridge::default());
    let service = Arc::new(RemoteServiceBridge::default());
    let mut runtime = dsh_cordis::Runtime::new();
    let provider = RemoteServiceBridgeProvider { bridge: bridge.clone(), service: service.clone() };
    runtime.mount(&provider).await.unwrap();
    let mut router = RpcRouter::new(Arc::new(Admit));
    let gateway = install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
        .await
        .expect("desktop remote composition installs");
    assert!(service.install_gateway(gateway.clone()));
    let state = Arc::new(HostState::new(router.with_gateway(gateway.clone())));
    let missing = async |endpoint: &str| {
        let (status, _, body) = post(&state, endpoint, json!({})).await;
        status == StatusCode::NOT_FOUND && body == b"not found"
    };
    assert!(missing("board/insert").await);
    assert_eq!(bridge.worker_generation(), 0, "an unknown endpoint starts no worker");

    let rows = json!([{ "id": "registry", "name": "registry", "inject": [] }, { "id": "board", "name": "demo-board", "inject": [] }]);
    let scope = EvalScope {
        service_names: ["typert", "typertGateway", "loader"].map(str::to_owned).into(),
        services: [
            ("loader".to_owned(), json!({ "entries": rows })),
            ("profileContext".to_owned(), json!({ "dir": root.path() })),
        ]
        .into(),
        ..EvalScope::default()
    };
    for (row, source) in [("registry", REGISTRY), ("loader", LOADER)] {
        let path = root.path().join(format!("{row}.mjs"));
        std::fs::write(&path, source).unwrap();
        bridge.activate_plugin(&JsPluginSpec::new(row, path.to_string_lossy()), &scope).await.unwrap();
    }
    let spec = JsPluginSpec::new("board", "demo-board").with_base_url(root.path().join("profile.mjs").to_string_lossy());
    let first = bridge.activate_plugin(&spec, &scope).await.unwrap();
    assert!(first.logs.is_empty(), "{:?}", first.logs);
    let state_of = |endpoint: &str| bridge.plugin_endpoint(endpoint);
    eventually("the package's definitions are read", async || state_of("board/insert").is_some()).await;

    let value = async |endpoint: &str, args: Value| {
        let reply = unary(state.clone(), endpoint, args).await;
        assert_eq!(reply["result"]["ok"], true, "{endpoint}: {reply}");
        reply["result"]["value"].clone()
    };
    let refused = async |endpoint: &str, args: Value| {
        let reply = unary(state.clone(), endpoint, args).await;
        assert_eq!(reply["result"]["ok"], false, "{endpoint}: {reply}");
        reply["result"]["error"].clone()
    };

    // Named arguments, checked and filled in by the definition.
    assert_eq!(
        value("board/insert", json!({ "card": { "title": "c", "more": 1 }, "title": "t" })).await,
        json!({ "title": "t", "card": { "title": "c", "size": 1 }, "size": "absent", "owner": "owner" }),
    );
    let bad = refused("board/insert", json!({ "title": 1, "card": {} })).await;
    assert_eq!(bad["code"], "gateway/input-invalid");
    assert_eq!(bad["details"], json!({ "endpoint": "board/insert", "field": "title" }));
    assert_eq!(refused("board/insert", json!({ "title": "t" })).await["code"], "gateway/arguments-invalid");
    assert_eq!(value("board/open", json!({ "itemId": "a" })).await, json!({ "id": "a", "from": "the lookup" }));
    assert_eq!(refused("board/open", json!({ "itemId": "b" })).await["code"], "gateway/lookup-not-found");
    assert_eq!(
        refused("board/fail", json!({})).await,
        json!({ "code": "board/full", "message": "the board is full", "details": { "limit": 3 } }),
    );
    assert_eq!(refused("board/watch", json!({ "from": "x" })).await["code"], "gateway/signature-invalid");
    // A stream of the app asked for as a plain request, too.
    assert_eq!(refused("session/control", json!({})).await["code"], "gateway/signature-invalid");
    let (status, media, body) = post(&state, "board/bytes", json!({})).await;
    assert!(status == StatusCode::OK && media.starts_with("multipart/form-data; boundary="), "{media}");
    assert!(body.windows(8).any(|part| part == b"\r\n\r\n\0\xff\r\n"), "{}", String::from_utf8_lossy(&body));

    // The app's own method answers for a name both have; approvals stay the person's.
    assert_eq!(value("credentials/describe", json!({ "refs": [] })).await, json!({}));
    assert_eq!(value("credentials/shout", json!({ "word": "loud" })).await, json!("LOUD"));
    assert_eq!(value("board/approve", json!({})).await, json!("gateway/invocation-unavailable"));

    // A page that goes away stops the method it asked for.
    let asking = tokio::spawn({ let state = state.clone(); async move { post(&state, "board/wait", json!({})).await } });
    eventually("the method runs", async || value("board/state", json!({})).await["waiting"] == 1).await;
    asking.abort();
    eventually("the method stops", async || value("board/state", json!({})).await["waiting"] == 0).await;

    // Streams of the page's socket.
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(dsh_host::serve_until(dsh_host::HostOptions::desktop(), state.clone(), async move {
        let _ = stopped.await;
    }));
    let address = state.lifecycle().ready().await.expect("host listens");
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{address}/api/remote.mux")).await.unwrap();
    macro_rules! send {
        ($frame:tt) => { socket.send(Message::Text(json!($frame).to_string().into())).await.unwrap() };
    }
    macro_rules! frame {
        () => {
            loop {
                match tokio::time::timeout(Duration::from_secs(5), socket.next()).await.unwrap().unwrap().unwrap() {
                    Message::Text(text) => break serde_json::from_str::<Value>(&text).unwrap(),
                    Message::Ping(_) | Message::Pong(_) => {}
                    other => panic!("{other:?}"),
                }
            }
        };
    }
    send!({ "type": "open", "streamId": "one", "endpoint": "board/watch", "payload": { "args": { "from": "start" } } });
    assert_eq!(frame!(), json!({ "type": "item", "streamId": "one", "value": { "from": "start" } }));
    send!({ "type": "item", "streamId": "one", "value": [1] });
    assert_eq!(frame!()["value"], json!({ "item": [1] }));
    send!({ "type": "end", "streamId": "one" });
    assert_eq!(frame!()["value"], json!("ended"));
    let open = async || value("board/state", json!({})).await["open"].clone();
    assert_eq!(open().await, 1);
    assert!(bridge.suspend_if_idle(&|_| Ok(())).await.is_err(), "an open stream keeps the worker");
    send!({ "type": "cancel", "streamId": "one" });
    eventually("a cancelled stream is let go", async || open().await == 0).await;
    send!({ "type": "open", "streamId": "two", "endpoint": "board/watch", "payload": { "args": {} } });
    let failed = frame!();
    assert_eq!((&failed["type"], &failed["error"]["code"]), (&json!("error"), &json!("gateway/arguments-invalid")));
    send!({ "type": "open", "streamId": "three", "endpoint": "board/watch", "payload": { "args": { "from": "again" } } });
    assert_eq!(frame!()["value"], json!({ "from": "again" }));
    drop(socket);
    eventually("streams of a closed page are let go", async || open().await == 0).await;

    // Asleep, nothing but a real call starts the worker again.
    eventually("the worker sleeps", async || bridge.suspend_if_idle(&|_| Ok(())).await.is_ok()).await;
    assert!(missing("board/none").await && missing("credentials/none").await);
    let guest = PeerScope::with_id(
        "guest".to_owned(),
        Principal { kind: PrincipalKind::Guest, id: Some("d".to_owned()) },
        Interactions::None,
        CancelToken::new(),
    );
    let denied = gateway
        .invoke_carrier("board/state", &json!({ "args": {} }), guest, CancelToken::new())
        .await
        .unwrap_err();
    assert_eq!(denied.code, "remote-access/denied");
    assert!(bridge.is_suspended());
    assert_eq!(value("board/open", json!({ "itemId": "a" })).await["id"], "a");
    assert!(!bridge.is_suspended());

    // Stopped for a reload, a strict name says why; one known by markers is gone.
    bridge.dispose_plugin(&first.activation_id).await.unwrap();
    assert_eq!(refused("board/state", json!({})).await["code"], "gateway/service-unavailable");
    eventually("no markers are left", async || missing("credentials/shout").await).await;
    let again = bridge.activate_plugin(&spec, &scope).await.unwrap();
    assert_eq!(value("board/state", json!({})).await, json!({ "open": 0, "waiting": 0 }));
    eventually("the markers are back", async || state_of("credentials/shout").is_some()).await;
    assert_eq!(value("credentials/shout", json!({ "word": "back" })).await, json!("BACK"));

    // Switched off in the profile, its definitions go too.
    bridge.dispose_plugin(&again.activation_id).await.unwrap();
    let off = json!([{ "id": "board", "patchId": "board", "name": "demo-board", "disabled": true, "inject": [], "fiberState": "none" }]);
    bridge.push_event("loader/entries", json!({ "entries": off, "reloaded": true })).await;
    eventually("the definitions are withdrawn", async || state_of("board/state") == Some(PluginEndpoint::Withdrawn)).await;
    assert_eq!(refused("board/state", json!({})).await["code"], "gateway/definition-unavailable");

    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    bridge.shutdown().await.unwrap();
}
