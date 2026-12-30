//! `sessionController.forkSession` against a Host that stores nothing.
use super::*;

#[derive(Default)]
struct ForkHost {
    calls: std::sync::Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl JsHostServiceHandler for ForkHost {
    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "agentLoop/config").then_some(Ok(json!(1)))
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let answer = match service {
            "sessionController/forkSource" if params["sessionId"] == "gone" => json!({ "error": {
                "code": "session/not-found", "message": "session \"gone\" not found", "details": {},
            }}),
            "sessionController/forkSource" => json!({
                "source": "prepared", "header": { "id": "source", "cwd": "/fixture" },
                "inheritedEventCount": 0, "eventCount": 4, "agentPreset": "asked",
                "projections": { "asOfSeq": 3, "values": { "title": "old" } },
            }),
            "sessionController/forkSession" => json!({
                "header": { "id": "child", "cwd": "/fixture" }, "inheritedEventCount": 4,
            }),
            "sessionController/forkPublish" => json!({ "sessionId": params["childId"] }),
            "agentLoop/create" => json!({ "lease": "fork-lease", "agent": {
                "id": params["id"], "cwd": "/fixture", "options": params["options"], "scopeKey": "fork",
            }}),
            "agentPresets/resolve" => json!({ "id": params["id"] }),
            "agentPresets/mount" | "sessionController/rename" => Value::Null,
            "agentLoop/setUp" | "agentLoop/dispose" => Value::Null,
            _ => return Ok(None),
        };
        self.calls
            .lock()
            .unwrap()
            .push((service.to_owned(), params));
        Ok(Some(answer))
    }
}

#[tokio::test]
async fn a_plugin_forks_with_its_hooks_around_the_preset_mount() {
    isolated("fork_session::a_plugin_forks_with_its_hooks_around_the_preset_mount", async {
        let mut f = Fixture::new();
        let host = Arc::new(ForkHost::default());
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.extend(["sessionController".into(), "agents".into()]);
        f.scope.services.insert("agentDefaultModelSelection".into(),
            json!({ "revision": 1, "selection": { "provider": "offline", "model": "test" } }));
        f.activate("fork.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['sessionController'];
export async function apply(ctx) {
  // Marks in the Host's own list of calls where a hook ran.
  const mark = (title) => ctx.sessionController.rename({ title });
  const forked = await ctx.sessionController.forkSession('source', (source) => {
    assert.deepEqual([source.header.id, source.cursor, source.projections.values], ['source', 3, { title: 'old' }]);
    return {
      cut: { kind: 'latest-started' },
      meta: { origin: 'side', parentSession: 'source' },
      beforePresetMount: (_, agent) => mark(`before ${agent.id}`),
      afterPresetMount: () => mark('after'),
    };
  });
  assert.deepEqual(forked, { sessionId: 'child' });
  await assert.rejects(ctx.sessionController.forkSession('gone', () => assert.fail('planned')),
    { code: 'session/not-found' });
}
"#).await;
        let calls = host.calls.lock().unwrap().clone();
        let names: Vec<&str> = calls.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, [
            "sessionController/forkSource", "agentPresets/resolve", "sessionController/forkSession",
            "agentLoop/create", "sessionController/rename", "agentPresets/mount",
            "sessionController/rename", "agentLoop/setUp", "sessionController/forkPublish",
            "sessionController/forkSource",
        ]);
        assert_eq!(calls[1].1, json!({ "id": "asked" }));
        assert_eq!(calls[2].1, json!({
            "sessionId": "source", "cut": { "kind": "latest-started" },
            "meta": { "origin": "side", "parentSession": "source" }, "agentPreset": "asked",
        }));
        assert_eq!((&calls[3].1["stored"], &calls[3].1["setup"]), (&json!(true), &json!(true)));
        assert_eq!(calls[4].1, json!({ "title": "before child" }));
        assert_eq!(calls[8].1, json!({ "sessionId": "source", "childId": "child" }));
        f.bridge.shutdown().await.unwrap();
    }).await;
}
