//! Compiled in app-boot: use the real native manager, not the Cordis mock host.
use super::*;
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec};
use std::{fs, time::Duration};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn worker_provider_round_trip_through_native_manager() {
    // Both the native process and its Node worker must see only the fixture home.
    const CHILD: &str = "DSH_NATIVE_PROVIDER_PROBE";
    let module = module_path!().split_once("::").unwrap().1;
    let test = format!("{module}::worker_provider_round_trip_through_native_manager");
    if std::env::var(CHILD).as_deref() == Ok(test.as_str()) {
        tokio::time::timeout(Duration::from_secs(40), round_trip())
            .await
            .expect("provider callback round trip stalled");
        fs::write("completed", test).unwrap();
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", &test])
        .env_clear()
        .env(CHILD, &test)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .current_dir(home.path())
        .kill_on_drop(true);
    for var in ["HOME", "USERPROFILE", "DSH_HOME", "TMPDIR", "TMP", "TEMP"] {
        child.env(var, home.path());
    }
    let status = tokio::time::timeout(Duration::from_secs(55), child.status())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success(), "provider probe failed: {status}");
    assert_eq!(
        fs::read_to_string(home.path().join("completed")).unwrap(),
        test
    );
}

async fn round_trip() {
    let home = std::env::current_dir().unwrap();
    let (service, agents, parent) =
        super::super::subagent_service::tests::service_with_registry(&home.join("sessions")).await;
    let bridge = Arc::new(NodeJsBridge::default());
    service.install_provider_bridge(bridge.as_ref());
    install_agent_plane_bridge(&bridge, agents, service.clone(), None, None, None, None);
    let mut scope = EvalScope::new().with_cwd(&home).with_dsh_home(&home);
    scope
        .service_names
        .extend(["agents".into(), "subagents".into()]);
    let activate = async |file: &str, source: &str| {
        let path = home.join(file);
        fs::write(&path, source).unwrap();
        bridge
            .activate_plugin(&JsPluginSpec::new(file, path.to_string_lossy()), &scope)
            .await
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .activation_id
    };
    let owner = activate(
        "provider.mjs",
        r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'subagents'];
export function apply(ctx) {
  const probe = globalThis.probe = { releases: 0 };
  // The host runs a local backend's children; the plugin only names it.
  ctx.subagents.registerProvider({
    name:'local', continuable:true, inheritsParentContext:false,
    capabilities:{agentOptions:true, agentPreset:true, outputSchema:true, depthLimit:true},
    async start() { assert.fail('the host owns continuation'); },
  });
  ctx.subagents.registerProvider({
    name: 'fixture', inheritsParentContext: false,
    capabilities: {agentOptions:true, agentPreset:true, outputSchema:true, depthLimit:true},
    async start(request) {
      assert.equal(request.parent, ctx.agents.get('parent'));
      assert.equal(request.signal.aborted, false);
      assert.equal(request.cwd, process.cwd());
      assert.deepEqual(request.prompt, [{type:'text',text:'probe'}]);
      return {
        id: 'fixture-child',
        result: new Promise(resolve => { probe.finish = resolve; }),
        async dispose() { probe.releases++; },
      };
    },
  });
}
"#,
    )
    .await;
    assert!(
        service
            .provider_names()
            .iter()
            .any(|name| name == "fixture")
    );
    // Hydration is asynchronous at worker boot. Order the real roster before start.
    bridge
        .push_event("agents/snapshot", json!([agent_facts(&parent)]))
        .await;
    let caller = activate(
        "caller.mjs",
        r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'subagents'];
export async function apply(ctx) {
  const run = globalThis.probe.run = await ctx.subagents.startActivation({
    provider:'fixture', parent:ctx.agents.get('parent'), delivery:'caller', label:'probe',
    cwd:process.cwd(), prompt:[{type:'text',text:'probe'}], signal:new AbortController().signal,
  });
  assert.equal(run.childId, 'fixture-child');
  assert.equal(run.messageId, undefined);
  const local = await ctx.subagents.startActivation({
    provider:'local', parent:ctx.agents.get('parent'), delivery:'caller', label:'local',
    cwd:process.cwd(), prompt:[{type:'text',text:'probe'}], signal:new AbortController().signal,
  });
  assert.equal(typeof local.messageId, 'string');
  const { stopReason, output } = await local.result;
  assert.equal(stopReason, 'completed');
  assert.equal(output[0].text, 'done');
  await local.dispose();
  await local.dispose();
  const native = await ctx.subagents.startActivation({
    provider:'spawn', parent:ctx.agents.get('parent'), delivery:'caller', label:'native',
    prompt:[{type:'text',text:'probe'}], signal:new AbortController().signal,
  });
  assert.deepEqual(Object.keys(native).sort(), ['childId','dispose','messageId','name','result']);
  assert.equal(typeof native.childId, 'string');
  assert.equal((await native.result).stopReason, 'completed');
  await native.dispose();
  const late = new AbortController();
  late.abort(new Error('changed my mind'));
  await assert.rejects(ctx.subagents.startActivation({
    provider:'spawn', parent:ctx.agents.get('parent'), delivery:'caller', label:'late',
    prompt:'probe', signal:late.signal,
  }), /changed my mind/);
}
"#,
    )
    .await;
    // Hold the result open until the host has published the exact child.
    let snapshot = service.mirror_snapshot();
    let children = snapshot["children"].as_array().unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["childId"], "fixture-child");
    assert_eq!(children[0]["parentId"], "parent");
    let finish = activate(
        "finish.mjs",
        r#"
import assert from 'node:assert/strict';
export async function apply() {
  const probe = globalThis.probe;
  assert.equal(probe.releases, 0);
  const response = {stopReason:'completed', output:[{type:'text',text:'ok'}], structured:{ok:true}};
  probe.finish(response);
  assert.deepEqual(await probe.run.result, response);
  await probe.run.dispose();
  await probe.run.dispose();
  assert.equal(probe.releases, 1);
}
"#,
    )
    .await;
    assert!(service.children_snapshot().is_empty());
    // A resident native member is not a tree root. Its fixture composer uses
    // ReplyModel only. Draining this member must leave its sibling running.
    let receipt = service
        .start_activation(
            parent.clone(),
            json!({
                "provider":"spawn", "prompt":"fixture", "label":"resident"
            }),
        )
        .await
        .unwrap();
    let member = service
        .exact_live_by_id(receipt["id"].as_str().unwrap())
        .unwrap();
    let pending = activate(
        "pending.mjs",
        r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'subagents'];
export async function apply(ctx) {
  const state = globalThis.drainProbe = {starts:0, releases:0};
  const root = ctx.agents.get('parent');
  state.start = () => ctx.subagents.startActivation({
    provider:'pending', parent:root, delivery:'caller', label:'pending',
    cwd:process.cwd(), prompt:[{type:'text',text:'pending'}], signal:new AbortController().signal,
  });
  ctx.subagents.registerProvider({
    name:'pending', inheritsParentContext:false,
    capabilities:{agentOptions:true, agentPreset:true, outputSchema:true, depthLimit:true},
    async start({signal}) {
      assert.equal(++state.starts, 1, 'a closing tree must reject before dispatch');
      const result = new Promise(resolve => {
        signal.addEventListener('abort', () => {
          // Keep the original run live until admission answers the reentrant start.
          state.start().then(() => { state.refusal = 'accepted'; }, error => {
            state.refusal = error.code;
          }).finally(() => resolve({stopReason:'aborted', output:[]}));
        }, {once:true});
      });
      return {id:'pending-child', result, async dispose() { state.releases++; }};
    },
  });
  state.run = await state.start();
}
"#,
    )
    .await;
    service.drain_descendants(member.clone()).await.unwrap();
    assert!(Arc::ptr_eq(
        &member,
        &service.exact_live_by_id(member.id().as_str()).unwrap()
    ));
    assert!(
        service
            .children_snapshot()
            .iter()
            .any(|link| link.child_id == "pending-child")
    );
    let drain = activate(
        "drain.mjs",
        r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'subagents'];
export async function apply(ctx) {
  const state = globalThis.drainProbe;
  assert.equal(state.releases, 0);
  await ctx.subagents.drainDescendants([ctx.agents.get('parent')]);
  assert.equal(state.refusal, 'DRAINING');
  assert.equal(state.releases, 1);
  assert.equal((await state.run.result).stopReason, 'aborted');
  await assert.rejects(state.start(), {code:'DRAINING'});
  assert.equal(state.starts, 1);
}
"#,
    )
    .await;
    assert!(service.children_snapshot().is_empty());
    assert!(service.exact_live_by_id(member.id().as_str()).is_err());
    for id in [drain, pending, finish, caller, owner] {
        let report = bridge.dispose_plugin(&id).await.unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }
    assert_eq!(service.provider_names(), ["spawn"]);
    bridge.shutdown().await.unwrap();
}
