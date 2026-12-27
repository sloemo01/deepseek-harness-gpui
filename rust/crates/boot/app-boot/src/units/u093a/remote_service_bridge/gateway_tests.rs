//! A real plugin in a real worker, calling methods of a real dispatcher.

use super::*;
use crate::units::u093a::connection_bridge::ConnectionBridgeHandler;
use dsh_api_gateway::units::u001::gateway::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteMethodHandler, TypertGatewayDispatcher,
};
use dsh_api_gateway::units::u001::host_events::{
    RemoteEventBroker, RemoteEventContinuation, TypertRemoteEventDispatch, TypertRemoteEventInvocation,
};
use dsh_api_gateway::units::u001::protocol::RemoteEventHostInfo;
use dsh_api_gateway::units::u001::types::{
    InvocationDescriptor, InvocationParameterDescriptor, InvocationParameterSource, InvocationReceiver,
    RemoteMethodMode, TypertCodec,
};
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, JsRemoteCall, JsRemoteReply, JsRemoteRequest};
use dsh_prelude::futures::stream::{self, BoxStream};
use std::sync::atomic::AtomicUsize;
use std::sync::Weak;
use std::time::Duration;

type Frames = BoxStream<'static, Result<Option<Value>, RemoteFailure>>;

struct Released(Arc<AtomicUsize>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

struct Demo {
    method: &'static str,
    released: Arc<AtomicUsize>,
    worker: Weak<NodeJsBridge>,
}

#[dsh_prelude::async_trait]
impl RemoteMethodHandler for Demo {
    async fn invoke(&self, args: Vec<Value>, call: Arc<GatewayInvocation>) -> Result<Value, RemoteFailure> {
        match self.method {
            "echo" => Ok(json!({ "value": args[0], "peer": call.peer.id, "owner": call.peer.principal.kind == PrincipalKind::Owner })),
            "missing" => {
                let details = json!({ "sessionId": "s" }).as_object().unwrap().clone();
                Err(RemoteFailure::with_details("session/not-found", "no such chat", details))
            }
            "crash" => Err(RemoteFailure::new("gateway/internal", "broken")),
            "wait" => {
                let _released = Released(self.released.clone());
                call.signal.wait().await;
                Err(RemoteFailure::new("gateway/internal", "stopped"))
            }
            // Back into the worker that is waiting for this answer.
            "worker" => {
                let call = JsRemoteCall {
                    service_key: "mine".into(),
                    namespace: "mine".into(),
                    method: "whoami".into(),
                    args: Vec::new(),
                    parameters: Vec::new(),
                    cancellation: false,
                    invocation_id: "demo".into(),
                };
                let worker = self.worker.upgrade().unwrap();
                match worker.invoke_remote(JsRemoteRequest::Call(call)).await.unwrap() {
                    JsRemoteReply::Ok { value } => Ok(value),
                    other => panic!("{other:?}"),
                }
            }
            _ => Ok(Value::Null),
        }
    }

    async fn invoke_binary(
        &self,
        args: Vec<Value>,
        call: Arc<GatewayInvocation>,
    ) -> Result<(Value, Vec<RpcAttachment>), RemoteFailure> {
        if self.method == "bytes" {
            let path = vec![PathSegment::Key("files".into()), PathSegment::Index(1)];
            return Ok((json!({ "files": ["a", null] }), vec![RpcAttachment { path, bytes: vec![7, 8].into() }]));
        }
        Ok((self.invoke(args, call).await?, Vec::new()))
    }

    async fn open_stream(&self, _: Vec<Value>, call: Arc<GatewayInvocation>) -> Result<Frames, RemoteFailure> {
        if self.method == "double" {
            let uplink = call.take_uplink()?;
            return Ok(stream::unfold(uplink, |mut uplink| async move {
                match uplink.next().await {
                    Ok(Some(item)) => {
                        let item = item.map(|value| json!(value.as_i64().unwrap() * 2));
                        Some((Ok(item), uplink))
                    }
                    Ok(None) => None,
                    Err(error) => Some((Err(error), uplink)),
                }
            })
            .boxed());
        }
        let held = Released(self.released.clone());
        let ticks = stream::iter([Ok(Some(json!(1))), Ok(None)]).chain(stream::pending());
        Ok(ticks.map(move |item| { let _ = &held; item }).boxed())
    }
}

fn descriptor(method: &str, parameters: &[&str], mode: Option<RemoteMethodMode>) -> InvocationDescriptor {
    InvocationDescriptor {
        id: format!("test:{method}"),
        service: "demo".into(),
        namespace: "demo".into(),
        method: method.into(),
        implementation: None,
        mode,
        invocation: InvocationReceiver::Direct,
        parameters: parameters
            .iter()
            .map(|name| InvocationParameterDescriptor {
                name: (*name).into(),
                wire: (*name).into(),
                source: InvocationParameterSource::Json,
                lookup: None,
                codec: TypertCodec::SrcJson,
                accepts_undefined: false,
            })
            .collect(),
        uplink: None,
        cancellation: true,
        result: match method {
            "nothing" => TypertCodec::Void,
            "maybe" => TypertCodec::ValueOrVoid,
            _ => TypertCodec::SrcJson,
        },
        scope: None,
    }
}

const PLUGIN: &str = r#"
import { writeFileSync, renameSync } from 'node:fs';
export const inject = ['typertGateway', 'connection'];
const settled = (work) => work.then((value) => ({ value }), ({ name, message, code, endpoint, field, details }) => ({ name, message, code, endpoint, field, details }));
class Mine {
  constructor(ctx) {
    this.ctx = ctx;
    this.typertRemote = { service: this, serviceKey: 'mine', namespace: 'mine' };
    ctx.provide('mine', this);
  }
  whoami() { return { kind: this.ctx.invocation?.peer.principal.kind ?? null }; }
}
Object.defineProperty(Mine.prototype, '@deepseek-ai/dsh-typert-protocol/remote-methods', {
  value: { version: 1, methods: [{ method: 'whoami', invocation: { kind: 'direct' } }] },
});
async function main(ctx) {
  const gateway = ctx.typertGateway, report = {};
  const peer = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const guest = ctx.connection.createPeer({ principal: { kind: 'device', id: 'd' } });
  const ask = (method, args = {}, more = {}) => ({ namespace: 'demo', method, args, peer, ...more });
  const call = (...request) => settled(gateway.invoke(ask(...request)));
  report.echo = await call('echo', { value: { a: [1, null] } });
  report.id = peer.id;
  const nothing = await call('nothing');
  report.nothing = 'value' in nothing && nothing.value === undefined;
  report.maybe = (await call('maybe')).value === undefined;
  const { value: { files } } = await call('bytes');
  report.bytes = files[1] instanceof Uint8Array && !Buffer.isBuffer(files[1]) && [files[0], ...files[1]];
  report.missing = await call('missing');
  report.crash = await call('crash');
  report.denied = await call('echo', { value: 1 }, { peer: guest });
  report.noPeer = await call('echo', { value: 1 }, { peer: undefined });
  report.arguments = await call('echo', { value: 1, other: 2 });
  report.shape = await call('echo', []);
  report.unknown = await call('unknown');
  report.withdrawn = await call('gone');
  report.mode = await call('ticks');
  report.streamMode = await settled(gateway.stream(ask('echo', { value: 1 })));
  const stop = new AbortController();
  setTimeout(() => stop.abort(), 20);
  report.aborted = await call('wait', {}, { signal: stop.signal });
  report.own = await settled(gateway.invoke({ namespace: 'mine', method: 'whoami', args: {}, peer }));
  report.reentry = await call('worker');

  const read = async (stream, count) => {
    const items = [];
    for (let index = 0; index < count; index += 1) items.push((await stream.next()).value ?? 'absent');
    return items;
  };
  const first = await gateway.stream(ask('ticks'));
  report.ticks = await read(first, 2);
  const parked = first.next();
  await first.return();
  report.returned = (await parked).done;
  const leave = new AbortController();
  const second = await gateway.wireStream.open('demo/ticks', { args: {} }, undefined, peer, leave.signal);
  await read(second, 2);
  const waiting = settled(second.next());
  leave.abort();
  report.streamAborted = await waiting;
  const visitor = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const third = await gateway.stream(ask('ticks', {}, { peer: visitor }));
  await read(third, 2);
  const cut = settled(third.next());
  void visitor.dispose();
  report.streamDisposed = (await cut).code;
  report.disposed = await call('echo', { value: 1 }, { peer: visitor });
  const doubled = [];
  const items = (async function* () { yield 1; yield undefined; yield 4; })();
  for await (const item of await gateway.wireStream.open('demo/double', { args: {} }, items, peer, new AbortController().signal)) doubled.push(item ?? 'absent');
  report.doubled = doubled;

  const events = await gateway.wireStream.open('$events', { args: {} }, undefined, peer, new AbortController().signal);
  report.ready = (await events.next()).value;
  report.live = gateway.hasLiveClient();
  report.pending = gateway.getPendingRemoteEvents();
  const event = events.next();
  report.published = await call('publish');
  report.event = (await event).value;
  await events.return();
  await gateway.stream(ask('ticks'));

  const target = new URL('./report.json', import.meta.url), draft = new URL('./report.tmp', import.meta.url);
  writeFileSync(draft, JSON.stringify(report)); renameSync(draft, target);
}
export function apply(ctx) {
  new Mine(ctx);
  // After activation, as a running plugin calls.
  setTimeout(() => main(ctx).catch((error) => writeFileSync(new URL('./report.json', import.meta.url), JSON.stringify({ crashed: error.stack }))), 50);
}
"#;

struct Publish(RemoteEventBroker);

#[dsh_prelude::async_trait]
impl RemoteMethodHandler for Publish {
    async fn invoke(&self, _: Vec<Value>, _: Arc<GatewayInvocation>) -> Result<Value, RemoteFailure> {
        self.0.publish_notification("demo/changed", vec![json!({ "n": 1 })]);
        Ok(json!(true))
    }
}

#[tokio::test]
async fn a_plugin_calls_the_hosts_remote_methods() {
    let bridge = Arc::new(NodeJsBridge::default());
    let runtime = dsh_cordis::Runtime::new();
    let released = Arc::new(AtomicUsize::new(0));
    let events = RemoteEventBroker::default();
    // One request already waits for the person.
    let (continuation, answer) = RemoteEventContinuation::channel();
    let pending = Mutex::new(Some(TypertRemoteEventInvocation {
        event: "approval/request".into(),
        request: Map::new(),
        agent_id: "chat".into(),
        signal: None,
        context_released: CancelToken::new(),
        continuation,
    }));
    let _source = events
        .register_remote_events(
            Arc::new(move |_| {
                let waiting = pending.lock().unwrap().take().map(|event| Ok(TypertRemoteEventDispatch::Invocation(event)));
                stream::iter(waiting).chain(stream::pending()).boxed()
            }),
            RemoteEventHostInfo { home: "/home".into() },
        )
        .unwrap();

    let mut dispatcher = TypertGatewayDispatcher::new();
    let ticks = Some(RemoteMethodMode::Stream);
    for (method, parameters, mode) in [
        ("echo", &["value"][..], None),
        ("nothing", &[], None),
        ("maybe", &[], None),
        ("bytes", &[], None),
        ("missing", &[], None),
        ("crash", &[], None),
        ("wait", &[], None),
        ("worker", &[], None),
        ("ticks", &[], ticks),
        ("double", &[], ticks),
    ] {
        let handler = Demo { method, released: released.clone(), worker: Arc::downgrade(&bridge) };
        dispatcher.register(RegisteredRemoteMethod {
            descriptor: descriptor(method, parameters, mode),
            resources: Vec::new(),
            handler: Arc::new(handler),
        });
    }
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: descriptor("publish", &[], None),
        resources: Vec::new(),
        handler: Arc::new(Publish(events.clone())),
    });
    dispatcher.withdraw(descriptor("gone", &[], None));

    let service = Arc::new(RemoteServiceBridge::default());
    service.install_gateway(Arc::new(TypertGatewayRuntime::new(dispatcher, events.clone())));
    bridge.add_host_service_handler(Arc::new(RemoteServiceBridgeHandler {
        services: runtime.weak_services(),
        bridge: service.clone(),
    }));
    bridge.add_host_service_handler(Arc::new(ConnectionBridgeHandler::new(runtime.weak_services(), &bridge)));
    let directory = tempfile::tempdir().unwrap();
    let plugin = directory.path().join("index.mjs");
    std::fs::write(&plugin, PLUGIN).unwrap();
    let scope = EvalScope {
        service_names: vec!["typertGateway".into(), "connection".into()],
        ..EvalScope::default()
    };
    let activation = bridge
        .activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope)
        .await
        .unwrap();
    let path = directory.path().join("report.json");
    let mut report = Value::Null;
    for _ in 0..1500 {
        if let Ok(text) = std::fs::read(&path) {
            report = serde_json::from_slice(&text).unwrap();
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(report.is_object() && report.get("crashed").is_none(), "{report}");

    let fault = |code: &str, endpoint: &str, message: &str| {
        json!({
            "name": "TypertGatewayError", "message": format!("typert gateway: {endpoint}: {message}"),
            "code": code, "endpoint": endpoint, "details": { "endpoint": endpoint },
        })
    };
    let expected = json!({
        "echo": { "value": { "value": { "a": [1, null] }, "peer": report["id"], "owner": true } },
        "nothing": true,
        "maybe": true,
        "bytes": ["a", 7, 8],
        "missing": { "name": "RemoteError", "message": "no such chat", "code": "session/not-found", "details": { "sessionId": "s" } },
        "crash": { "name": "Error", "message": "broken" },
        "denied": {
            "name": "RemoteError", "message": "remote access: demo/echo: access denied (no-allow)",
            "code": "remote-access/denied", "details": { "action": "demo/echo", "reason": "no-allow" },
        },
        "noPeer": { "name": "TypeError", "message": "Cannot read properties of undefined (reading 'signal')" },
        "arguments": fault("gateway/arguments-invalid", "demo/echo", "args fields do not match the descriptor: unexpected \"other\""),
        "shape": fault("gateway/arguments-invalid", "demo/echo", "args must be a plain object"),
        "unknown": fault("gateway/invocation-unavailable", "demo/unknown", "no active Remote method exports this endpoint"),
        "withdrawn": fault("gateway/definition-unavailable", "demo/gone", "its strict definition was withdrawn and SRC fallback is forbidden"),
        "mode": fault("gateway/signature-invalid", "demo/ticks", "stream Remote methods must be opened through the stream carrier"),
        "streamMode": fault("gateway/signature-invalid", "demo/echo", "unary Remote methods cannot be opened through the stream carrier"),
        "aborted": { "name": "RemoteError", "message": "Remote invocation \"demo/wait\" was aborted", "code": "gateway/cancelled", "details": {} },
        "own": { "value": { "kind": "owner" } },
        "reentry": { "value": { "kind": "owner" } },
        "ticks": [1, "absent"],
        "returned": true,
        "streamAborted": { "name": "RemoteError", "message": "Remote invocation \"demo/ticks\" was aborted", "code": "gateway/cancelled", "details": {} },
        "streamDisposed": "gateway/cancelled",
        "disposed": fault("gateway/peer-disposed", "demo/echo", "the calling Peer has been disposed"),
        "doubled": [2, "absent", 8],
        // Listening makes a plugin no answering client, and shows it no request.
        "live": false,
        "pending": [{ "event": "approval/request", "agentId": "chat" }],
        "published": { "value": true },
        "event": { "type": "emit", "event": "demo/changed", "args": [{ "n": 1 }] },
    });
    for (name, value) in expected.as_object().unwrap() {
        assert_eq!(&report[name], value, "{name}");
    }
    assert_eq!(report["ready"]["type"], "ready");
    assert_eq!(report["ready"]["host"], json!({ "home": "/home" }));

    // `wait` and the three ended streams are gone; the one left open goes with its plugin.
    let gone = async |count: usize| {
        for _ in 0..200 {
            if released.load(Ordering::SeqCst) == count {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    };
    assert!(gone(4).await, "{}", released.load(Ordering::SeqCst));
    assert_eq!(service.streams.lock().unwrap().len(), 1);
    bridge.dispose_plugin(&activation.activation_id).await.unwrap();
    assert!(gone(5).await, "{}", released.load(Ordering::SeqCst));
    assert!(service.streams.lock().unwrap().is_empty() && service.calls.lock().unwrap().is_empty());
    assert_eq!(events.pending_remote_events().len(), 1, "the request still waits for the person");
    drop(answer);
    bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn reads_before_the_dispatcher_opens_answer_at_once() {
    let bridge = RemoteServiceBridge::default();
    assert_eq!(bridge.read_gateway("live"), Some(json!(false)));
    assert_eq!(bridge.read_gateway("pending"), Some(json!([])));
    assert_eq!(bridge.call_gateway("claims", &json!({ "endpoint": "a/b" })).await, Ok(json!(false)));
}
