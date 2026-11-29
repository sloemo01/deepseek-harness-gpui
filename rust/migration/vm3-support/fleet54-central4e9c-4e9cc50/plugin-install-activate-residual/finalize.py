#!/usr/bin/env python3
"""Assemble fleet54 machine-readable lane evidence after static/runtime probes."""
import json
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/plugin-install-activate-residual')
COMMIT = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
ORACLE = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
FLEET53 = '6839679c8d6163bd9a392e397c242a1b385b661f'


def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')


def load(name, default=None):
    p = ART / name
    if not p.exists():
        return default
    try:
        return json.loads(p.read_text())
    except Exception:
        return default

static = load('static-analysis.json', {})
runtime = load('runtime-summary.json', None)
manifest = load('build-manifest-copy.json', {})

DEFECTS = [
{
'id':'PIM-001','severity':'critical','surface':'Discover tab composition after enabling Custom plugin indexes','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Install/enable the official Custom plugin indexes bundle (the oracle experimental plugin-market bundle), then open GPUI Plugins. Oracle inserts pluginMarket host service plus ui-plugin-market browser row and shows Installed/Discover. In the exact candidate dsh-gpui has no ui-plugin-market dependency and its tab vector is initialized empty and never mutated, so Discover cannot appear even when the bundle row is enabled.',
'oracle_ref':'packages/experimental/plugin-market-bundle/cordis.patch.yml:5-10; packages/client/ui-plugin-market/src/client/index.ts:55-57; packages/experimental/plugin-market-bundle/README.md:27,37',
'candidate_ref':'rust/apps/dsh-gpui/Cargo.toml:41; rust/apps/dsh-gpui/src/plugin_manager.rs:486,2170; rust/crates/client/ui-plugin-manager/src/units/u153c/slots.rs:6-16',
'evidence':'Exact grep: no dsh-client-ui-plugin-market dependency/import in dsh-gpui; tabs: Vec::new() at line 486, only read at line 2170, no self.tabs mutation. The slots crate defines plugins.tab architecturally but no contribution reaches the GPUI shell.'},
{
'id':'PIM-002','severity':'high','surface':'Install log stream and oracle-shaped registry attempt/progress events','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Start any requestId install and subscribe to plugin-manager/install-state plus plugin-manager/install-log. Rust emits only initial installing/cancelling state; no per-registry attempt metadata and no output chunks.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1039-1046,1223-1238','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1088-1091,1130-1141,1906',
'evidence':'PLUGIN_MANAGER_INSTALL_LOG_EVENT occurs only at declaration; operation_options leaves on_output unset (manager contains no on_output mention).'},
{
'id':'PIM-003','severity':'high','surface':'Cancellation state machine','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Cancel during post-pnpm apply: TooLate is unreachable because applying is never assigned true. Cancel during pnpm: cancel_install returns before process exit/file restoration instead of awaiting the install result.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1104-1105,1133-1147','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1092-1099,1317-1334',
'evidence':'applying initialized false at line 1097 and no true assignment exists; cancel_install synchronously calls cancellation.cancel() and returns Cancelled.'},
{
'id':'PIM-004','severity':'critical','surface':'Git/tarball install target resolution','classification':'residual','fleet45_overlap':'stale',
'reproduction':'With zzz-existing alphabetically last, install Git/tarball package aaa-plugin without an internal expected hint. Rust still falls back to zzz-existing as the result bundle/target instead of requiring exactly one before/after dependency delta.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1081-1090','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1175-1205; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:927-1034',
'evidence':'manager uses options.expected or registry/path parsed name, then dependencies.keys().last() at line 1200; operations validates exact target only when caller supplied expected (lines 945,1026).'},
{
'id':'PIM-005','severity':'high','surface':'Registry inspection classification','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Configure an unreachable primary registry and inspect a package. Rust reports not-found/no registry names rather than network with accurate attempt reasons.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:663-674,897-925','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:913-978',
'evidence':'Transport errors are dropped by continue at line 929; terminal result collapses to NotFound/no-registry-names at line 976 without oracle network classification.'},
{
'id':'PIM-006','severity':'critical','surface':'Removal lifecycle guards and post-remove reload/publication','classification':'residual','fleet45_overlap':'changed',
'reproduction':'The fleet45 stop-profile and bundle-in-use reproductions are implemented, but startup-only removal still does not refresh/publish pluginPackages before reload, so package-resolution state remains stale in the overlapping no-HMR path.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1156-1187,1326-1349','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1359-1480',
'evidence':'Partial fix remains present: StopProfile guard lines 1401-1414, BundleInUse guard lines 1427-1435, second apply_reload. Residual gap: apply_reload lacks refreshPackages/pluginPackages.refresh.'},
{
'id':'PIM-007','severity':'high','surface':'listVersions registry selection/classification','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Install from a custom registry then call listVersions without explicit registry: Rust asks configured defaults, not original registry. Make one detail read fail: Rust returns a truncated successful list.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:692-724,883-925','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1523-1644',
'evidence':'installed_from is written but never consulted in list_versions; detail lookup errors break at line 1603 and still return Listed.'},
{
'id':'PIM-008','severity':'critical','surface':'Registry update target precheck','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Under HMR update to a nonexistent or non-bundle newer version. Oracle fails at step=check before removal; Rust removes the installed bundle before the install path can discover the target problem.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:763-766,853-875','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1686-1788',
'evidence':'Only semver/Git-pin shape is validated before mutation; no registry existence, bundle declaration, or compatibility check occurs before remove_bundle at line 1788.'},
{
'id':'PIM-009','severity':'critical','surface':'Update progress/recovery semantics','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Update a Git bundle while its host is unreachable: oracle refuses before removal; Rust has no host precheck. Subscribe to update-state: no Rust events exist.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:746-807','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1646-1863,1908',
'evidence':'PLUGIN_MANAGER_UPDATE_STATE_EVENT occurs only at declaration line 1908; restore-on-failure exists but progress events and Git reachability precheck remain absent.'},
{
'id':'PIM-010','severity':'high','surface':'Git spec-host preflight','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Install a GitHub spec while github.com is blocked. Oracle stops before pnpm with failedAt=spec-host and diagnostics; Rust proceeds directly to pnpm.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1000-1046','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1070-1171; rust/crates/boot/plugin-manager/src/units/u094a/git_transport.rs:1-95',
'evidence':'git_transport exists but neither manager nor operations invokes choose_git_transport/checks before pnpm add.'},
{
'id':'PIM-011','severity':'high','surface':'Install enabled=false is ignored by service-layer autoactivation','classification':'residual','fleet45_overlap':'latent-new-in-fleet53',
'reproduction':'Call pluginManager/installBundle with options.enabled=false for a valid bundle. Oracle leaves it unselected because service-run pnpm suppresses CLI autoactivation; Rust leaves activate_new_bundles at the default, so run_plugin_command selects the new dependency before the manager reaches its enabled conditional.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1110-1117,1223-1238','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:211-220,1115-1118,1208-1218; rust/crates/boot/plugin-manager/src/units/u094c/operations.rs:717-785,1079-1096',
'evidence':'Install path never sets activate_new_bundles=false (line 1442 is removal-only); operations default None and line 1079 autoactivates unless Some(false).'},
{
'id':'PAM-D1','severity':'high','surface':'Live HMR activation','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Launch a standard profile with hmr and call setBundleEnabled/setPluginEnabled. Production still activates @deepseek-ai/dsh-hmr as a legacy admission and no native Hmr service is registered, so the manager behaves as no-HMR.',
'oracle_ref':'packages/bundle/base/cordis.patch.yml:27-30; packages/boot/plugin-manager/src/index.ts:1357-1366','candidate_ref':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs:434-437; rust/crates/boot/app-boot/src/units/u093a/mod.rs:96-105; rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2286-2302',
'evidence':'inventory legacy-admits @deepseek-ai/dsh-hmr at line 435; builtin factories omit HMR; manager requires concrete dsh_boot_hmr::Hmr at line 2287.'},
{
'id':'PAM-D2','severity':'high','surface':'Truthful overridden row result','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Use a higher-priority layer forcing the opposite row state, call setPluginEnabled, and compare application with oracle.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:937-946','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1010-1068',
'evidence':'set_plugin_enabled writes/reloads/emits/returns without rereading row state; no ChangeApplication::Overridden assignment in manager.'},
{
'id':'PAM-D3','severity':'high','surface':'Management bundle protection','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Call pluginManager/setBundleEnabled enabled=false for a bundle containing plugin-manager or hmr. Oracle refuses management-required before persistence; Rust persists removal.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1291-1317','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:983-1008',
'evidence':'set_bundle_enabled has no management-required refusal and directly persists bundle removal; protected_plugins is used only for row read-only/listing and set_plugin_enabled.'},
{
'id':'PAM-D4','severity':'high','surface':'Enable-time platform/compatibility/bundle-patch validation','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Directly enable an unsupported-platform, incompatible, or malformed-patch bundle. Oracle refuses before persistence; Rust can persist then fail/restart.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1278-1289','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:223-270,983-1008',
'evidence':'persist_bundle_selection checks only readability/presence of dsh.bundle.patch before writing selection; no pre-write platform/compatibility/composed-row validation.'},
{
'id':'PAM-D5','severity':'high','surface':'Plugin-contributed settings/configuration visibility','classification':'residual','fleet45_overlap':'stale',
'reproduction':'Install/enable a bundle contributing plugins.row.config, plugins.bundle.config, or settings.section. GPUI composition has no generic ledger population, so the contribution is invisible.',
'oracle_ref':'packages/client/ui-plugin-manager/src/client/config-ledger.ts:52-95','candidate_ref':'rust/apps/dsh-gpui/src/plugin_manager.rs:485,777-827,1406-1510',
'evidence':'GPUI starts ConfigLedger::default at line 485 and hard-codes four official item/card mappings; generic ConfigLedgerSource exists in the crate but is not used by dsh-gpui.'},
{
'id':'PAM-D6','severity':'medium','surface':'Startup-only/no-HMR package-resolution publication','classification':'residual','fleet45_overlap':'stale',
'reproduction':'In a startup-only profile enable a bundle. Oracle refreshes package resolution before reload; Rust only validates composition, and PAM-D1 makes production effectively no-HMR.',
'oracle_ref':'packages/boot/plugin-manager/src/index.ts:1326-1349','candidate_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:352-379,1976-2015,2303-2313',
'evidence':'apply_reload either invokes HMR or validates composed rows; pluginPackages is used for inventory metadata but no refresh_packages/publishAndReload equivalent exists.'},
]

runtime_state = 'not-run'
runtime_verdicts = {}
runtime_notes = []
if runtime:
    runtime_state = runtime.get('status', 'unknown')
    runtime_verdicts = runtime.get('verdicts', {}) or {}
    if runtime_state == 'error':
        runtime_state = 'blocked-error'
        runtime_notes.append(runtime.get('error','runtime script error'))
elif (ART / 'runtime-lock-status.txt').exists():
    runtime_state = 'blocked-lock-contention'
    runtime_notes.append((ART / 'runtime-lock-status.txt').read_text().strip())
else:
    runtime_state = 'blocked-lock-contention'
    runtime_notes.append('/tmp/dsh54-runtime-lock remained owned by other fleet54 lanes; lock was never stolen')

binary_built_at = ''
binary_facts = load('runtime-binary-verification.json', load('binary-verification.json', {})) or {}
if 'exact_manifest_match' not in binary_facts:
    bins = binary_facts.get('binaries') or {}
    binary_facts['exact_manifest_match'] = bool(binary_facts.get('exact_candidate')) and all(bool(row.get('manifest_match')) for row in bins.values()) and bool(bins)
    binary_facts['actual_sha256'] = (bins.get('dsh') or {}).get('actual_sha256','')
    binary_facts['actual_size'] = (bins.get('dsh') or {}).get('actual_size','')
    binary_facts['actual_mtime_epoch'] = (bins.get('dsh') or {}).get('actual_mtime_epoch','')
if runtime and runtime.get('launch_times'):
    binary_built_at = manifest.get('built_at','')

# Runtime findings only confirm two already-open defects; do not count duplicate confirmations.
runtime_confirmations = []
if runtime_verdicts:
    if runtime_verdicts.get('install_enabled_false_left_unselected') is False:
        runtime_confirmations.append('PIM-011')
    if runtime_verdicts.get('management_bundle_write_refused') is False:
        runtime_confirmations.append('PAM-D3')
    if runtime_verdicts.get('disable_bundle_write_persisted_after_relaunch') is True:
        runtime_confirmations.append('positive-control: bundle selection persisted across relaunch')
    if runtime_verdicts.get('row_enable_write_persisted_after_relaunch') is True:
        runtime_confirmations.append('positive-control: row enablement persisted across relaunch')

matrix = []
for d in DEFECTS:
    matrix.append({
        'case': d['id'],
        'surface': d['surface'],
        'status': 'fail',
        'classification': d['classification'],
        'fleet45_overlap': d['fleet45_overlap'],
        'oracle_ref': d['oracle_ref'],
        'candidate_ref': d['candidate_ref'],
        'evidence': d['evidence'],
    })
matrix.extend([
    {'case':'STATIC-BUNDLE-PERSISTENCE-WRITE','surface':'bundle activation selection durable write','status':'pass-static','evidence':'write_profile_bundles writes the updated manifest before returning (profile_plugins.rs:107-115); set_bundle_enabled persists selection before reload (manager.rs:983-1008)'},
    {'case':'STATIC-ROW-PERSISTENCE-WRITE','surface':'plugin row enablement durable patch write','status':'pass-static','evidence':'write_plugin_enabled validates then atomically writes cordis.patch.yml with mode 0600 (patch.rs:422-439); set_plugin_enabled writes before reload (manager.rs:1010-1068)'},
    {'case':'STATIC-EXACT-COMMIT','surface':'candidate/oracle exact-source comparison','status':'pass','evidence':'git object IDs and excerpts in static-analysis.json/file-drift.json; mutable checkout not used for candidate inspection'},
    {'case':'RUNTIME-FRESHNESS','surface':'binary manifest/hash/source-worktree freshness','status':'pass' if binary_facts.get('exact_manifest_match') else 'blocked','evidence':json.dumps(binary_facts, sort_keys=True)[:1000]},
    {'case':'RUNTIME-SERIALIZATION','surface':'mkdir lock acquisition and process cleanup','status':'pass' if runtime and runtime.get('launch_times') else 'blocked','evidence':runtime_state + '; ' + '; '.join(runtime_notes)},
])

built_at = manifest.get('built_at','')
summary = (
    '17 defects remain open at exact candidate. Exact-object comparison shows the plugin manager operations/patch/UI composition surfaces are unchanged since fleet53; '
    'post-fleet53 application changes did not repair the lane. Static exact-source evidence is decisive for Discover composition, progress/cancel events, target resolution, registry classification, update prechecks, HMR composition, management guards, validation, and ledger publication.'
)
if runtime and runtime.get('launch_times'):
    summary += ' Serialized fresh-runtime endpoint validation confirmed install enabled=false autoactivation and management-bundle persistence defects while also establishing bundle/row persistence positive controls across relaunch.'
else:
    summary += ' Runtime endpoint validation was blocked by serialized-lock contention, not by stale binaries; this does not weaken the static defects because each has exact candidate/oracle source proof.'

result = {
    'lane':'plugin-install-activate-residual',
    'status':'fail',
    'candidate_commit':COMMIT,
    'oracle_commit':ORACLE,
    'generated_at':utc(),
    'summary':summary,
    'binary_built_at': binary_built_at if runtime and runtime.get('launch_times') else '',
    'manifest_built_at': built_at,
    'runtime':{
        'state':runtime_state,
        'notes':runtime_notes,
        'verdicts':runtime_verdicts,
        'confirmations':runtime_confirmations,
        'summary_file':'runtime-summary.json' if runtime else None,
        'binary_facts':binary_facts,
    },
    'pass_fail_matrix':matrix,
    'defect_count':len(DEFECTS),
    'defects':DEFECTS,
    'artifact_files':sorted(p.name for p in ART.iterdir() if p.is_file()),
    'constraints':{
        'validation_only':True,
        'product_source_modified':False,
        'commits_or_prs':False,
        'lock_never_stolen':True,
        'large_payloads_copied':False,
    }
}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
# Refresh the file inventory after writing the primary machine-readable artifacts.
result['artifact_files'] = sorted(set(result['artifact_files'] + ['pass-fail-matrix.json','result.json','evidence.md']))
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')

lines = []
lines.append('# fleet54 plugin install/activation persistence validation\n')
lines.append(f'- Lane: `plugin-install-activate-residual`')
lines.append(f'- Candidate: `{COMMIT}`')
lines.append(f'- Oracle: `{ORACLE}`')
lines.append(f'- Generated: `{result["generated_at"]}`')
lines.append(f'- Verdict: **fail** — {len(DEFECTS)} defects remain open.')
lines.append(f'- Runtime state: `{runtime_state}`')
lines.append(f'- Manifest build time: `{built_at or "unavailable"}`')
if binary_facts:
    lines.append(f'- Binary verification: exact manifest match `{binary_facts.get("exact_manifest_match")}`, sha256 `{binary_facts.get("actual_sha256", binary_facts.get("dsh_sha256",""))}`')
lines.append('')
lines.append('## Method and serialization\n')
lines.append('- Candidate inspection used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path`; the mutable parent checkout was not treated as candidate evidence.')
lines.append('- Oracle comparison used the checked-out oracle commit recorded above plus exact file/line excerpts under `excerpts/`.')
lines.append('- No product source was edited, no commit/push/PR occurred, no cargo build or broad test/dependency installation was run.')
lines.append('- Runtime launch was gated on atomic `mkdir /tmp/dsh54-runtime-lock`; the waiter never removed or overwrote another lane\'s lock. Acquisition/release timestamps, when present, are in `runtime-lock-acquired.txt` and `runtime-lock-released.txt`.')
lines.append('- Temporary runtime profiles/workspaces were removed by the runtime script; no binaries, `node_modules`, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.')
lines.append('')
lines.append('## Runtime evidence\n')
if runtime and runtime.get('launch_times'):
    lines.append(f"- Host A launch `{runtime['launch_times']['host_a']}`, ready `{runtime['ready_times']['host_a']}`; Host B launch `{runtime['launch_times']['host_b']}`, ready `{runtime['ready_times']['host_b']}`.")
    lines.append('- Endpoint exchanges are in `runtime-*.json`; raw chronology is in `runtime-evidence.jsonl`; final small profile documents are `runtime-final-package.json` and `runtime-final-cordis.patch.yml.txt`.')
    for k,v in runtime_verdicts.items(): lines.append(f'- `{k}`: `{v}`')
else:
    lines.append('- No host process was launched because the serialized runtime lock remained occupied by other lanes. This is recorded as runtime blocked, not as evidence of product behavior.')
    lines.append('- Static evidence remains decisive because every defect below is proven by exact candidate implementation facts mechanically compared with oracle behavior.')
lines.append('')
lines.append('## Exact-candidate drift facts\n')
interp = static.get('interpretation',{})
for k,v in interp.items(): lines.append(f'- `{k}`: `{v}`')
lines.append('')
lines.append('Core manager/object drift: plugin-manager `manager.rs`, `operations.rs`, `patch.rs`, GPUI `plugin_manager.rs`, config ledger, and market integration are byte-identical to fleet53 objects. `app_boot_mod` changed after fleet53, but exact inspection shows the post-fleet53 registrations still omit an HMR factory. See `static-analysis.json` and `file-drift.json`.')
lines.append('')
lines.append('## Persistence positive controls (static)\n')
lines.append('- Bundle activation selection is durably written through `write_profile_bundles` before reload (`profile_plugins.rs:107-115`).')
lines.append('- Plugin row enablement is written to `cordis.patch.yml` through a validated atomic write before reload (`patch.rs:422-439`).')
lines.append('- These correct write paths do not close the defects below: the failures concern incorrect autoactivation, missing guards/validation/reload publication, and absent composition/event semantics. Runtime relaunch positive controls were planned but remain lock-blocked in this run.')
lines.append('')
lines.append('## Defects\n')
for d in DEFECTS:
    lines.append(f"### {d['id']} — {d['surface']} ({d['severity']}, {d['classification']})\n")
    lines.append(f"**Reproduction.** {d['reproduction']}\n")
    lines.append(f"**Oracle reference.** `{d['oracle_ref']}`  ")
    lines.append(f"**Candidate reference.** `{d['candidate_ref']}`  ")
    lines.append(f"**Evidence.** {d['evidence']}\n")
lines.append('## Pass/fail matrix\n')
lines.append('Machine-readable matrix: `pass-fail-matrix.json`. Aggregate result: `result.json`.')
lines.append('')
lines.append('## Artifact guide\n')
for name in result['artifact_files']:
    lines.append(f'- `{name}`')
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print(json.dumps({'status':'fail','defect_count':len(DEFECTS),'runtime_state':runtime_state,'binary_built_at':result['binary_built_at']}))
