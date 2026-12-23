use super::super::{JS_REMOTE_METHODS, register_js_remote_services};
use super::{Value, unary, view};
use dsh_api_gateway::units::u001::{
    gateway::{RemoteAccessDecision, RemoteAccessService, TypertGatewayDispatcher},
    types::{
        CancelToken, Interactions, InvokeRemoteRequest, JsonObject, PeerScope, Principal,
        PrincipalKind, RemoteAccessResource,
    },
};
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsCompatFacade, JsPluginSpec, NodeJsBridge};
use futures::StreamExt;
use serde_json::json;
use std::sync::Arc;

// Even a permissive remote-access policy must not bypass the JS route guard.
#[derive(Debug)]
struct Allow;
impl RemoteAccessService for Allow {
    fn decide(
        &self,
        _: &Principal,
        _: &str,
        _: &[RemoteAccessResource],
        _: Option<&JsonObject>,
    ) -> RemoteAccessDecision {
        RemoteAccessDecision::Allow
    }
}
fn request(method: &str, args: Value) -> InvokeRemoteRequest {
    InvokeRemoteRequest {
        namespace: "connectorAccounts".into(),
        method: method.into(),
        args: args.as_object().unwrap().clone(),
        uplink_window: None,
        peer: PeerScope::owner(),
        signal: None,
    }
}

#[test]
fn snapshot_is_a_public_projection_not_the_operation_source() {
    let row = json!({
        "key":"a", "packageName":"fixture", "source":{"internal":true},
        "copy":{"title":"A","hint":"B","activation":{"title":"T","body":"B","connect":"Go"}},
        "display":{"phase":"disconnected","status":{"en":"Offline","fr":"Hors ligne"},
          "buttons":[{"label":"Go","command":{"kind":"start","operation":"login"},
          "confirm":{"title":"T","body":"B","label":"Confirm"}}],
          "connect":{"kind":"start","operation":"login"},"notes":[],
          "failure":{"text":"Try again","details":["offline"]}},
        "operation":{"id":"op","authorizationUrl":"https://example.invalid/","internal":true},
        "result":{"id":"prior","notice":"Done","internal":true}
    });
    let projected = view(json!({"accounts":[row]})).unwrap();
    let mut expected = row;
    expected.as_object_mut().unwrap().remove("source");
    for name in ["operation", "result"] {
        expected[name].as_object_mut().unwrap().remove("internal");
    }
    assert_eq!(projected["accounts"][0], expected);
    for (path, bad) in [
        ("/display/connect/kind", json!("cancel")),
        ("/copy/title", json!({"fr":"A"})),
        ("/operation/id", json!(1)),
    ] {
        let mut invalid = expected.clone();
        *invalid.pointer_mut(path).unwrap() = bad;
        assert_eq!(
            view(json!({"accounts":[invalid]})).unwrap_err().code,
            "gateway/result-invalid"
        );
    }
    assert!(unary("start", json!({"id":"op"})).is_err());
    assert!(unary("cancel", json!(false)).is_err());
}

// A child process isolates the worker's module and compile caches without
// mutating the shared test runner's environment or loading a real profile.
#[test]
fn connector_account_dispatcher_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "connector_accounts_isolated_worker_child"])
        .current_dir(path)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", path)
        .env("DSH_HOME", path)
        .env("TMPDIR", path)
        .env("NODE_COMPILE_CACHE", path.join("compile"))
        .env("DSH_ACCOUNT_TEST_DIR", path)
        .status()
        .unwrap();
    assert!(status.success() && path.join("passed").is_file());
}

#[tokio::test]
#[ignore = "run by connector_account_dispatcher_lifecycle with isolated caches"]
async fn connector_accounts_isolated_worker_child() {
    let Some(home) = std::env::var_os("DSH_ACCOUNT_TEST_DIR") else {
        return;
    };
    assert_eq!(std::env::var_os("DSH_HOME").as_ref(), Some(&home));
    let root = std::path::PathBuf::from(home);
    tokio::time::timeout(std::time::Duration::from_secs(30), lifecycle(&root))
        .await
        .expect("account worker stalled");
    std::fs::write(root.join("passed"), b"ok").unwrap();
}

async fn lifecycle(root: &std::path::Path) {
    let bridge: Arc<dyn JsBridge> = Arc::new(NodeJsBridge::default());
    let mut dispatcher = TypertGatewayDispatcher::new();
    dispatcher.remote_access = Some(Arc::new(Allow));
    register_js_remote_services(
        &mut dispatcher,
        Arc::new(JsCompatFacade::new(bridge.clone())),
        JS_REMOTE_METHODS,
    );
    let start = || request("start", json!({"operation":"login","key":"a"}));
    let cancel = || request("cancel", json!({"id":"op","key":"a"}));
    let watch = || request("watch", json!({}));
    assert_eq!(
        dispatcher.invoke(start()).await.unwrap_err().code,
        "gateway/service-unavailable"
    );
    let file = root.join("account.mjs");
    std::fs::write(&file, r#"
export default class Registry {
  constructor(ctx) {
    this.ctx = ctx;
    this.name = 'connectorAccounts';
    ctx.reflect.provide(this.name, this);
    this.typertRemote = { serviceKey: this.name, namespace: this.name };
    this.closed = new Promise(resolve => ctx.effect(() => () => resolve()));
  }
  async *watch(signal) {
    if (arguments.length !== 1 || typeof signal?.addEventListener !== 'function') throw Error('signal');
    yield {accounts:[{key:'a',copy:{title:'A',hint:'H',activation:{title:'T',body:'B',connect:'Go'}},
       display:{phase:'disconnected',status:'Ready',buttons:[],notes:[]},source:'private'}]};
    if (!signal.aborted) await Promise.race([this.closed, new Promise(resolve => signal.addEventListener('abort', resolve, {once:true}))]);
  }
  start(account,operation) {
    if (arguments.length !== 2 || account !== 'a' || operation !== 'login' || this.busy) throw Error('start');
    this.busy = 'op'; return this.busy;
  }
  cancel(account,id) {
    if (arguments.length !== 2 || account !== 'a' || id !== this.busy) throw Error('cancel');
    this.busy = undefined;
  }
}
"#).unwrap();
    let spec = JsPluginSpec::new("fixture-account", file.to_string_lossy().into_owned());
    let scope = EvalScope::default();
    let active = bridge.activate_plugin(&spec, &scope).await.unwrap();
    for mut call in [watch(), start(), cancel()] {
        call.peer = PeerScope::with_id(
            "guest",
            Principal {
                kind: PrincipalKind::Guest,
                id: None,
            },
            Interactions::None,
            CancelToken::new(),
        );
        let denied = if call.method == "watch" {
            dispatcher.stream(call, None).await.err().unwrap()
        } else {
            dispatcher.invoke(call).await.unwrap_err()
        };
        assert_eq!(denied.code, "remote-access/denied");
        assert!(denied.message.contains("owner-only"));
    }
    for (call, code) in [
        (
            request("start", json!({"key":"a"})),
            "gateway/arguments-invalid",
        ),
        (
            request("start", json!({"key":2,"operation":"login"})),
            "gateway/input-invalid",
        ),
        (
            request("cancel", json!({"key":"a","id":null})),
            "gateway/input-invalid",
        ),
        (
            request("cancel", json!({"key":"a","id":"op","extra":1})),
            "gateway/arguments-invalid",
        ),
    ] {
        assert_eq!(dispatcher.invoke(call).await.unwrap_err().code, code);
    }
    let mut stream = dispatcher.stream(watch(), None).await.unwrap();
    let first = stream.next().await.unwrap().unwrap().unwrap();
    assert_eq!(first["accounts"][0]["key"], "a");
    assert!(first["accounts"][0].get("source").is_none());
    assert_eq!(dispatcher.invoke(start()).await.unwrap(), "op");
    let (value, codec) = dispatcher.invoke_with_result_codec(cancel()).await.unwrap();
    assert!(value.is_null() && codec.is_undefined(&value));
    bridge.dispose_plugin(&active.activation_id).await.unwrap();
    assert!(stream.next().await.is_none());
    assert_eq!(
        dispatcher.stream(watch(), None).await.err().unwrap().code,
        "gateway/service-unavailable"
    );
    assert_eq!(
        dispatcher.invoke(cancel()).await.unwrap_err().code,
        "gateway/service-unavailable"
    );
    let active = bridge.activate_plugin(&spec, &scope).await.unwrap();
    let mut req = watch();
    let stop = CancelToken::new();
    req.signal = Some(stop.clone());
    let mut stream = dispatcher.stream(req, None).await.unwrap();
    stream.next().await.unwrap().unwrap().unwrap();
    stop.cancel("page closed");
    assert_eq!(
        stream.next().await.unwrap().unwrap_err().code,
        "gateway/cancelled"
    );
    assert!(stream.next().await.is_none());
    drop(stream);
    assert_eq!(dispatcher.invoke(start()).await.unwrap(), "op");
    bridge.dispose_plugin(&active.activation_id).await.unwrap();
    bridge.shutdown().await.unwrap();
}
