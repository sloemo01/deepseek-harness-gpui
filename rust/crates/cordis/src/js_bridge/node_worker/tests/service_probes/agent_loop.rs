//! Activate a real worker consumer. No session, provider or profile is opened.
use super::*;

#[derive(Default)]
struct LoopProbe {
    calls: std::sync::Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl JsHostServiceHandler for LoopProbe {
    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "agentLoop/config").then_some(Ok(json!(7)))
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if !service.starts_with("agentLoop/") {
            return Ok(None);
        }
        self.calls
            .lock()
            .unwrap()
            .push((service.to_owned(), params.clone()));
        match service {
            "agentLoop/create" if params["id"] == "busy" => Err("already owned".into()),
            "agentLoop/create" => Ok(Some(json!({"lease":"fixture-lease", "agent":{
                "id":params["id"], "cwd":params["cwd"], "options":params["options"], "scopeKey":"fixture-generation"
            }}))),
            "agentLoop/dispose" => Ok(Some(Value::Null)),
            _ => Err("unexpected agentLoop operation".into()),
        }
    }
}

#[tokio::test]
async fn scoped_create_returns_the_live_agent_and_releases_it() {
    isolated("agent_loop::scoped_create_returns_the_live_agent_and_releases_it", async {
        let mut f = Fixture::new();
        let host = Arc::new(LoopProbe::default());
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.extend(["agents".into(), "agentLoop".into()]);
        let owner = f.activate("owner.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agentLoop', 'agents'];
export async function apply(ctx) {
  assert.equal(ctx.agentLoop.config.maxParallelToolCalls.get(), 7);
  await assert.rejects(ctx.agentLoop.create('bad', {maxTokens:0}), /positive safe integer/);
  await assert.rejects(ctx.agentLoop.create('busy'), /already owned/);
  const options = {provider:'offline',model:'test',reasoningEffort:'high',maxTokens:123,subagentDepth:2};
  const agent = await ctx.agentLoop.create('child', options, {cwd:'/fixture'});
  assert.equal(agent, ctx.agents.get('child'));
  assert.equal(agent.session.header.cwd, '/fixture');
  assert.deepEqual(agent.options, options);
}
"#).await;
        assert_eq!(host.calls.lock().unwrap().len(),2);
        f.dispose(&owner).await;
        let calls=host.calls.lock().unwrap().clone();
        assert_eq!(calls.len(),3);
        assert_eq!(calls[1].1,json!({"id":"child","cwd":"/fixture","options":{
            "provider":"offline","model":"test","reasoningEffort":"high","maxTokens":123,"subagentDepth":2
        }}));
        assert_eq!(calls[2],("agentLoop/dispose".into(),json!({"lease":"fixture-lease"})));
        f.bridge.shutdown().await.unwrap();
    }).await;
}
