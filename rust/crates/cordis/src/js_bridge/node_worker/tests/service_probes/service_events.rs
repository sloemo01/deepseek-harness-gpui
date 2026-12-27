//! Events of the Host's own services, through a real worker.
use super::*;

struct Calls(std::sync::Mutex<Vec<String>>);

/// Answers sign-in and preset calls, and lets a registration take its time.
#[async_trait]
impl JsHostServiceHandler for Calls {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix("authorization/") else {
            return Ok(None);
        };
        if method == "registerFlow" {
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        if method != "list" {
            self.0.lock().unwrap().push(method.to_owned());
        }
        Ok(Some(match method {
            "list" => json!([]),
            "begin" if params["key"] == "mcp-client/none" => {
                return Err(json!({ "code": "NO_FLOW", "message": "no authorization flow" }).to_string());
            }
            "begin" => json!({ "status": "authorized" }),
            _ => Value::Null,
        }))
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        match service {
            "approval/defaultPolicy" => return Some(Ok(json!("never"))),
            "connection/facts" => return Some(Ok(json!({ "trustedHosts": ["box.test"] }))),
            _ => {}
        }
        Some(match service.strip_prefix("permissionPresets/")? {
            "catalog" => Ok(json!({ "options": [{ "value": "ask", "name": "Ask" }], "defaultOptions": [], "defaultPreset": "ask" })),
            "current" => Ok(json!(format!("current {}", params["sessionId"].as_str().unwrap()))),
            "resolve" if params["name"] == "ask" => Ok(json!({ "sandbox": "read-only", "approval": "ask" })),
            "resolve" => Err("permission: unknown preset \"nope\" (known: ask)".into()),
            "optionOf" => Ok(json!({ "value": params["name"], "name": "Ask" })),
            "set" => {
                self.0.lock().unwrap().push(params.to_string());
                Ok(json!({ "currentValue": params["preset"] }))
            }
            _ => return None,
        })
    }
}

async fn settled(f: &Fixture, name: &str, listens: bool) {
    for _ in 0..100 {
        if f.bridge.listens_to(name) == listens {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the worker never reported {name} as {listens}");
}

#[tokio::test]
async fn host_events_reach_only_the_plugins_that_listen() {
    isolated("service_events::host_events_reach_only_the_plugins_that_listen", async {
        let mut f = Fixture::new();
        f.scope.service_names.push("agents".into());
        let early = f.activate("early.mjs", "export function apply() {}").await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"synthetic","scopeKey":"71"}])).await;
        assert!(!f.bridge.listens_to("goal/changed"));
        let plugin = f.activate("listen.mjs", r#"
export function apply(ctx) {
  const seen = globalThis.seen = [];
  ctx.on('credentials/record-updated', (key) => { seen.push(['key', key]); });
  ctx.on('plugin-manager/changed', (change, extra) => { seen.push(['plugins', change.reason, extra]); });
  ctx.on('goal/changed', ({ agent, change }) => { seen.push(['goal', agent.id, change.operation]); });
  ctx.on('timeline/priority', (session) => { seen.push(['timeline', session.id]); });
  ctx.on('subagent/end', (info) => { seen.push(['subagent', info.stopReason]); });
}
"#).await;
        for name in ["credentials/record-updated", "plugin-manager/changed", "goal/changed", "timeline/priority", "subagent/end"] {
            settled(&f, name, true).await;
        }
        assert!(!f.bridge.listens_to("settings/document-updated"));
        for event in [
            json!({ "name": "credentials/record-updated", "args": ["mcp-client/notion"] }),
            json!({ "name": "plugin-manager/changed", "args": [{ "reason": "installed" }, 2] }),
            json!({ "name": "goal/changed", "agentId": "synthetic", "args": [{ "operation": "create" }] }),
            json!({ "name": "timeline/priority", "agentId": "synthetic", "args": [] }),
            json!({ "name": "subagent/end", "agentId": "synthetic", "args": [{ "stopReason": "completed" }] }),
        ] {
            f.bridge.push_event("host/event", event).await;
        }
        let expected = json!([
            ["key", "mcp-client/notion"],
            ["plugins", "installed", 2],
            ["goal", "synthetic", "create"],
            ["timeline", "synthetic"],
            ["subagent", "completed"],
        ]);
        let mut seen = EvalValue::Value(Value::Null);
        for _ in 0..50 {
            seen = f.bridge.eval_expression("globalThis.seen", &f.scope).await.unwrap();
            if matches!(&seen, EvalValue::Value(Value::Array(rows)) if rows.len() >= 5) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(seen, EvalValue::Value(expected));
        f.dispose(&plugin).await;
        settled(&f, "goal/changed", false).await;
        settled(&f, "credentials/record-updated", false).await;
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn archiving_waits_for_its_listeners() {
    isolated("service_events::archiving_waits_for_its_listeners", async {
        let f = Fixture::new();
        let plugin = f
            .activate(
                "archive.mjs",
                r#"
export function apply(ctx) {
  globalThis.stopped = [];
  ctx.on('workspace/session-activity', async ({ sessionId }, next) =>
    [{ kind: 'render', items: [{ id: sessionId }] }, ...await next()]);
  ctx.on('workspace/session-stop', async ({ sessionId }) => {
    await new Promise((resolve) => setTimeout(resolve, 60));
    globalThis.stopped.push(sessionId);
  });
  ctx.on('workspace/session-unarchiving', () => { throw new Error('still cleaning up'); });
}
"#,
            )
            .await;
        settled(&f, "workspace/session-stop", true).await;
        let ask = |event: &'static str, fallback: Value| {
            let bridge = &f.bridge;
            async move {
                bridge
                    .invoke_waterfall(event, event, json!({ "sessionId": "s1" }), fallback, None)
                    .await
            }
        };
        assert_eq!(
            ask("workspace/session-activity", json!([])).await.unwrap(),
            json!([{ "kind": "render", "items": [{ "id": "s1" }] }])
        );
        ask("workspace/session-stop", Value::Null).await.unwrap();
        assert_eq!(
            f.bridge
                .eval_expression("globalThis.stopped", &f.scope)
                .await
                .unwrap(),
            EvalValue::Value(json!(["s1"])),
            "the stop was awaited"
        );
        let refused = ask("workspace/session-unarchiving", Value::Null)
            .await
            .unwrap_err();
        assert!(
            refused.to_string().contains("still cleaning up"),
            "{refused}"
        );
        f.dispose(&plugin).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_sign_in_begun_at_once_finds_its_flow() {
    isolated("service_events::a_sign_in_begun_at_once_finds_its_flow", async {
        let mut f = Fixture::new();
        let host = Arc::new(Calls(Default::default()));
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.push("authorization".into());
        let plugin = f.activate("sign-in.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['authorization'];
export async function apply(ctx) {
  const flow = { key: 'mcp-client/x', label: 'X', methods: [{ id: 'browser', label: 'Browser' }], run: async () => {} };
  const begin = () => ctx.authorization.begin({ key: flow.key, interaction: { notify() {}, prompt: async () => '' } });
  const withdraw = ctx.authorization.registerFlow(flow);
  assert.deepEqual(await begin(), { status: 'authorized' });
  assert.throws(() => ctx.authorization.registerFlow({ ...flow }), { name: 'AuthorizationError', code: 'DUPLICATE_FLOW' });
  await assert.rejects(
    ctx.authorization.begin({ key: 'mcp-client/none', interaction: {} }),
    { name: 'AuthorizationError', code: 'NO_FLOW', message: 'no authorization flow' },
  );
  withdraw();
  ctx.authorization.registerFlow(flow);
  await begin();
}
"#).await;
        assert_eq!(
            host.0.lock().unwrap().as_slice(),
            ["registerFlow", "begin", "begin", "unregisterFlow", "registerFlow", "begin"]
        );
        f.dispose(&plugin).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn permission_presets_answer_at_once() {
    isolated("service_events::permission_presets_answer_at_once", async {
        let mut f = Fixture::new();
        let host = Arc::new(Calls(Default::default()));
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.push("permissionPresets".into());
        let plugin = f
            .activate(
                "presets.mjs",
                r#"
import assert from 'node:assert/strict';
export const inject = ['permissionPresets'];
export function apply(ctx) {
  const presets = ctx.permissionPresets;
  assert.deepEqual(presets.names, ['ask']);
  assert.equal(presets.defaultPreset, 'ask');
  assert.deepEqual(presets.presets, { ask: { sandbox: 'read-only', approval: 'ask' } });
  assert.equal(presets.catalog().options[0].name, 'Ask');
  assert.deepEqual(presets.resolve('ask'), { sandbox: 'read-only', approval: 'ask' });
  assert.throws(() => presets.resolve('nope'), /unknown preset "nope"/);
  assert.deepEqual(presets.optionOf('ask'), { value: 'ask', name: 'Ask' });
  assert.equal(presets.current({ id: 's1' }), 'current s1');
  presets.set({ id: 's1' }, 'ask');
  assert.deepEqual(presets.setPreset({ sessionId: 's2', preset: 'ask' }), { currentValue: 'ask' });
}
"#,
            )
            .await;
        assert_eq!(host.0.lock().unwrap().len(), 2);
        f.dispose(&plugin).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn plugins_read_how_services_are_set_up() {
    isolated("service_events::plugins_read_how_services_are_set_up", async {
        let mut f = Fixture::new();
        f.bridge.add_host_service_handler(Arc::new(Calls(Default::default())));
        f.scope.service_names.extend(["approval", "connection", "hmr"].map(String::from));
        let plugin = f
            .activate(
                "settings.mjs",
                r#"
import assert from 'node:assert/strict';
import { AsyncLocalStorage } from 'node:async_hooks';
export const inject = ['approval', 'connection', 'hmr'];
export function apply(ctx) {
  assert.deepEqual(ctx.approval.config, { policy: 'never' });
  assert.deepEqual(ctx.connection.trustedHosts, ['box.test']);
  const { executing } = ctx.hmr;
  assert.ok(executing instanceof AsyncLocalStorage);
  assert.equal(executing.getStore(), undefined);
  assert.equal(executing.run(true, () => executing.exit(() => executing.getStore())), undefined);
}
"#,
            )
            .await;
        f.dispose(&plugin).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn saving_a_chat_waits_for_its_listeners() {
    isolated("service_events::saving_a_chat_waits_for_its_listeners", async {
        let mut f = Fixture::new();
        f.scope.service_names.push("agents".into());
        let first = f.activate("first.mjs", "export function apply() {}").await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"chat","scopeKey":"71"}])).await;
        let save = |session: &'static str| {
            let bridge = &f.bridge;
            async move {
                bridge
                    .invoke_waterfall(session, "session/flush", json!({ "sessionId": session }), json!(0), None)
                    .await
            }
        };
        assert!(!f.bridge.listens_to("session/flush"));
        assert_eq!(save("chat").await.unwrap(), json!(0), "nobody took part");
        let plugin = f.activate("save.mjs", r#"
export function apply(ctx) {
  const seen = globalThis.saved = [];
  ctx.on('session/flush', async (session) => {
    await new Promise((resolve) => setTimeout(resolve, 60));
    seen.push([session.id, session === ctx.agents.get('chat').session]);
  });
  ctx.on('session/flush', () => { if (seen.length > 0) throw new Error('disk is full'); });
}
export const inject = ['agents'];
"#).await;
        settled(&f, "session/flush", true).await;
        assert_eq!(save("chat").await.unwrap(), json!(2));
        assert_eq!(save("unknown").await.unwrap(), json!(0));
        let refused = save("chat").await.unwrap_err();
        assert!(refused.to_string().contains("disk is full"), "{refused}");
        assert_eq!(
            f.bridge.eval_expression("globalThis.saved", &f.scope).await.unwrap(),
            EvalValue::Value(json!([["chat", true], ["chat", true]])),
            "a listener that fails does not cut the others short"
        );
        f.dispose(&plugin).await;
        settled(&f, "session/flush", false).await;
        f.dispose(&first).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn a_prompt_change_is_told_at_once() {
    isolated("service_events::a_prompt_change_is_told_at_once", async {
        let mut f = Fixture::new();
        f.scope.service_names.push("systemPrompt".into());
        let listener = f.activate("listen.mjs", r#"
export function apply(ctx) {
  globalThis.told = 0;
  ctx.on('system-prompt/change', (...args) => { globalThis.told += args.length === 0 ? 1 : 100; });
}
"#).await;
        settled(&f, "system-prompt/change", true).await;
        let owner = f.activate("prompt.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['systemPrompt'];
export function apply({ systemPrompt }) {
  const withdraw = systemPrompt.section({ name: 'a', order: 1, text: 'a' });
  assert.equal(globalThis.told, 1);
  systemPrompt.context({ name: 'c', order: 1, text: 'c' });
  systemPrompt.variable('v', () => 'v');
  assert.equal(globalThis.told, 3);
  // Refreshing a text registers nothing.
  systemPrompt.refreshContext('c');
  withdraw();
  assert.equal(globalThis.told, 4);
}
"#).await;
        f.bridge.push_event("host/event", json!({ "name": "system-prompt/change", "args": [] })).await;
        f.dispose(&owner).await;
        assert_eq!(
            f.bridge.eval_expression("globalThis.told", &f.scope).await.unwrap(),
            EvalValue::Value(json!(7)),
            "one of the Host's own, and the two the owner still held"
        );
        f.dispose(&listener).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// The chats plugins asked the Host to stop.
#[derive(Default)]
struct Stops(std::sync::Mutex<Vec<Value>>);

#[async_trait]
impl JsHostServiceHandler for Stops {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "chats/stop" {
            return Ok(None);
        }
        self.0.lock().unwrap().push(params["id"].clone());
        Ok(Some(Value::Null))
    }
}

#[tokio::test]
async fn a_plugin_stops_chats_by_the_old_and_the_new_request() {
    isolated("service_events::a_plugin_stops_chats_by_the_old_and_the_new_request", async {
        let f = Fixture::new();
        let host = Arc::new(Stops::default());
        f.bridge.add_host_service_handler(host.clone());
        f.activate(
            "stop.mjs",
            r#"
export async function apply(ctx) {
  await ctx.parallel('workspace/session-stop', { sessionId: 'one' });
  await ctx.parallel('workspace/session-stop', { sessionIds: ['two', 'three'] });
  await ctx.parallel('workspace/session-stop', { sessionId: 'four', sessionIds: ['four'] });
}
"#,
        )
        .await;
        assert_eq!(*host.0.lock().unwrap(), ["one", "two", "three", "four"]);
        f.bridge.shutdown().await.unwrap();
    }).await;
}
