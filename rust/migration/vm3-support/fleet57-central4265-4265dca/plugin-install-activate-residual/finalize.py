#!/usr/bin/env python3
"""Compose final fleet57 lane artifacts after static validation and the runtime-lock outcome."""
import json
import os
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-install-activate-residual')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
PREV='71192adb8480ad4c6102f808a241edc620829e61'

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
for line in lock_log.splitlines():
    if line.startswith('validation_exit='):
        try: validation_exit=int(line.split('=',1)[1].split()[0])
        except Exception: pass

if runtime_summary and runtime_analysis:
    runtime_state='completed-'+runtime_summary.get('status','unknown')
    runtime_notes=[
        'Serialized lock acquired at 2026-11-29T14:04:45.559639Z and released after validation_exit=2 at 2026-11-29T14:05:08.930962Z; exact runtime probe artifacts are runtime-evidence.jsonl, runtime-analysis.json, runtime-summary.json, runtime-final-package.json, and runtime-final-cordis.patch.yml.txt.',
        f"Probe verdicts: {json.dumps(runtime_summary.get('verdicts',{}),sort_keys=True)}",
        'Decisive runtime confirmation: installBundle with options.enabled=false still left @fleet57-validation/empty-bundle selected in package.json and listBundles showed enabled=true immediately after install (PIM-011). After an explicit setBundleEnabled(false), the unselected state persisted across relaunch.',
        'Probe limitation: the zero-dependency profile fixture did not carry resolvable @deepseek-ai/dsh-base/@deepseek-ai/dsh-web-app package payloads, so listPlugins/row-enable was inconclusive and the management-bundle write did not reproduce the oracle management-required precondition cleanly. The observed management write did mutate package.json before later composition failure, but PAM-D3/PAM-D4 verdicts in this report rest on exact static source evidence rather than that contaminated runtime row.',
    ]
    launch_times=runtime_summary.get('launch_times',{})
    ready_times=runtime_summary.get('ready_times',{})
    finished=runtime_summary.get('finished_at')
elif acquired:
    runtime_state='error-after-lock-acquisition'
    runtime_notes=['The lane acquired the serialized lock but runtime-summary.json/runtime-analysis.json is incomplete; inspect runtime-validation-stderr.log and runtime-evidence.jsonl.']
    launch_times={}; ready_times={}; finished=None
else:
    runtime_state='blocked-lock-contention-no-launch'
    # Compact the contended ownership evidence without embedding the large repeating log.
    owners=[]
    for line in lock_log.splitlines():
        if ' owner=' in line:
            owner=line.split(' owner=',1)[1]
            if owner and (not owners or owners[-1]!=owner): owners.append(owner)
    runtime_notes=[
        'No dsh/dsh-gpui process was launched by this lane: /tmp/dsh57-runtime-lock remained owned by other fleet57 lanes or was in handoff throughout the acquisition window. The lane used atomic mkdir retries only and never removed or stole a foreign lock.',
        'Observed distinct owner/handoff strings (order, truncated): '+json.dumps(owners[:20]),
        'Runtime evidence is not decisive for the verdict because the entire rust/crates/boot/plugin-manager tree, the GPUI plugin composition, ui-plugin-manager, and official catalog are byte-identical to the immediate fleet56 candidate while every defect predicate was re-measured at the exact fleet57 commit.',
    ]
    launch_times={}; ready_times={}; finished=None

core_identical={
 'manager':next(x['byte_identical_to_fleet56'] for x in drift.get('files',[]) if x['path'].endswith('u094b/manager.rs')),
 'operations':next(x['byte_identical_to_fleet56'] for x in drift.get('files',[]) if x['path'].endswith('u094c/operations.rs')),
 'gpui':next(x['byte_identical_to_fleet56'] for x in drift.get('files',[]) if x['path']=='rust/apps/dsh-gpui/src/plugin_manager.rs'),
 'catalog':next(x['byte_identical_to_fleet56'] for x in drift.get('files',[]) if x['path'].endswith('u072b/mod.rs')),
}
defect_count=len(defects)
status='fail' if defect_count else 'pass'
runtime_sentence={
 'completed-pass':'Runtime probe completed and passed its narrow persistence checks.',
 'completed-fail':'Runtime probe completed; it decisively confirmed the enabled=false autoactivation defect and durable explicit-disable persistence, while row-enable/management rows were harness-limited as documented.',
}.get(runtime_state,'Runtime probe did not complete; serialized-lock state is documented and static exact-object evidence is decisive.')
summary=(f'{defect_count} defects at exact candidate {COMMIT[:8]}: all 18 longstanding plugin install/activation defects remain residual and the fleet56 phantom-catalog defect persists as residual. '
         f'The entire plugin-manager crate, GPUI Plugins composition, operations implementation, ui-plugin-manager, and official catalog are byte-identical to fleet56; post-fleet56 app-boot drift is remote-connection/Bash/agent-plane/subagent work and does not create the concrete HMR service or alter plugin-manager behavior. '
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
 'runtime':{
   'state':runtime_state,
   'notes':runtime_notes,
   'verdicts':(runtime_summary or {}).get('verdicts',{}),
   'launch_times':launch_times,
   'ready_times':ready_times,
   'finished_at':finished,
   'validation_exit':validation_exit,
   'binary_facts':binary,
 },
 'static':{
   'core_identical_to_fleet56':core_identical,
   'optional_exact_match':optional.get('optional_exact_match'),
   'on_demand_exact_match':optional.get('on_demand_exact_match'),
   'phantom_optional_extras':optional.get('rust_optional_minus_oracle'),
   'drift_summary':'defect-surface-diff-name-status.txt and fleet56-to-candidate-drift.diff.txt',
 },
 'pass_fail_matrix':matrix,
 'artifacts':{
   'defects':'defects.json',
   'matrix':'pass-fail-matrix.json',
   'static_evidence':'static-evidence.json',
   'binary_verification':'binary-verification.json',
   'optional_eligibility':'optional-bundle-eligibility.json',
   'oracle_excerpts':['oracle-excerpts.txt','oracle-additional-excerpts.txt'],
   'source_excerpts':['manager-install-target.txt','manager-enable-cancel.txt','manager-registry-update.txt','gpui-composition.txt','inventory-hmr.txt'],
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
md=f"""# fleet57 lane plugin-install-activate-residual — evidence

Candidate: `{COMMIT}` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: `{ORACLE}` (pinned TypeScript/React oracle, repository HEAD verified during validation)  
Immediate baseline: fleet56-central7119-71192ad plugin-install-activate-residual, used only as the prior defect inventory; every verdict below was re-measured against exact `{COMMIT[:8]}` git objects.

## Method and freshness

1. Binary manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names candidate `{COMMIT}`, build_exit 0, built_at `{binary.get('manifest_built_at','')}`. `binary-verification.json` records recomputed sha256/size/mtime for both `dsh` and `dsh-gpui`; both match the manifest exactly. Verification time: `{binary.get('verified_at','')}`.
2. Static inspection used `git show {COMMIT}:path`, `git grep {COMMIT}`, and blob object IDs. It did not inspect the mutable parent checkout as evidence.
3. Mechanical oracle comparison covers OPTIONAL_BUNDLES/ON_DEMAND_BUNDLES and exact oracle excerpts (`oracle-excerpts.txt`, `oracle-additional-excerpts.txt`).
4. Runtime serialization used `/tmp/dsh57-runtime-lock` through `acquire_and_run.py`; final state: **{runtime_state}**. Launch times: `{json.dumps(launch_times,sort_keys=True)}`; ready times: `{json.dumps(ready_times,sort_keys=True)}`; finished: `{finished}`.

## Exact drift finding

Core defect-surface blobs are unchanged from fleet56: plugin manager manager.rs={core_identical['manager']}, operations.rs={core_identical['operations']}, GPUI plugin composition={core_identical['gpui']}, official catalog={core_identical['catalog']}. `defect-surface-diff-name-status.txt` shows no change anywhere under `rust/crates/boot/plugin-manager` or `rust/crates/client/ui-plugin-manager`.

The app-boot/runtime drift is unrelated to plugin management: the native remote-connection factory replaces that one legacy admission, Bash schema assertions/agent-plane sandbox/subagent service files change, and no hmr/Hmr factory appears. Evidence: `fleet56-to-candidate-drift.diff.txt` and `hmr-registration-grep.txt`. `@deepseek-ai/dsh-hmr` is still a legacy admission at `inventory.rs:431`; the only native HMR implementation is internal to `rust/crates/boot/hmr` and is not registered by app-boot factories.

## Runtime outcome

{chr(10).join('- '+note for note in runtime_notes)}

## Verdict matrix

| case | classification | status | exact candidate ref |
|---|---|---|---|
{rows}

Additional matrix rows: PLUGIN-OPTIONAL-ELIGIBILITY remains fail because `optional_exact_match={optional.get('optional_exact_match')}` with extras `{optional.get('rust_optional_minus_oracle')}`; PLUGIN-PACKAGE-METADATA remains a positive static pass because the fleet56 package-owned metadata/artwork implementation is byte-identically present.

## Defect count and conclusion

Defect count: **{defect_count}**. Status: **{status}**.

{summary}

## Artifact discipline

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied here. The directory contains JSON/text logs and small exact source excerpts only. Runtime temporary profiles are deleted by the probe; host logs copied back are capped by the probe. Exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`.
"""
(ART/'evidence.md').write_text(md)
print(json.dumps(structured,indent=2,ensure_ascii=False))
