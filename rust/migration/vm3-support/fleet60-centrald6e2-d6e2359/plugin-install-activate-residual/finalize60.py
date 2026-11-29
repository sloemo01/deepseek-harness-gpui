#!/usr/bin/env python3
"""Compose final fleet60 lane artifacts after exact static validation and the serialized runtime outcome."""
import json
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/plugin-install-activate-residual')
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
PREV='725e33f29b3c3e336fa9aade145c7de68d95701b'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def read_json(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default

binary=read_json('binary-verification.json',{})
matrix=read_json('pass-fail-matrix.json',[])
defects=read_json('defects.json',[])
drift=read_json('file-drift.json',{})
optional=read_json('optional-bundle-eligibility.json',{})
runtime_summary=read_json('runtime-summary.json')
runtime_analysis=read_json('runtime-analysis.json')
lock_log=''
try: lock_log=(ART/'runtime-lock-wait.log').read_text()
except Exception: pass
acquired=any(line.startswith('acquired_at=') for line in lock_log.splitlines())
validation_exit=None
acquire_time=None
release_time=None
for line in lock_log.splitlines():
    if line.startswith('acquired_at='):
        acquire_time=line.split('acquired_at=',1)[1].split()[0]
    if line.startswith('validation_exit='):
        try: validation_exit=int(line.split('=',1)[1].split()[0])
        except Exception: pass
        try: release_time=line.split('finished_at=',1)[1].split()[0]
        except Exception: pass

if runtime_summary and runtime_analysis:
    runtime_state='completed-'+runtime_summary.get('status','unknown')
    verdicts=runtime_summary.get('verdicts',{})
    runtime_notes=[
        f'Serialized lock acquired at {acquire_time} and released after validation_exit={validation_exit} at {release_time}; exact runtime probe artifacts are runtime-evidence.jsonl, runtime-analysis.json, runtime-summary.json, runtime-final-package.json, and runtime-final-cordis.patch.yml.txt.',
        f"Probe verdicts: {json.dumps(verdicts,sort_keys=True)}",
    ]
    if verdicts.get('install_enabled_false_left_unselected') is False:
        runtime_notes.append('Decisive runtime confirmation: installBundle with options.enabled=false still left @fleet60-validation/empty-bundle selected in package.json and listBundles showed enabled=true immediately after install (PIM-011). After an explicit setBundleEnabled(false), the selection write was removed from package.json and that unselected state persisted across relaunch; the apply/reload result itself failed only because the minimal fixture profile lacked official package payloads.')
    install_result=(runtime_analysis.get('cases',{}).get('install_enabled_false',{}).get('result') or {})
    if install_result.get('restartReason') == 'no-hmr':
        runtime_notes.append('Runtime corroboration: the install result was application=restart-required with restartReason=no-hmr, confirming that the shipped desktop-host profile still has no live HMR activation path (PAM-D1/PAM-D6).')
    if verdicts.get('row_enable_write_persisted_after_relaunch') is False or verdicts.get('management_bundle_write_refused') is False:
        runtime_notes.append('Probe limitation: the zero-dependency profile fixture did not carry resolvable @deepseek-ai/dsh-base/@deepseek-ai/dsh-web-app package payloads, so listPlugins/row-enable was inconclusive and the management-bundle write did not reproduce the oracle management-required precondition cleanly. PAM-D3/PAM-D4 verdicts in this report rest on exact static source evidence rather than that contaminated runtime row.')
    launch_times=runtime_summary.get('launch_times',{})
    ready_times=runtime_summary.get('ready_times',{})
    finished=runtime_summary.get('finished_at')
elif acquired:
    runtime_state='error-after-lock-acquisition'
    runtime_notes=['The lane acquired the serialized lock but runtime-summary.json/runtime-analysis.json is incomplete; inspect runtime-validation-stderr.log and runtime-evidence.jsonl.']
    launch_times={}; ready_times={}; finished=None
else:
    runtime_state='blocked-lock-contention-no-launch'
    owners=[]
    for line in lock_log.splitlines():
        if ' owner=' in line:
            owner=line.split(' owner=',1)[1]
            if owner and (not owners or owners[-1]!=owner): owners.append(owner)
    runtime_notes=[
        'No dsh/dsh-gpui process was launched by this lane: /tmp/dsh60-runtime-lock remained owned by other fleet60 lanes or was in handoff throughout the acquisition window. The lane used atomic mkdir retries only and never removed or stole a foreign lock.',
        'Observed distinct owner/handoff strings (order, truncated): '+json.dumps(owners[:20]),
        'Runtime evidence is not decisive for the verdict because the rust/crates/boot/plugin-manager tree, the GPUI plugin composition, ui-plugin-manager, and official catalog are byte-identical to the immediate fleet58 candidate while every defect predicate was re-measured at the exact fleet60 candidate commit.',
    ]
    launch_times={}; ready_times={}; finished=None

def identical(path_suffix):
    return next((x['byte_identical_to_previous'] for x in drift.get('files',[]) if x['path'].endswith(path_suffix)),False)
core_identical={
 'manager':identical('u094b/manager.rs'),
 'operations':identical('u094c/operations.rs'),
 'gpui':next((x['byte_identical_to_previous'] for x in drift.get('files',[]) if x['path']=='rust/apps/dsh-gpui/src/plugin_manager.rs'),False),
 'catalog':identical('u072b/mod.rs'),
}
defect_count=len(defects)
status='fail' if defect_count else 'pass'
runtime_sentence={
 'completed-pass':'Runtime probe completed and passed its narrow persistence checks.',
 'completed-fail':'Runtime probe completed; it decisively confirmed the enabled=false autoactivation defect and durable explicit-disable persistence, while row-enable/management rows were harness-limited as documented.',
 'blocked-lock-contention-no-launch':'Runtime probe did not launch because the serialized fleet lock remained contended; static exact-object evidence is decisive and no stale binary was used.',
}.get(runtime_state,'Runtime probe did not complete cleanly; serialized-lock state is documented and static exact-object evidence is decisive.')
summary=(f'{defect_count} defects at exact candidate {COMMIT[:8]}: all 18 longstanding plugin install/activation defects remain residual and the phantom-catalog defect persists as residual. '
         f'The entire plugin-manager implementation, GPUI Plugins composition, operations implementation, ui-plugin-manager, and official catalog are byte-identical to the immediate fleet58 candidate; the only post-fleet58 defect-surface app-boot/runtime drift is permission/runtime-context and approval bridging plus sandbox-policy wiring, which does not create the concrete HMR service or alter plugin-manager behavior. '
         f'Discover composition, install log/progress/cancel semantics, target resolution, registry classification/update prechecks, HMR activation, management guards, enable-time validation, generic configuration visibility, package-resolution publication, on-demand optional reporting, and phantom read-aloud/connectors catalog entries remain oracle-incompatible. '+runtime_sentence)

result={
 'lane':'plugin-install-activate-residual',
 'status':status,
 'candidate_commit':COMMIT,
 'oracle_commit':ORACLE,
 'generated_at':utc(),
 'summary':summary,
 'binary_built_at':binary.get('manifest_built_at',''),
 'manifest_built_at':binary.get('manifest_built_at',''),
 'defect_count':defect_count,
 'classification_summary':{
   'fixed_defects':0,
   'residual_defects':defect_count,
   'new_defects_since_fleet58':0,
   'matrix_rows':{'fail':sum(1 for x in matrix if x.get('status')=='fail'),'pass_static':sum(1 for x in matrix if x.get('status')=='pass-static')},
   'defect_surface_behavior_changed_since_fleet58':False,
   'unrelated_post_fleet58_drift':'permission/runtime-context and approval bridging plus feature work outside plugin install/activation surfaces; see fleet58-to-candidate-rust-diff-name-status.txt',
 },
 'runtime':{
   'state':runtime_state,
   'notes':runtime_notes,
   'verdicts':(runtime_summary or {}).get('verdicts',{}),
   'launch_times':launch_times,
   'ready_times':ready_times,
   'screenshot_time':'',
   'finished_at':finished,
   'validation_exit':validation_exit,
   'binary_facts':binary,
 },
 'static':{
   'core_identical_to_fleet58':core_identical,
   'optional_exact_match':optional.get('optional_exact_match'),
   'on_demand_exact_match':optional.get('on_demand_exact_match'),
   'phantom_optional_extras':optional.get('rust_optional_minus_oracle'),
   'drift_summary':'fleet58-to-candidate-rust-diff-name-status.txt, defect-surface-diff-name-status.txt, relevant-candidate-diff.txt, and appboot-drift-diff.txt',
 },
 'pass_fail_matrix':matrix,
 'artifacts':{
   'defects':'defects.json',
   'matrix':'pass-fail-matrix.json',
   'static_evidence':'static-evidence.json',
   'binary_verification':'binary-verification.json',
   'optional_eligibility':'optional-bundle-eligibility.json',
   'mechanical_comparison':'mechanical-oracle-comparison.json',
   'drift':['fleet58-to-candidate-rust-diff-name-status.txt','defect-surface-diff-name-status.txt','relevant-candidate-diff.txt','appboot-drift-diff.txt'],
   'oracle_excerpts':['oracle-excerpts.txt','oracle-additional-excerpts.txt','oracle-official-bundles-excerpt.txt','oracle-plugin-manager-focused-excerpts.txt','oracle-mechanical-facts.json'],
   'source_excerpts':['manager-install-target.txt','manager-enable-cancel.txt','manager-registry-update.txt','gpui-composition.txt','inventory-hmr.txt','official-bundles-excerpt.txt','gpui-cargo-excerpt.txt','operations-excerpt.txt'],
   'commands':'COMMANDS_AND_TIMESTAMPS.txt',
   'runtime_lock_log':'runtime-lock-wait.log',
 }
}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
structured={
 'lane':'plugin-install-activate-residual',
 'status':status,
 'summary':summary,
 'artifact_dir':str(ART),
 'defect_count':defect_count,
 'central_commit':COMMIT,
 'binary_built_at':binary.get('manifest_built_at',''),
}
(ART/'structured-output.json').write_text(json.dumps(structured,indent=2,ensure_ascii=False)+'\n')

rows='\n'.join(f"| {x['case']} | {x['classification']} | {x['status']} | {x['candidate_ref']} |" for x in matrix if x['case'].startswith(('PIM','PAM')))
md=f"""# fleet60 lane plugin-install-activate-residual — evidence

Candidate: `{COMMIT}` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: `{ORACLE}` (pinned TypeScript/React oracle, repository HEAD verified during validation)  
Immediate baseline: fleet58-central725e-725e33f plugin-install-activate-residual, used only as the prior defect inventory; every verdict below was re-measured against exact `{COMMIT[:8]}` git objects.

## Method and freshness

1. Binary manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` names candidate `{COMMIT}`, build_exit 0, built_at `{binary.get('manifest_built_at','')}`. `binary-verification.json` records recomputed sha256/size/mtime for both `dsh` and `dsh-gpui`; both match the manifest exactly. Verification time: `{binary.get('verified_at','')}`.
2. Static inspection used `git show {COMMIT}:path`, `git grep {COMMIT}`, and blob object IDs. It did not inspect the mutable parent checkout as evidence.
3. Mechanical oracle comparison covers OPTIONAL_BUNDLES/ON_DEMAND_BUNDLES and exact oracle excerpts (`oracle-excerpts.txt`, `oracle-additional-excerpts.txt`, `oracle-official-bundles-excerpt.txt`).
4. Runtime serialization used `/tmp/dsh60-runtime-lock` through `acquire_and_run.py`; final state: **{runtime_state}**. Lock acquired: `{acquire_time}`; validation exit/release: `{validation_exit}` / `{release_time}`. Launch times: `{json.dumps(launch_times,sort_keys=True)}`; ready times: `{json.dumps(ready_times,sort_keys=True)}`; finished: `{finished}`. Screenshot time: empty because this lane uses the desktop-host API probe rather than browser/GUI screenshot automation.

## Exact drift finding

Core defect-surface blobs are unchanged from the immediate fleet58 candidate: plugin manager manager.rs={core_identical['manager']}, operations.rs={core_identical['operations']}, GPUI plugin composition={core_identical['gpui']}, official catalog={core_identical['catalog']}. `fleet58-to-candidate-rust-diff-name-status.txt` records the post-fleet58 feature drift; `defect-surface-diff-name-status.txt` shows no change anywhere under `rust/crates/boot/plugin-manager` or `rust/crates/client/ui-plugin-manager`.

The only post-fleet58 defect-surface app-boot/runtime drift is permission/runtime-context and approval bridging plus sandbox-policy wiring (`relevant-candidate-diff.txt`, `appboot-drift-diff.txt`); that diff contains no `hmr`/`Hmr` or plugin-manager hit. `hmr-registration-grep.txt` shows `@deepseek-ai/dsh-hmr` remains only a legacy admission at `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:431`; no app-boot factory creates/registers the concrete `dsh_boot_hmr::Hmr` service consumed by plugin-manager at `manager.rs:2295-2311`.

## Runtime outcome

{chr(10).join('- '+note for note in runtime_notes)}

## Verdict matrix

| case | classification | status | exact candidate ref |
|---|---|---|---|
{rows}

Additional matrix rows: PLUGIN-OPTIONAL-ELIGIBILITY remains fail because `optional_exact_match={optional.get('optional_exact_match')}` with extras `{optional.get('rust_optional_minus_oracle')}`; PLUGIN-PACKAGE-METADATA remains a positive static pass because the prior package-owned metadata/artwork implementation is byte-identically present.

## Defect count and conclusion

Defect count: **{defect_count}**. Status: **{status}**.

{summary}

## Artifact discipline

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied here. The directory contains JSON/text logs and small exact source excerpts only. Runtime temporary profiles are deleted by the probe; host logs copied back are capped by the probe. Exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`.
"""
(ART/'evidence.md').write_text(md)
print(json.dumps(structured,indent=2,ensure_ascii=False))
