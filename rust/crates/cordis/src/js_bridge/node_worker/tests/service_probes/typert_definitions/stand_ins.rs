//! A patch that moves the Gateway's row into a realm: the page's calls to the
//! app's own endpoints go to what a plugin provides there.

use super::*;

/// The app behind the plugin: what its `native` objects reach.
#[derive(Default)]
struct App(std::sync::Mutex<Vec<String>>, tokio::sync::Notify);

impl App {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[async_trait]
impl JsHostServiceHandler for App {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let answer = match service {
            "sessionController/list" => json!({ "items": ["own"] }),
            "sessionController/rename" if params["sessionId"] == "lost" => {
                self.0.lock().unwrap().push(service.to_owned());
                return Err(json!({ "code": "session/not-found", "message": "no such chat", "data": { "sessionId": "lost" } }).to_string());
            }
            "sessionController/rename" => params.clone(),
            "sessionController/control" => json!({ "streamId": "c" }),
            "sessionController/stream/next" if self.0.lock().unwrap().iter().any(|call| call == service) => {
                self.1.notified().await;
                json!({ "frames": [], "done": true })
            }
            "sessionController/stream/next" => json!({ "frames": [1, 2] }),
            "sessionController/stream/close" => {
                self.1.notify_one();
                Value::Null
            }
            "remote/invoke" => json!([params["namespace"], params["method"], params["args"]]),
            _ => return Ok(None),
        };
        self.0.lock().unwrap().push(service.to_owned());
        Ok(Some(answer))
    }
}

const DEFINITIONS: &str = include_str!("stand_ins/definitions.mjs");
const CHATS: &str = include_str!("stand_ins/chats.mjs");
const ENDPOINT: &str = include_str!("stand_ins/endpoint.mjs");

impl Fixture {
    /// Everything but the plugin's row inside the realm.
    async fn moved_gateway(&mut self) -> Arc<App> {
        let app = Arc::new(App::default());
        self.bridge.add_host_service_handler(app.clone());
        self.registry(None).await;
        self.scope.service_names.extend(["sessionController".into(), "workspaceController".into()]);
        let realms = json!({ "sessionController": "@area", "workspaceController": "@area", "typert": "@types" });
        self.scope.services.get_mut("loader").unwrap()["entries"].as_array_mut().unwrap().push(
            json!({ "id": "typert-gateway", "name": "@deepseek-ai/dsh-api-gateway", "inject": [], "realms": realms }),
        );
        self.activate("definitions.mjs", DEFINITIONS).await;
        self.activate("chats.mjs", CHATS).await;
        app
    }

    async fn endpoint(&mut self, file: &str, realm: &str) -> String {
        self.scope.isolation_realms = ["sessionController", "workspaceController"].map(|name| (name.to_owned(), realm.to_owned())).into();
        let activation = self.activate(file, ENDPOINT).await;
        self.scope.isolation_realms.clear();
        activation
    }

    /// The report comes right behind the answer that starts or ends a plugin.
    async fn stands_in(&self, endpoints: &[&str], owner: &str) {
        let expected = endpoints.iter().map(|endpoint| ((*endpoint).to_owned(), owner.to_owned())).collect();
        let mut now = self.bridge.stand_ins();
        let found = tokio::time::timeout(Duration::from_secs(5), now.wait_for(|now| *now == expected)).await.is_ok();
        assert!(found, "{:?}", self.bridge.stand_ins().borrow());
    }

    async fn asked(&self, endpoint: &str, args: Value) -> PageReply {
        self.page("call", json!({ "endpoint": endpoint, "args": args.to_string() })).await
    }
}

fn answer(reply: PageReply) -> Value {
    assert!(reply.error.is_none(), "{:?}", reply.error);
    dsh_prelude::serde_json::from_str(&reply.json.unwrap()).unwrap()
}

const TAKEN: [&str; 4] = ["session/control", "session/list", "session/rename", "workspace/rename"];

#[tokio::test]
async fn a_plugin_in_the_gateways_realm_answers_for_the_app() {
    isolated("typert_definitions::stand_ins::a_plugin_in_the_gateways_realm_answers_for_the_app", async {
        let mut f = Fixture::new();
        let app = f.moved_gateway().await;
        // The same service in a realm the Gateway does not look into.
        let elsewhere = f.endpoint("elsewhere.mjs", "@elsewhere").await;
        assert!(f.bridge.stand_ins().borrow().is_empty());
        assert_eq!(f.asked("session/list", json!({})).await.error.unwrap().code, "gateway/invocation-unavailable");
        f.dispose(&elsewhere).await;
        f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();

        let plugin = f.endpoint("endpoint.mjs", "@area").await;
        f.stands_in(&TAKEN, &plugin).await;
        // Its own Remote methods and those of the app are kept apart.
        assert_eq!(f.bridge.plugin_endpoint("session/list"), None);
        assert_eq!(app.take(), Vec::<String>::new());

        assert_eq!(answer(f.asked("session/list", json!({})).await), json!({ "items": ["mine", "own"], "signal": true }));
        assert_eq!(app.take(), ["sessionController/list"]);
        let caller = f.bridge.eval_expression("globalThis.caller", &f.scope).await.unwrap().into_json();
        assert_eq!(caller, json!("owner"));

        let rename = |id: &str| json!({ "request": { "sessionId": id, "title": "t" } });
        assert_eq!(answer(f.asked("session/rename", rename("mine-1")).await), json!({ "mine": "t" }));
        assert_eq!(app.take(), Vec::<String>::new());
        assert_eq!(answer(f.asked("session/rename", rename("own")).await), rename("own")["request"]);
        assert_eq!(app.take(), ["sessionController/rename"]);
        assert_eq!(answer(f.asked("workspace/rename", rename("w")).await), json!(["workspace", "rename", rename("w")]));
        assert_eq!(app.take(), ["remote/invoke"]);

        // Failures of the plugin, of the app behind it, and of the arguments.
        let failure = async |id: &str| f.asked("session/rename", rename(id)).await.error.unwrap();
        let gone = failure("mine-gone").await;
        assert_eq!((gone.code.as_str(), gone.message.as_str(), &gone.details["at"]), ("mine/gone", "gone", &json!(1)));
        let lost = failure("lost").await;
        assert_eq!((lost.code.as_str(), lost.message.as_str(), &lost.details["sessionId"]), ("session/not-found", "no such chat", &json!("lost")));
        assert_eq!(f.asked("session/rename", json!({})).await.error.unwrap().code, "gateway/arguments-invalid");
        // The plugin has no such method, so nobody here answers.
        assert_eq!(f.asked("session/missing", rename("x")).await.error.unwrap().code, "gateway/invocation-unavailable");
        app.take();

        // A stream, in order, that ends the app's stream behind it when it is let go.
        let id = f.page("open", json!({ "endpoint": "session/control", "args": "{}" })).await.stream_id.unwrap();
        let on = json!({ "streamId": id });
        for expected in [json!("mine"), json!(1), json!(2)] {
            assert_eq!(answer(f.page("next", on.clone()).await), expected);
        }
        let (parked, _) = tokio::join!(f.page("next", on.clone()), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            f.page("close", on.clone()).await
        });
        assert!(parked.done || parked.error.is_some_and(|error| error.code == "gateway/cancelled"));
        for _ in 0..200 {
            if app.0.lock().unwrap().iter().any(|call| call == "sessionController/stream/close") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(app.take()[..3], ["sessionController/control", "sessionController/stream/next", "sessionController/stream/close"]);

        // Another plugin's call through the Gateway arrives there too.
        f.activate("caller.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['typertGateway', 'connection'];
export async function apply(ctx) {
  const peer = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const list = await ctx.typertGateway.invoke({ namespace: 'session', method: 'list', args: {}, peer });
  assert.deepEqual(list.items, ['mine', 'own']);
}
"#).await;

        // The app would answer without the plugin while its process slept.
        let reason = f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap_err();
        assert!(reason.contains("answered by a plugin"), "{reason}");
        f.dispose(&plugin).await;
        assert!(f.bridge.stand_ins().borrow().is_empty());
        assert_eq!(f.asked("session/list", json!({})).await.error.unwrap().code, "gateway/invocation-unavailable");
        f.bridge.suspend_if_idle(&|_| Ok(())).await.unwrap();
    })
    .await;
}

/// A plugin can put a registry of its own before the app's, to answer the
/// commands of its own chats. For the app's chats the app does.
#[tokio::test]
async fn a_registry_in_the_gateways_realm_names_another_service() {
    isolated("typert_definitions::stand_ins::a_registry_in_the_gateways_realm_names_another_service", async {
        let mut f = Fixture::new();
        let app = f.moved_gateway().await;
        let registry = f.activate("chat-registry.mjs", include_str!("stand_ins/registry.mjs")).await;
        assert!(f.bridge.stand_ins().borrow().is_empty());
        f.scope.isolation_realms = [("typert".to_owned(), "@types".to_owned())].into();
        let types = f.activate("types.mjs", include_str!("stand_ins/types.mjs")).await;
        f.scope.isolation_realms.clear();
        f.stands_in(&["commands/list", "skills/list"], &registry).await;
        app.take();
        // The original's page and DSH's own window write this call differently.
        for args in [json!({ "request": { "sessionId": "mine-1" } }), json!({ "sessionId": "mine-1" })] {
            assert_eq!(answer(f.asked("skills/list", args).await), json!([{ "sessionId": "mine-1" }]));
        }
        assert_eq!(f.asked("skills/list", json!({ "id": "mine-1" })).await.error.unwrap().code, "gateway/arguments-invalid");
        assert_eq!(answer(f.asked("commands/list", json!({ "agentId": "mine-1" })).await), json!(["mine-1"]));
        for (endpoint, id) in [("commands/list", "own"), ("goals/get", "mine-1")] {
            let error = f.asked(endpoint, json!({ "agentId": id })).await.error.unwrap();
            assert_eq!((error.code.as_str(), &error.details["endpoint"]), ("gateway/invocation-unavailable", &json!(endpoint)));
        }
        assert_eq!(app.take(), Vec::<String>::new());
        f.dispose(&types).await;
        f.stands_in(&[], "").await;
    })
    .await;
}

/// The file changes of a plugin's own chats, from the row that serves them.
#[tokio::test]
async fn a_plugin_shows_the_file_changes_of_its_chats() {
    isolated("typert_definitions::stand_ins::a_plugin_shows_the_file_changes_of_its_chats", async {
        let mut f = Fixture::new();
        f.scope.services.insert("loader".into(), json!({ "entries": [
            { "id": "ui-deliverables", "name": "@deepseek-ai/dsh-client-ui-deliverables", "inject": [], "realms": { "workspaceChanges": "@git" } },
        ] }));
        f.scope.isolation_realms = [("workspaceChanges".to_owned(), "@git".to_owned())].into();
        let plugin = f.activate("changes.mjs", r#"
export function apply(ctx) {
  ctx.provide('workspaceChanges', {
    summary: (...at) => at[0] === 'mine' ? { at } : ctx.nobody.summary(...at),
    diff: async (id, seq, index, signal) => id === 'mine' ? { index, signal: signal instanceof AbortSignal } : undefined,
  });
}
"#).await;
        f.stands_in(&["workspaceChanges/diff", "workspaceChanges/summary"], &plugin).await;
        let at = |id: &str| json!({ "sessionId": id, "seq": 4 });
        let file = |id: &str| json!({ "sessionId": id, "seq": 4, "index": 1 });
        assert_eq!(answer(f.asked("workspaceChanges/summary", at("mine")).await), json!({ "at": ["mine", 4] }));
        assert_eq!(answer(f.asked("workspaceChanges/diff", file("mine")).await), json!({ "index": 1, "signal": true }));
        for (endpoint, args) in [("workspaceChanges/summary", at("own")), ("workspaceChanges/diff", file("own"))] {
            let error = f.asked(endpoint, args).await.error.unwrap();
            assert_eq!((error.code.as_str(), &error.details["endpoint"]), ("gateway/invocation-unavailable", &json!(endpoint)));
        }
        f.dispose(&plugin).await;
        f.stands_in(&[], "").await;
    })
    .await;
}

/// The packages of the app say what its methods take. The worker reads them
/// where a plugin may answer for the app, and nowhere else.
#[tokio::test]
async fn the_apps_declarations_are_read_for_a_moved_gateway() {
    isolated("typert_definitions::stand_ins::the_apps_declarations_are_read_for_a_moved_gateway", async {
        let mut f = Fixture::new();
        f.registry(None).await;
        let package = f.dir.path().join("node_modules/@deepseek-ai/api");
        write(&package.join("package.json"), &package_json("@deepseek-ai/api", json!("./typert.mjs")));
        write(&package.join("typert.mjs"), DEFINITIONS);
        f.activate("look.mjs", "export const inject = ['typert'];\nexport function apply(ctx) { globalThis.declared = () => ctx.typert.local.list().length; }").await;
        let declared = async || f.bridge.eval_expression("globalThis.declared()", &f.scope).await.unwrap().into_json();
        let mut rows = host_rows(&[("registry", true), ("loader", true), ("@deepseek-ai/api", true), ("@deepseek-ai/dsh-api-gateway", true)]);
        f.bridge.push_event("loader/entries", json!({ "entries": rows, "reloaded": true })).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(declared().await, json!(0));
        rows[3]["realms"] = json!({ "sessionController": "@area" });
        f.bridge.push_event("loader/entries", json!({ "entries": rows, "reloaded": true })).await;
        for _ in 0..200 {
            if declared().await != json!(0) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the declarations are not read");
    })
    .await;
}

/// The profile can change while the plugin runs, and its process can end.
#[tokio::test]
async fn the_app_answers_again_without_the_realm_or_the_worker() {
    isolated("typert_definitions::stand_ins::the_app_answers_again_without_the_realm_or_the_worker", async {
        let mut f = Fixture::new();
        f.moved_gateway().await;
        let plugin = f.endpoint("endpoint.mjs", "@area").await;
        f.stands_in(&TAKEN, &plugin).await;
        let row = |realms: Value| {
            let mut rows = host_rows(&[("registry", true), ("loader", true), ("@deepseek-ai/dsh-api-gateway", true)]);
            if !realms.is_null() {
                rows[2]["realms"] = realms;
            }
            json!({ "entries": rows, "reloaded": true })
        };
        f.bridge.push_event("loader/entries", row(Value::Null)).await;
        f.stands_in(&[], "").await;
        f.bridge.push_event("loader/entries", row(json!({ "sessionController": "@area" }))).await;
        f.stands_in(&TAKEN[..3], &plugin).await;

        let _ = f.bridge.eval_expression("setTimeout(() => process.exit(1), 0)", &f.scope).await;
        f.stands_in(&[], "").await;
    })
    .await;
}
