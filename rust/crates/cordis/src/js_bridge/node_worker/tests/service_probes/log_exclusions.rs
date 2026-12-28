//! Synthetic eligibility facts only. Never mount Sessions, a contributor,
//! transport, or the original provider's log reader. Exercise the actual worker
//! projection; the Host fixture merely acknowledges the synchronous rule count.
#![cfg(unix)]
use super::*;

#[derive(Default)]
struct Counts {
    seen: std::sync::Mutex<Vec<Value>>,
    reject: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl JsHostServiceHandler for Counts {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "sessionLogDeepSeek/rules" {
            return None;
        }
        self.seen.lock().unwrap().push(params.clone());
        if self.reject.load(Ordering::SeqCst) {
            Some(Err("fixture refusal".into()))
        } else {
            Some(Ok(json!(true)))
        }
    }
}

fn projection(f: &mut Fixture, generation: &str) {
    f.scope = f
        .scope
        .clone()
        .with_service("sessionLogDeepSeek", json!({"generation":generation}));
}

async fn decision(f: &Fixture, facts: Value) -> Value {
    f.bridge
        .invoke_waterfall(
            "fixture-check",
            "sessionLogDeepSeek/check",
            facts,
            Value::Null,
            None,
        )
        .await
        .unwrap()
}

async fn check(f: &Fixture, generation: &str, purpose: Option<&str>, excluded: bool) {
    let mut facts = json!({"generation":generation,"sessionId":"synthetic"});
    if let Some(value) = purpose {
        facts["purpose"] = json!(value);
    }
    assert_eq!(
        decision(f, facts).await,
        json!({"generation":generation,"excluded":excluded})
    );
}

#[tokio::test]
async fn exclusion_rules_are_ordered_and_owned_by_the_calling_fiber() {
    isolated("log_exclusions::exclusion_rules_are_ordered_and_owned_by_the_calling_fiber",async {
        let mut f=Fixture::new();
        let host=Arc::new(Counts::default());
        f.bridge.add_host_service_handler(host.clone());
        let early=f.activate("waiting.mjs",r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('sessionLogDeepSeek'), undefined);
  globalThis.seenRules=[];
  globalThis.waiting=ctx.inject(['sessionLogDeepSeek'], scope=>{
    const service=scope.sessionLogDeepSeek;
    assert.equal(service.ctx,scope);
    assert.equal(scope.isolate('sessionLogDeepSeek').get('sessionLogDeepSeek'),undefined);
    assert.throws(()=>service.registerExclusion(null),TypeError);
    const predicate=facts=>{
      assert.ok(Object.isFrozen(facts));
      assert.deepEqual(facts, facts.purpose === undefined ? {sessionId:'synthetic'} : {sessionId:'synthetic',purpose:facts.purpose});
      seenRules.push('first');
      return facts.purpose==='private';
    };
    globalThis.one=service.registerExclusion(predicate);
    service.registerExclusion(predicate);
  });
}
"#).await;
        let initial=json!({"generation":"1","sessionId":"synthetic"});
        assert_eq!(decision(&f,initial.clone()).await,Value::Null);
        projection(&mut f,"1");
        f.bridge.push_event("sessionLogDeepSeek/provided",json!({"generation":"1"})).await;
        let second=f.activate("second.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  await waiting;
  assert.equal(typeof one,'function');
  ctx.sessionLogDeepSeek.registerExclusion(facts=>{
    seenRules.push('second');
    return facts.purpose==='quiet';
  });
  // A normal plugin listener must not participate in the private decision.
  ctx.on('sessionLogDeepSeek/check',()=>{ throw new Error('ordinary event invoked'); });
}
"#).await;
        check(&f,"1",Some("private"),true).await;
        check(&f,"1",None,false).await;
        check(&f,"1",Some("quiet"),true).await;
        let release=f.activate("release.mjs",r#"
import assert from 'node:assert/strict';
export async function apply() {
  assert.deepEqual(seenRules,['first','first','first','second','first','first','second']);
  const task=one();
  assert.equal(typeof task.then,'function');
  await task;
  await one();
}
"#).await;
        f.dispose(&release).await;
        check(&f,"1",Some("private"),true).await;
        f.dispose(&early).await;
        check(&f,"1",Some("private"),false).await;
        check(&f,"1",Some("quiet"),true).await;
        f.dispose(&second).await;
        check(&f,"1",Some("quiet"),false).await;
        assert_eq!(*host.seen.lock().unwrap(), [1,2,3,2,1,0].map(|count|json!({"generation":"1","count":count})));
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn exclusion_errors_and_invalid_replies_never_allow_contribution() {
    isolated("log_exclusions::exclusion_errors_and_invalid_replies_never_allow_contribution",async {
        let mut f=Fixture::new();
        let host=Arc::new(Counts::default());
        f.bridge.add_host_service_handler(host.clone());
        projection(&mut f,"15");
        let owner=f.activate("guard.mjs",r#"
export function apply(ctx) {
  const service=ctx.sessionLogDeepSeek;
  service.registerExclusion(facts=>{
    switch(facts.purpose){
      case 'throws': throw new Error('fixture diagnostic');
      case 'mutates': facts.purpose='invalid'; return false;
      case 'promise': return Promise.resolve(false);
      case 'reject': return Promise.reject(new Error('fixture rejection'));
      case 'missing': return undefined;
      case 'number': return 0;
      case 'changes': service.registerExclusion(()=>false); return false;
      default: return false;
    }
  });
}
"#).await;
        for purpose in ["throws","mutates","promise","reject","missing","number","changes"] {
            check(&f,"15",Some(purpose),true).await;
        }
        check(&f,"15",Some("ordinary"),false).await;
        for bad in [json!({}),json!({"generation":"14","sessionId":"synthetic"}),json!({"generation":"15","sessionId":null}),json!({"generation":"15","sessionId":"synthetic","purpose":9}),json!({"generation":"15","sessionId":"synthetic","unexpected":false})] {
            assert_eq!(decision(&f,bad).await,Value::Null);
        }
        host.reject.store(true,Ordering::SeqCst);
        let failed=f.activate("refusal.mjs",r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.throws(()=>ctx.sessionLogDeepSeek.registerExclusion(()=>false), /registration unavailable/);
}
"#).await;
        check(&f,"15",None,true).await;
        host.reject.store(false,Ordering::SeqCst);
        f.dispose(&failed).await;
        f.dispose(&owner).await;
        assert_eq!(*host.seen.lock().unwrap(), [1,2,3,1,0].map(|count|json!({"generation":"15","count":count})));
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn stale_exclusion_handles_cannot_affect_a_replacement_generation() {
    isolated(
        "log_exclusions::stale_exclusion_handles_cannot_affect_a_replacement_generation",
        async {
            let mut f = Fixture::new();
            let host = Arc::new(Counts::default());
            f.bridge.add_host_service_handler(host.clone());
            projection(&mut f, "9");
            let first = f
                .activate(
                    "first.mjs",
                    r#"
export function apply(ctx) {
  globalThis.old=ctx.sessionLogDeepSeek;
  old.registerExclusion(()=>true);
}
"#,
                )
                .await;
            check(&f, "9", None, true).await;
            for (op, id) in [("provided", "10"), ("disposed", "9"), ("provided", "9")] {
                f.bridge
                    .push_event(
                        &format!("sessionLogDeepSeek/{op}"),
                        json!({"generation":id}),
                    )
                    .await;
            }
            projection(&mut f, "10");
            let second = f
                .activate(
                    "replacement.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.throws(()=>old.registerExclusion(()=>true),/inactive provider/);
  ctx.sessionLogDeepSeek.registerExclusion(facts=>facts.purpose==='private');
}
"#,
                )
                .await;
            f.dispose(&first).await;
            check(&f, "10", None, false).await;
            check(&f, "10", Some("private"), true).await;
            assert_eq!(
                decision(&f, json!({"generation":"9","sessionId":"synthetic"})).await,
                Value::Null
            );
            f.bridge
                .push_event("sessionLogDeepSeek/disposed", json!({"generation":"10"}))
                .await;
            f.bridge
                .push_event("sessionLogDeepSeek/provided", json!({"generation":"10"}))
                .await;
            f.dispose(&second).await;
            let gone = f
                .activate(
                    "withdrawn.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) { assert.equal(ctx.get('sessionLogDeepSeek'),undefined); }
"#,
                )
                .await;
            assert_eq!(
                decision(&f, json!({"generation":"10","sessionId":"synthetic"})).await,
                Value::Null
            );
            assert_eq!(
                *host.seen.lock().unwrap(),
                ["9", "10"].map(|generation| json!({"generation":generation,"count":1}))
            );
            f.dispose(&gone).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
