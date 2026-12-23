//! Run the repository's nine CuaAccess methods unchanged in an isolated worker.
//! The provider never imports NativeClient, a permission store or a platform
//! helper. Its only dependencies are the in-memory fixtures below. The extra
//! rc.4 preference and session methods are not present in this repository class.
use super::*;

fn provider() -> String {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/experimental/cua/src/access.ts"
    ));
    let class = source.split_once("export class CuaAccess extends TypertRemoteService {")
        .expect("CuaAccess provider").1;
    // Node's type stripping cannot lower parameter properties or decorators.
    // Preserve the actual method bodies and replace only those TS bindings.
    let methods = class.split_once("super(ctx, 'cuaAccess')\n  }").unwrap().1
        .split_once("\n}\n").unwrap().0;
    assert_eq!(methods.matches("  @Remote\n").count(), 9);
    [SERVICE_BASE, DEPENDENCIES, &methods.replace("  @Remote\n", ""), "\n}\n", INSTALL].concat()
}

const DEPENDENCIES: &str = r#"
import assert from 'node:assert/strict';
// A narrow parser fixture, not a substitute for testing the upstream schemas.
const systemPermissions = { parse(value) {
  assert.equal(value.platform, 'darwin');
  assert.equal(typeof value.accessibility, 'boolean');
  assert.equal(typeof value.screenRecording, 'boolean');
  return value;
}};
const ApplicationIcon = Symbol();
const z = {
  string: () => String,
  record(k, v) {
    assert.equal(k, String); assert.equal(v, ApplicationIcon);
    return {parse(icons) { for (const icon of Object.values(icons)) assert.equal(typeof icon, 'string'); return icons; }};
  },
  literal: value => value,
  object: expected => ({parse(value) { assert.deepEqual(value, expected); return value; }}),
};
class CuaAccess extends TypertRemoteService {
  constructor(ctx, policy, control, permissionParameters) {
    super(ctx, 'cuaAccess');
    Object.assign(this, {policy, control, permissionParameters});
  }
"#;

const INSTALL: &str = r#"
export function apply(ctx) {
  const calls = globalThis.cuaFixture = [];
  const app = {id:'sample', name:'Synthetic', executablePath:'/synthetic/app'};
  const state = {allowedApps:[app], blockedApps:[], persistentAvailable:false};
  const policy = {
    async status() { return structuredClone(state); },
    async revoke(id) {
      assert.equal(id, app.id); state.allowedApps = []; state.blockedApps = [app];
    },
    async retryApproval(id) { assert.equal(id, app.id); state.blockedApps = []; },
  };
  const control = async (method, params) => {
    calls.push({method, params});
    switch (method) {
      case 'permissionStatus':
      case 'requestPermission':
        if (params.locale === 'fail') throw new Error('synthetic refusal');
        return {platform:'darwin', accessibility:false, screenRecording:false, helper:{pid:7}, parent:{pid:8}};
      case 'applicationIcons': return {'/synthetic/app':'fixture-icon'};
      case 'openPermissionSettings': return {opened:true};
      default: throw new Error('unexpected control method');
    }
  };
  new CuaAccess(ctx, policy, control, (method, permission, locale) => ({method, permission, locale}));
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const service = ctx.get('cuaAccess');
  assert.ok(service);
  const calls = globalThis.cuaFixture;
  assert.deepEqual(service.ptcConfiguration(), {persistent:false, writable:false});
  await assert.rejects(service.enablePersistentPtc(), /no editable profile entry/);
  const initial = await service.applications();
  assert.equal(initial.allowedApps[0].id, 'sample');
  assert.equal(calls.length, 0);
  await service.revoke('sample');
  assert.deepEqual((await service.applications()).blockedApps, initial.allowedApps);
  assert.deepEqual(await service.applicationIcons(), {'/synthetic/app':'fixture-icon'});
  assert.deepEqual(calls.pop(), {method:'applicationIcons', params:{paths:['/synthetic/app']}});
  await service.retryApproval('sample');
  assert.deepEqual(await service.applications(), {allowedApps:[], blockedApps:[], persistentAvailable:false});
  assert.deepEqual(await service.applicationIcons(), {});
  assert.equal(calls.length, 0);
  const observed = await service.systemStatus();
  assert.equal(observed.screenRecording, false);
  assert.deepEqual(calls.pop(), {method:'permissionStatus', params:{}});
  assert.deepEqual(await service.requestPermission('screenRecording', 'fr'), observed);
  assert.deepEqual(calls.pop(), {method:'requestPermission',
    params:{method:'requestPermission', permission:'screenRecording', locale:'fr'}});
  await assert.rejects(service.requestPermission('accessibility', 'fail'), /synthetic refusal/);
  await service.openSettings('accessibility', 'de');
  assert.deepEqual(calls.pop(), {method:'openPermissionSettings',
    params:{method:'openPermissionSettings', permission:'accessibility', locale:'de'}});
  assert.deepEqual((await service.applications()).allowedApps, []);
  globalThis.checkedCua = true;
}
"#;

#[tokio::test]
async fn real_service_calls_stay_with_the_synthetic_policy() {
    isolated("cua_access::real_service_calls_stay_with_the_synthetic_policy", async {
        let f = Fixture::new();
        let owner = f.activate("cua-provider.mts", &provider()).await;
        let caller = f.activate("cua-consumer.mjs", CONSUMER).await;
        f.dispose(&caller).await;
        f.dispose(&owner).await;
        let after = f.activate("cua-withdrawn.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(globalThis.checkedCua, true);
  assert.equal(ctx.get('cuaAccess'), undefined);
}
"#).await;
        f.dispose(&after).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
