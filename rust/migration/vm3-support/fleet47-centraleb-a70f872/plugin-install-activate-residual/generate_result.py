#!/usr/bin/env python3
import hashlib, json, os, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/plugin-install-activate-residual')
COMMIT='a70f8725f89a66a9ba425bb05e98adaf4003fe28'

def sha(path):
    try: return hashlib.sha256(path.read_bytes()).hexdigest()
    except Exception: return None
def artifact(path,kind,description):
    p=ART/path
    row={'path':str(p),'kind':kind,'description':description}
    if p.exists():
        row['bytes']=p.stat().st_size; row['sha256']=sha(p)
    else: row['missing']=True
    return row

def defect(id,severity,title,classification,oracle,implementation,summary,command):
    return {
      'defectId':id,'severity':severity,'title':title,'fleet45_overlap':classification,'status':'open',
      'classificationReason':'implementation evidence at exact fleet47 commit still exhibits the same semantic gap; no product-source repair landed',
      'oracle':oracle,'implementation':implementation,'summary':summary,'reproduction':command
    }

defects=[
defect('PIM-001','critical','Discover tab composition absent','residual',
 [{'repo':'oracle','path':'packages/client/ui-plugin-market/src/client/index.ts','lines':'31-60','ref':'ctx.slots.inject/plugins.tab discover registration and pluginMarket/pluginRegistryProbe remotes'}],
 [{'repo':'candidate','path':'rust/apps/dsh-gpui/Cargo.toml','lines':'12-86','ref':'no dsh-client-ui-plugin-market dependency'},{'repo':'candidate','path':'rust/apps/dsh-gpui/src/plugin_manager.rs','lines':'13-36;777-826','ref':'plugin-manager imports and hard-coded official cards only'}],
 'Market crate exists in workspace but is not depended on or composed into the GPUI app, so plugins.tab cannot receive the oracle discover tab.',
 'grep -n dsh-client-ui-plugin-market exact-candidate -- rust/apps/dsh-gpui/Cargo.toml; grep -n PluginMarket exact-candidate -- rust/apps/dsh-gpui/src/plugin_manager.rs rust/apps/dsh-gpui/src/main.rs'),
defect('PIM-002','high','Install progress/log events absent','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1039-1046;1223-1258','ref':'progress and log forwarding'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'207-216;1047-1050;1790','ref':'on_output left None; only installing phase; install-log constant only declaration'}],
 'Package operations support callbacks but production manager never wires one; UI/backend receive no stream or terminal oracle log payload.',
 'exact-candidate grep PLUGIN_MANAGER_INSTALL_LOG_EVENT; inspect operation_options and install_bundle'),
defect('PIM-003','high','Cancellation cannot distinguish post-pnpm TooLate','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1104-1105;1135-1148','ref':'applying flag, post-exit cancellation settlement'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1056;1276-1293','ref':'applying false and no assignment true; immediate cancellation return'}],
 'Cancellation state machine remains a flag flip; applying can never become true, so post-pnpm cancellation incorrectly remains cancelable.',
 'exact-candidate grep applying and inspect cancel_install'),
defect('PIM-004','critical','Git/tarball install target resolution wrong','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1081-1090','ref':'infer target as sole before/after package delta'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1136-1159','ref':'fallback dependencies.keys().last()'},{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094c/operations.rs','lines':'927-1034','ref':'exact target validation only conditional on caller expected'}],
 'For registry/path specs without parsed names, install falls back to the last dependency key instead of the changed dependency, misrecording/misenabling targets.',
 'seed dependencies aaa-plugin and zzz-existing; install aaa-plugin by git/tarball without expected name and inspect resulting target'),
defect('PIM-005','high','Registry inspection collapses transport outcomes','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'663-674;897-925','ref':'accurate attempts and network/not-found classification'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'771;805-870','ref':'continue drops transport errors; nonzero/malformed collapsed to NotFound; bundle key presence test'}],
 'Per-registry failures are not accurately retained/classified and missing bundle metadata detection is weaker than oracle.',
 'probe a malformed/network-failing registry and compare listed attempts/classification'),
defect('PIM-006','critical','Removal lifecycle misses guards and post-remove publication','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1156-1187','ref':'stop-profile/bundle-in-use guards and remove publication/reload'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1308-1355','ref':'presence/removable check then disable/pnpm remove only'}],
 'Removal does not implement active-profile/bundle-in-use protections or oracle post-remove reload/publication semantics.',
 'remove an in-use bundle through remote removal and compare operation outcome'),
defect('PIM-007','high','listVersions ignores installed registry and truncates after detail failure','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'679-724','ref':'registryFor(name, registry) and detail-refusal propagation'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1407-1415;1487-1490;1516-1522','ref':'configured plan only; break then still Listed'}],
 'Updates can interrogate the wrong registry and a transport/detail failure becomes a truncated successful version list.',
 'install from mirror then list versions; inject detail refusal and inspect result'),
defect('PIM-008','critical','Registry update mutates before existence/bundle/compatibility precheck','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'727-766;853-875','ref':'checkRegistryUpdate preflight'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1570-1639;1672-1695','ref':'shape validation then HMR remove before install'}],
 'A newer but nonexistent/non-bundle/incompatible registry version can remove the working installed bundle before failure.',
 'point update at registry/version satisfying ordering but failing bundle existence/compatibility'),
defect('PIM-009','critical','Update progress/recovery semantics absent','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'746-807','ref':'checking/installing/removing/enabling states and recovery'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1534-1745;1792','ref':'no update-state emissions; constant declaration only'}],
 'No oracle update-state stream, Git reachability precheck, enable-failure cleanup, or previous-registry restore behavior exists.',
 'exact-candidate grep PLUGIN_MANAGER_UPDATE_STATE_EVENT and exercise a registry/git update failure'),
defect('PIM-010','high','Git spec-host preflight unreachable','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1000-1046','ref':'transport check before pnpm and failedAt spec-host'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs','lines':'52-75','ref':'helper exists'},{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'1093-1100','ref':'install proceeds directly to pnpm; no helper use'}],
 'The helper implementation is dead in production; unreachable spec hosts are not classified before pnpm.',
 'exact-candidate grep choose_git_transport_with'),
defect('PAM-D1','high','Live HMR activation not composed/usable','residual',
 [{'repo':'oracle','path':'packages/bundle/base/cordis.patch.yml','lines':'27-30','ref':'HMR composition'},{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1357-1366','ref':'hmr.reconcileProfile'}],
 [{'repo':'candidate','path':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','lines':'262-265','ref':'legacy HMR admission pending native factory'},{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'248-270;2169-2184','ref':'requires concrete native Hmr service or validates startup-only rows'}],
 'No native HMR factory is composed; legacy JS HMR cannot satisfy the Rust concrete service even if admitted.',
 'toggle an HMR-eligible plugin in a product profile and observe restart-needed/no live activation'),
defect('PAM-D2','high','Row enable result never reports overridden','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'937-946','ref':'post-write reread and overridden result'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'997-1015','ref':'write/reload then success return without reread'}],
 'Higher-priority composition can mask a patch write while the API reports success rather than overridden.',
 'layer an enabled override above profile patch, toggle row under HMR, inspect result/effective state'),
defect('PAM-D3','high','Management bundle protection can be bypassed','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1291-1293;1308-1317','ref':'management plugin/owner protection'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'876-963','ref':'no read-only/management gate in set_bundle_enabled'}],
 'Remote enablement writes can remove the bundle containing plugin-manager/HMR despite UI display-only read-only metadata.',
 'call set_bundle_enabled(false) for a management bundle'),
defect('PAM-D4','high','Bundle enable writes persist before semantic validation','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1278-1289','ref':'platform/compatibility/composed-row validation before write'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'895-947','ref':'manifest/patch presence only, then write_profile_bundles'}],
 'An incompatible or row-invalid bundle can be durably selected before discovery of invalid composition.',
 'attempt to enable a bundle with incompatible metadata or missing composed row'),
defect('PAM-D5','high','Plugin-contributed settings/config ledger not visible','residual',
 [{'repo':'oracle','path':'packages/client/ui-plugin-manager/src/client/config-ledger.ts','lines':'52-88','ref':'generic bundle/row/settings ledger population'},{'repo':'oracle','path':'packages/client/ui-plugin-manager/src/client/PluginManagerPage.tsx','lines':'725-731;848-854','ref':'rendered ledger entries'}],
 [{'repo':'candidate','path':'rust/apps/dsh-gpui/src/plugin_manager.rs','lines':'485;777-826;1406-1510','ref':'default ledger then hard-coded items and render matches'}],
 'Contributed plugin configuration surfaces are not populated into or rendered by the GPUI ledger.',
 'enable a plugin with contributed config and inspect Plugins configuration section'),
defect('PAM-D6','medium','Startup-only package resolution is not republished','residual',
 [{'repo':'oracle','path':'packages/boot/plugin-manager/src/index.ts','lines':'1326-1349','ref':'refreshPackages/publishAndReload in no-HMR flow'}],
 [{'repo':'candidate','path':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','lines':'248-270','ref':'no-HMR branch validates composition only; no package refresh'}],
 'After install/enable in startup-only mode, package resolution is not republished before restart-required reporting.',
 'install or enable in a no-HMR profile and inspect loader/package resolution before restart')]

def matrix():
    rows=[]
    for d in defects:
        rows.append({'surface':d['title'],'result':'fail','defect':d['defectId'],'classification':d['fleet45_overlap']})
    rows += [
      {'surface':'runtime manifest candidate and sha256 freshness','result':'pass','evidence':'binary-verification.json'},
      {'surface':'fleet45 mechanical drift comparison','result':'pass','evidence':'relevant-diff.txt and file-drift.txt'},
      {'surface':'bundle selection durable write path','result':'static-pass','note':'manager.rs 943-947 writes selection; runtime relaunch persistence not established'},
      {'surface':'row enablement durable patch write path','result':'static-pass','note':'manager.rs 997-1015 and patch.rs 347-439 write atomically; runtime relaunch persistence not established'}]
    return rows

def runtime_rows():
    actions=[]; launched=False; screenshots=[]
    p=ART/'runtime-actions.jsonl'
    if p.exists():
        for line in p.read_text(errors='replace').splitlines():
            try:
                row=json.loads(line); actions.append(row)
                if row.get('action')=='launched': launched=True
                if row.get('action')=='screenshot': screenshots.append(row)
            except Exception: pass
    return {'actions_tail':actions[-20:],'launched':launched,'screenshots':screenshots,
      'status':'runtime-probe-pending-or-blocked-by-shared-lock' if not launched else 'runtime-probe-launched',
      'lock_policy':'atomic mkdir /tmp/dsh47-runtime-lock; owner file contains lane and pid; never removed another lane owner'}

arts=[
 artifact('result.json','json','machine-readable result'),
 artifact('evidence.md','markdown','human-readable defect evidence'),
 artifact('commands.log','log','principal exact commands'),
 artifact('binary-verification.json','json','manifest/binary verification'),
 artifact('relevant-diff.txt','diff','fleet45 to fleet47 exact diff of key plugin files'),
 artifact('file-drift.txt','text','sha256 drift by key file'),
 artifact('candidate-key-excerpts.txt','source-excerpt','exact candidate numbered excerpts'),
 artifact('oracle-key-excerpts.txt','source-excerpt','oracle numbered excerpts'),
 artifact('key-grep.txt','grep','exact candidate key grep'),
 artifact('composition-ledger-grep.txt','grep','exact candidate composition/ledger grep'),
 artifact('market-ledger-grep.txt','grep','exact candidate market/dependency grep'),
 artifact('hmr-grep.txt','grep','exact candidate HMR grep'),
 artifact('gpui-plugin-manager-excerpts.txt','source-excerpt','GPUI composition excerpts'),
 artifact('runtime-actions.jsonl','jsonl','runtime action timestamps'),
 artifact('runtime-probe.stdout.log','log','runtime probe stdout'),
 artifact('runtime-probe.stderr.log','log','runtime probe stderr')]
for name in ['01-initial.png','02-plugins-panel.png','accessibility-window-elements.txt','before-package.json','before-cordis.patch.yml','after-open-package.json','after-open-cordis.patch.yml','final-package.json','final-cordis.patch.yml','gpui-stdout.log','gpui-stderr.log']:
    if (ART/name).exists(): arts.append(artifact(name,'runtime-evidence','runtime probe artifact'))

result={
 'lane':'plugin-install-activate-residual','candidate_commit':COMMIT,'central_commit':COMMIT,
 'fleet45_baseline_dir':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/plugin-install-activate-residual',
 'oracle':{'repo':'/Users/devin/repos/deepseek-harness','head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96','same_as_fleet45':True},
 'manifest':{'path':'/Users/devin/dsh-fleet47-runtime/build-manifest.json','candidate_commit':COMMIT,'built_at':'2026-11-29T06:54:46.166035+00:00','binary_sha256':{'dsh':'7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0','dsh-gpui':'4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d'}},
 'status':'fail','verdict':'fail_static_oracle_contract','defect_count':len(defects),'counts':{'fixed':0,'residual':16,'stale':0,'new':0},
 'changed_since_fleet45':{'summary':'manager.rs gained live Loader-backed inventory projection; other relevant implementation files are byte-identical or contain unrelated dependency additions. None of the 16 defects is closed.','evidence':'relevant-diff.txt; file-drift.txt'},
 'runtime':runtime_rows(),
 'pass_fail_matrix':matrix(),'defects':defects,'artifacts':arts,
 'cleanup':{'product_source_edited':False,'git_branch_switched':False,'commits_or_prs_created':False,'temp_profile':'/tmp/dsh47-plugin-install-activate-residual removed by runtime probe when it completes'},
 'notes':['Static row/bundle write paths are present, but truthful activation and runtime relaunch persistence are not proven.','Fleet45 conclusions were mechanically revalidated against exact candidate source, not copied blindly.']
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'wrote':str(ART/'result.json'),'defects':len(defects),'runtime':result['runtime']['status']}))
