//! Exercise the public synchronous methods through a real worker and real
//! mirrored Agents. The native controller is tested separately in app-boot.
use super::*;

struct PlanReplies(AtomicUsize);

#[async_trait]
impl JsHostServiceHandler for PlanReplies {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let method = service.strip_prefix("planMode/")?;
        let step = self.0.fetch_add(1, Ordering::SeqCst);
        let mut target = json!({"agentId":"synthetic", "scopeKey":"71", "presetScope":22});
        let (expected, selection, reply) = match step {
            0 => ("get", None, json!({"active":false})),
            1 => ("set", Some(true), json!("committed")),
            2 => ("set", Some(true), json!("noop")),
            3 => ("set", Some(false), json!("queued")),
            4 => ("get", None, json!({"active":true,"pending":false})),
            5 => ("set", Some(true), json!("cancelled")),
            6 if method == "get" && params == &json!({"agentId":"synthetic","scopeKey":"72"}) => {
                return Some(Err(
                    json!({"code":"PLAN_STATE_UNAVAILABLE", "message":"offline"}).to_string(),
                ));
            }
            _ => return Some(Err("unexpected plan call".into())),
        };
        if let Some(active) = selection {
            target["active"] = json!(active);
        }
        Some(if expected == method && params == &target {
            Ok(reply)
        } else {
            Err("wrong plan target or operation".into())
        })
    }
}

#[tokio::test]
async fn plan_selection_uses_exact_live_agent() {
    isolated("plan_mode::plan_selection_uses_exact_live_agent", async {
        let mut f = Fixture::new();
        let host = Arc::new(PlanReplies(AtomicUsize::new(0)));
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.push("agents".into());
        let early = f.activate("early.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) { assert.equal(ctx.get('planMode'), undefined); }
"#).await;
        let root = f.scope.clone();
        f.scope.service_names.push("planMode".into());
        f.scope.services.insert("agentPresetRoutingScope".into(), json!(22));
        let snapshot = |scope: &str| json!([{"id":"synthetic","scopeKey":scope}]);
        f.bridge.push_event("agents/snapshot", snapshot("71")).await;
        let consumer = f.activate("use-plan.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'planMode'];
export function apply(ctx) {
  const agent = ctx.agents.get('synthetic');
  globalThis.oldPlanAgent = agent;
  const plan = ctx.planMode;
  assert.throws(() => plan.get({id:'synthetic'}), TypeError);
  assert.throws(() => plan.set(agent, 1), TypeError);
  assert.deepEqual(plan.get(agent), {active:false});
  assert.equal(plan.set(agent, true), 'committed');
  assert.equal(plan.set(agent, true), 'noop');
  assert.equal(plan.set(agent, false), 'queued');
  assert.deepEqual(plan.get(agent), {active:true, pending:false});
  assert.equal(plan.set(agent, true), 'cancelled');
}
"#).await;
        f.scope = root;
        let outside = f.activate("outside.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) { assert.equal(ctx.get('planMode'), undefined); }
"#).await;
        f.dispose(&outside).await;
        f.scope.service_names.push("planMode".into());
        f.bridge.push_event("agents/snapshot", snapshot("72")).await;
        let stale = f.activate("stale.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.throws(() => ctx.planMode.set(globalThis.oldPlanAgent, true), TypeError);
  assert.throws(() => ctx.planMode.get(ctx.agents.get('synthetic')), {code:'PLAN_STATE_UNAVAILABLE'});
}
"#).await;
        assert_eq!(host.0.load(Ordering::SeqCst), 7);
        f.dispose(&stale).await;
        f.dispose(&consumer).await;
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
