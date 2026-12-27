//! Exercise both sides of provider registration with a synthetic agent roster.
//! Only the worker owns executable callbacks; the host sees descriptors and ids.
use super::*;

struct ProviderHost {
    fixture: std::sync::Weak<Fixture>,
    calls: std::sync::Mutex<Vec<(String, Value)>>,
}

#[async_trait]
impl JsHostServiceHandler for ProviderHost {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let reply = match service {
            "subagents/registerProvider" if params["provider"]["name"] == "native" => json!({
                "ok":false, "code":"DUPLICATE_PROVIDER", "message":"already registered by host"
            }),
            "subagents/registerProvider" if params["provider"]["name"] == "unsupported" => json!({
                "ok":false, "code":"UNSUPPORTED_CAPABILITY", "message":"continuation unavailable"
            }),
            "subagents/registerProvider" => json!({"ok":true}),
            "subagents/unregisterProvider" => Value::Null,
            _ => return None,
        };
        self.calls
            .lock()
            .unwrap()
            .push((service.into(), params.clone()));
        Some(Ok(reply))
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if !service.starts_with("subagents/") {
            return Ok(None);
        }
        self.calls
            .lock()
            .unwrap()
            .push((service.into(), params.clone()));
        let f = self.fixture.upgrade().unwrap();
        let run = &params["runId"];
        let reply = match service {
            "subagents/startProvider" if params["spec"]["provider"] == "local" => {
                json!({"childId":"free", "name":"helper", "local":true, "messageId":"accepted"})
            }
            "subagents/providerResult" if params["childId"] == "free" => {
                json!({"result":{"stopReason":"completed", "output":[]}})
            }
            "subagents/startProvider" => {
                let spec = &params["spec"];
                let request =
                    json!({"parent":spec["parent"], "prompt":spec["prompt"], "cwd":"/fixture"});
                let start = json!({"op":"start", "request":request, "runId":run});
                let handle = match f
                    .bridge
                    .call_worker_function(params["fnId"].as_str().unwrap(), vec![start], None)
                    .await
                {
                    Ok(handle) => handle,
                    Err((error, code)) => return Ok(Some(json!({"error":error, "code":code}))),
                };
                if spec["label"] == "collision" {
                    json!({"error":"child already exists", "code":"DUPLICATE_CHILD"})
                } else {
                    json!({"id":handle["id"], "childId":handle["id"], "name":"helper", "local":false})
                }
            }
            "subagents/providerResult" => f
                .bridge
                .call_worker_function(run.as_str().unwrap(), vec![json!({"op":"finish"})], None)
                .await
                .map_err(|e| e.0)?,
            _ => return Err(format!("unexpected provider operation: {service}")),
        };
        Ok(Some(reply))
    }
}

fn providers(extra: &[&str]) -> (Arc<Fixture>, Arc<ProviderHost>) {
    let mut f = Fixture::new();
    f.scope
        .service_names
        .extend(["subagents".into(), "agents".into()]);
    f.scope
        .service_names
        .extend(extra.iter().map(|s| s.to_string()));
    let f = Arc::new(f);
    let host = Arc::new(ProviderHost {
        fixture: Arc::downgrade(&f),
        calls: Default::default(),
    });
    f.bridge.add_host_service_handler(host.clone());
    (f, host)
}

#[tokio::test]
async fn provider_effect_is_exact_and_rolls_back_failed_registration() {
    isolated("subagent_providers::provider_effect_is_exact_and_rolls_back_failed_registration", async {
        let (f, host) = providers(&[]);
        let observer = f.activate("observer.mjs", r#"
export const inject = ['subagents'];
export function apply(ctx) {
  const events = globalThis.providerEvents = [];
  ctx.on('subagent/provider-added', p => {
    events.push('+' + p.name);
    if (p.name === 'broken') throw new Error('listener failed');
  });
  ctx.on('subagent/provider-removed', name => events.push('-' + name));
}
"#).await;
        let owner = f.activate("local.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['subagents'];
export function apply(ctx) {
  const s = ctx.subagents;
  const provider = {name:'local', inheritsParentContext:true,
    capabilities:{agentOptions:true,agentPreset:true,outputSchema:true,depthLimit:true}};
  assert.throws(() => s.registerProvider(provider), {code:'UNSUPPORTED_CAPABILITY'});
  provider.continuable = true;
  const {registerProvider} = ctx.get('subagents');
  assert.throws(() => registerProvider(provider), {code:'INACTIVE_EFFECT'});
  assert.equal(s.getProvider('local'), undefined);
  assert.throws(() => s.registerProvider({...provider,name:'native'}), {code:'DUPLICATE_PROVIDER'});
  assert.equal(s.getProvider('native'), undefined);
  assert.throws(() => s.registerProvider({...provider,name:'unsupported'}), {code:'UNSUPPORTED_CAPABILITY'});
  assert.equal(s.getProvider('unsupported'), undefined);
  assert.throws(() => s.registerProvider({...provider,name:'broken'}), /listener failed/);
  assert.equal(s.getProvider('broken'), undefined);
  const drop = s.registerProvider(provider);
  assert.equal(s.getProvider('local'), provider);
  assert.throws(() => s.registerProvider({...provider}), {code:'DUPLICATE_PROVIDER'});
  drop();
  assert.equal(s.getProvider('local'), undefined);
  const next = {...provider};
  s.registerProvider(next);
  drop();
  assert.equal(s.getProvider('local'), next);
  assert.deepEqual(s.list(), ['local']);
}
"#).await;
        f.dispose(&owner).await;
        let check = f.activate("removed.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['subagents'];
export function apply(ctx) {
  assert.equal(ctx.subagents.getProvider('local'), undefined);
  assert.deepEqual(globalThis.providerEvents, ['+broken','-broken','+local','-local','+local','-local']);
}
"#).await;
        let calls = host.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 8);
        assert_eq!(calls[0].1["provider"]["name"], "native");
        assert_eq!(calls[1].1["provider"]["name"], "unsupported");
        for pair in calls[2..].chunks_exact(2) {
            assert_eq!(pair[0].0, "subagents/registerProvider");
            assert_eq!(pair[0].1["provider"]["continuable"], true);
            assert_eq!(pair[1].0, "subagents/unregisterProvider");
            assert_eq!(pair[1].1, json!({"name":pair[0].1["provider"]["name"],"fnId":pair[0].1["fnId"]}));
        }
        assert_ne!(calls[4].1["fnId"], calls[6].1["fnId"]);
        f.dispose(&check).await;
        f.dispose(&observer).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn external_provider_runs_through_host_callbacks() {
    isolated("subagent_providers::external_provider_runs_through_host_callbacks", async {
        let (f, host) = providers(&[]);
        let owner = f.activate("external.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['subagents','agents'];
export function apply(ctx) {
  globalThis.releases = 0;
  const provider = globalThis.external = {
    name:'external', inheritsParentContext:false,
    capabilities:{agentOptions:true,agentPreset:false,outputSchema:false,depthLimit:true},
    agentRouteDefaults:{provider:'fixture',model:'fixture'},
    async start(request) {
      assert.equal(this, provider);
      assert.equal(request.parent, ctx.agents.get('root'));
      assert.equal(request.cwd, '/fixture');
      assert.equal(request.signal.aborted, false);
      return {id:'child', result:Promise.resolve({stopReason:'completed',output:request.prompt}),
        async dispose() { globalThis.releases++; }};
    },
  };
  ctx.subagents.registerProvider(provider);
}
"#).await;
        let registration = host.calls.lock().unwrap()[0].1.clone();
        let id = registration["fnId"].as_str().unwrap();
        let mut descriptor = registration["provider"].clone();
        assert_eq!(descriptor["agentRouteDefaults"], json!({"provider":"fixture","model":"fixture"}));
        assert_eq!(descriptor["capabilities"]["agentPreset"], false);
        assert!(descriptor.get("start").is_none());
        descriptor["registrationId"] = json!(id);
        f.bridge.push_event("agents/snapshot", json!([{"id":"root"}])).await;
        f.bridge.push_event("subagents/snapshot", json!({"providers":[descriptor]})).await;
        let consumer = f.activate("consumer.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents','subagents'];
export async function apply(ctx) {
  assert.equal(ctx.subagents.getProvider('external'), globalThis.external);
  const parent = ctx.agents.get('root');
  assert.equal(parent.id, 'root');
  const prompt = [{type:'text',text:'echo'}];
  const spec = {provider:'external', parent, prompt, label:'fixture', delivery:'caller',
    signal:new AbortController().signal, maxDepth:1};
  await assert.rejects(ctx.subagents.startActivation({...spec,parent:{id:'root'}}), {code:'UNAUTHORIZED'});
  const run = await ctx.subagents.startActivation(spec);
  assert.equal(run.childId, 'child');
  assert.deepEqual(await run.result, {stopReason:'completed',output:prompt});
  assert.equal(globalThis.releases, 1);
  // A handle exists, but the host refuses publication. The worker must release it too.
  await assert.rejects(ctx.subagents.startActivation({...spec,label:'collision'}), {code:'DUPLICATE_CHILD'});
  assert.equal(globalThis.releases, 2);
}
"#).await;
        f.dispose(&consumer).await;
        f.dispose(&owner).await;
        let calls = host.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 5);
        assert_eq!(calls[1].0, "subagents/startProvider");
        assert_eq!(calls[1].1["fnId"], id);
        assert_eq!(calls[1].1["spec"]["parent"], json!({"id":"root"}));
        assert_eq!(calls[2].0, "subagents/providerResult");
        assert_eq!(calls[2].1, json!({"childId":"child","runId":calls[1].1["runId"]}));
        assert_eq!(calls[3].0, "subagents/startProvider");
        assert_ne!(calls[1].1["runId"], calls[3].1["runId"]);
        assert_eq!(calls[4].0, "subagents/unregisterProvider");
        for retired in [id, calls[1].1["runId"].as_str().unwrap(), calls[3].1["runId"].as_str().unwrap()] {
            let error = f.bridge.call_worker_function(retired, vec![], None).await.unwrap_err();
            assert_eq!(error.1.as_deref(), Some("GONE"));
        }
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn entered_identity_blocks_both_provider_kinds() {
    isolated("subagent_providers::entered_identity_blocks_both_provider_kinds", async {
        let (f, host) = providers(&["sessions"]);
        let owner = f.activate("owners.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['subagents','sessions'];
export function apply(ctx) {
  // Reserve an id in the worker only, without opening a host writer.
  const data = {header:{id:'occupied'}, inheritedEventCount:0, isEmpty:true, seq:0,
    snapshotEvents:() => [], readonlyView:() => ({}), append() { assert.fail('unexpected write'); }};
  const session = globalThis.occupied = ctx.sessions.prepare(data, {mode:'create'});
  globalThis.detach = ctx.sessions.enter(session);
  const common = {inheritsParentContext:false,
    capabilities:{agentOptions:false,agentPreset:false,outputSchema:false,depthLimit:true}};
  globalThis.releases = 0;
  ctx.subagents.registerProvider({...common,name:'external',async start({signal}) {
    const conflict = ctx.sessions.get('occupied') !== undefined;
    const result = conflict ? Promise.resolve({stopReason:'completed',output:[]})
      : new Promise(resolve => { globalThis.finish = resolve; });
    return {id:'occupied', result,
      async dispose() { assert.equal(signal.aborted, conflict); globalThis.releases++; }};
  }});
  ctx.subagents.registerProvider({...common,name:'local',continuable:true,
    async start() { assert.fail('the host owns continuation'); }});
}
"#).await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"root"}])).await;
        let consumer = f.activate("conflicts.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents','subagents','sessions'];
export async function apply(ctx) {
  const spec = {parent:ctx.agents.get('root'), prompt:[{type:'text',text:'probe'}],
    label:'fixture', delivery:'caller', signal:new AbortController().signal, maxDepth:1};
  const start = options => ctx.subagents.startActivation({...spec,...options});
  await assert.rejects(start({provider:'external'}), {code:'DUPLICATE_CHILD'});
  assert.equal(globalThis.releases, 1);
  await assert.rejects(start({provider:'local',childId:'occupied'}), {code:'DUPLICATE_CHILD'});
  assert.equal(ctx.sessions.get('occupied'), globalThis.occupied);
  const run = await start({provider:'local',childId:'free'});
  assert.equal(run.childId, 'free');
  assert.equal(run.messageId, 'accepted');
  assert.deepEqual(await run.result, {stopReason:'completed',output:[]});
  // Reverse the race: an accepted external run blocks entry only until release.
  globalThis.detach();
  const pending = await start({provider:'external'});
  assert.throws(() => ctx.sessions.enter(globalThis.occupied), /already exists/);
  globalThis.finish({stopReason:'completed',output:[]});
  await pending.result;
  assert.equal(globalThis.releases, 2);
  const detach = ctx.sessions.enter(globalThis.occupied);
  assert.equal(ctx.sessions.get('occupied'), globalThis.occupied);
  detach();
}
"#).await;
        let calls = host.calls.lock().unwrap().clone();
        // No host start for an occupied reservation, no result for a refused handle.
        assert_eq!(calls.len(), 7);
        assert_eq!(calls[2].0, "subagents/startProvider");
        assert_eq!(calls[2].1["fnId"], calls[0].1["fnId"]);
        assert_eq!(calls[3].0, "subagents/startProvider");
        assert_eq!(calls[3].1["spec"]["childId"], "free");
        assert_eq!(calls[3].1["fnId"], calls[1].1["fnId"]);
        assert_eq!(calls[4].0, "subagents/providerResult");
        assert_eq!(calls[5].0, "subagents/startProvider");
        assert_eq!(calls[6].0, "subagents/providerResult");
        assert_eq!(calls[6].1, json!({"childId":"occupied","runId":calls[5].1["runId"]}));
        assert_eq!(calls[4].1, json!({"childId":"free","runId":calls[3].1["runId"]}));
        f.dispose(&consumer).await;
        f.dispose(&owner).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
