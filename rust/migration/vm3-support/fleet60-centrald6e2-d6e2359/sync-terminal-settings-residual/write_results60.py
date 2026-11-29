#!/usr/bin/env python3
"""Assemble fleet60 lane result from exact-candidate static evidence plus the
serialized runtime driver result when available. Prior fleet58 defects are used
only as an overlap checklist; every retained row is re-keyed to d6e23593 evidence.
"""
import json
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-terminal-settings-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/sync-terminal-settings-residual/result.json')
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
FLEET58='725e33f29b3c3e336fa9aade145c7de68d95701b'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((ART/name).read_text())
    except Exception: return default

base=json.loads(BASE.read_text())
fresh=load('freshness.json',{})
runtime_summary=load('runtime-summary.json',{})
runtime_analysis=load('runtime-analysis.json',{})
runtime_status=runtime_summary.get('status','not-run')
if runtime_status=='completed':
    runtime_note='fresh manifest-matched dsh-gpui launched under /tmp/dsh60-runtime-lock; proxy restart/settings evidence is in runtime-analysis.json'
elif runtime_status=='blocked':
    runtime_note='runtime lock remained owned by other fleet60 lanes throughout the serialized driver wait; no lock was stolen and no app process was launched'
else:
    runtime_note='runtime driver still running or did not produce a summary when this result was assembled'

def norm_evidence(ev):
    out=[]
    repl={
      'post-fleet57-feature-overlap.json':'post-fleet58-feature-overlap.json',
      'post-fleet57-diff-line-overlap.json':'post-fleet58-diff-line-overlap.json',
      'blob-comparison-fleet57-to-candidate.txt':'blob-comparison-fleet58-to-candidate.txt',
      'diff-fleet57-to-candidate-main.txt':'diff-fleet58-to-candidate-main.txt',
      'diff-fleet57-to-candidate-event-window.txt':'diff-fleet58-to-candidate-event-window.txt',
      'diff-fleet57-to-candidate-adjacent-features.txt':'diff-fleet58-to-candidate-adjacent-features.txt',
    }
    for x in ev:
        x=repl.get(x,x)
        if x not in out: out.append(x)
    for x in ['post-fleet58-diff-line-overlap.json','relevant-region-diff-overlap.json','exact-candidate-tree-grep.txt','post-fleet58-commit-log.txt']:
        if x not in out: out.append(x)
    return out

refs={
 'STS-001':'rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-956; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907',
 'STS-002R':'rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315',
 'STS-003':'rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-245; rust/crates/api/session-controller/src/units/u003/wire.rs:830-940',
 'STS-004':'rust/apps/dsh-gpui/src/main.rs:3435-3510,7139-7145; rust/apps/dsh-gpui/src/questions.rs:46-128; rust/crates/client/ui-core/src/interaction.rs:49-132',
 'STS-006':'rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-766',
 'STS-007':'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849',
 'STS-101':'rust/apps/dsh-gpui/src/main.rs:3435-3510,6868-6960,7139-7229',
 'STS-102':'rust/apps/dsh-gpui/src/main.rs:6918-6958; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:653-707,2088-2135',
 'STS-103':'rust/apps/dsh-gpui/src/main.rs:3435-3510,7139-7229,7312-7328',
 'STS-104':'rust/apps/dsh-gpui/src/models_settings.rs:2478-2570,2788-2820; rust/apps/dsh-gpui/src/main.rs:5657-5664,8922-8941; rust/apps/dsh-gpui/src/models_host.rs:237-357,497-516',
 'STS-105':'rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3435-3510; rust/crates/client/ui-user-questions/src/units/u123c/contract.rs:342-435,821-849',
}
common='still residual at d6e23593: the direct implicated non-main Rust blobs are byte-identical to fleet58; the 725e33f2→d6e23593 added-line scan has zero hits for resetConnected/resetGeneration, attachWait, approval/request in GPUI, session/follow repair, terminal synchronization repair, or settings-event forwarding; main.rs hunks are Browser workspace-storage/test/presentation changes and do not overlap the implicated synchronization regions'
specific={
 'STS-001':common+'; remote.rs is byte-identical and still never invokes the stored StreamFailureListener or installs a reconnect chain',
 'STS-002R':common+'; remote.rs/session.rs are byte-identical, so restart() still discards the fresh stop channel and the replacement starts with stop=true',
 'STS-003':common+'; u003 session/assistant_stream/wire/events are byte-identical; no durable cursor validation, page repair, revision fence, buffer_older implementation, or working rebaseline generation was added',
 'STS-004':'still residual at d6e23593: questions.rs and ui-core interaction.rs are byte-identical; the post-fleet58 permission/runtime-context commit changed worker/agent-plane plumbing, not GPUI waterfall dispatch, and the mechanical added-line scan contains no GPUI approval/request implementation; non-user-questions waterfalls are still settled as next',
 'STS-006':common+'; u004c/model.rs is byte-identical; post-fleet58 terminal-owner changes are test-harness ownership in desktop_remote.rs and shell ordering in u004b/shells.rs, not dispose/detach quiescence repair',
 'STS-007':common+'; u004b/terminal.rs is byte-identical; u004b/shells.rs changed only shell discovery ordering/tests and does not broadcast control state from TerminalAttachment Drop',
 'STS-101':common+'; catalog credential-gating evidence in desktop_remote.rs is test/composition payload behavior, while main.rs still has no resetConnected/resetGeneration and the generation check is only against later local selections',
 'STS-102':common+'; main.rs and u142b still construct reasoningEffort through serde_json::json!, so None serializes as null instead of omitting the key',
 'STS-103':common+'; settings concurrent-write work is web-backend test coverage; main.rs still intercepts settings/document-updated before `$events`, so refresh_model_catalog and plugin invalidation predicates remain unreachable for that event',
 'STS-104':'still residual at d6e23593: models_settings.rs/models_host.rs are byte-identical; ui-settings-models section changes are the Account signed-in visual indicator, main.rs still directly calls ModelsSettingsStore::new/NativeModelsHost::new, exact grep shows build_models_store only at its definition/commentary, and the live section still has no invalidation subscription',
 'STS-105':'still residual at d6e23593: questions.rs is byte-identical despite the docs ask-question progress claim; exact grep finds no attachWait/timed in GPUI questions.rs, and the code still reads top-level request["callId"] rather than request.wait.callId',
}

defects=[]
for d in base['defects']:
    x=dict(d)
    for k in list(x):
        if k.startswith('fleet56_') or k.startswith('fleet57_') or k=='runtime_corroboration': x.pop(k,None)
    x['rust']=refs[x['id']]
    x['status']='residual-confirmed-static'
    x['fleet58_to_fleet60_assessment']=specific[x['id']]
    x['evidence']=norm_evidence(x.get('evidence',[]))
    defects.append(x)

passing=[]
for d in base.get('passing_overlap',[]):
    x=dict(d)
    for k in list(x):
        if k.startswith('fleet56_') or k.startswith('fleet57_') or k=='runtime_corroboration': x.pop(k,None)
    x['rust']=refs['STS-006']
    x['status']='fixed-still-passing-static'
    x['finding']='close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. u004c/model.rs is byte-identical from fleet58 to d6e23593 and the post-fleet58 terminal changes do not regress this ordering.'
    x['fleet58_to_fleet60_assessment']='still passing at d6e23593: terminal client model blob is byte-identical to fleet58 and close() still joins operation_lock before remote.close'
    x['evidence']=norm_evidence(x.get('evidence',[]))
    passing.append(x)

rows=[]
for x in defects:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'fail','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
for x in passing:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'pass','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
rows.append({'id':'RUNTIME','surface':'fresh binary runtime measurement','result':'pass' if runtime_status=='completed' else 'blocked','classification':runtime_note,'severity':'info','evidence':['freshness.json','runtime-summary.json','runtime-analysis.json','logs/runtime-actions.jsonl']})

runtime_details={'status':runtime_status,'note':runtime_note,'binary_manifest_verified':bool((fresh.get('files') or {}).get('dsh',{}).get('sha256_match') and (fresh.get('files') or {}).get('dsh-gpui',{}).get('sha256_match')),'manifest_built_at':(fresh.get('manifest') or {}).get('built_at'),'dsh_sha256':(fresh.get('files') or {}).get('dsh',{}).get('sha256'),'dsh_gpui_sha256':(fresh.get('files') or {}).get('dsh-gpui',{}).get('sha256'),'summary':runtime_summary,'analysis':runtime_analysis}
if runtime_status=='completed' and runtime_analysis:
    # Runtime corroboration strengthens but does not create the static findings.
    for x in defects:
        if x['id'] in {'STS-001','STS-103'}:
            x['runtime_corroboration']=runtime_analysis

result={
 'lane':'sync-terminal-settings-residual','status':'fail','central_commit':NEW,'generated_at':utc(),'defect_count':len(defects),'active_defect_count':len(defects),'passing_overlap_count':len(passing),'fleet58_baseline_commit':FLEET58,
 'candidate_change_assessment':{
   'summary':'fleet58 725e33f2→fleet60 d6e23593 leaves remote.rs, questions.rs, models_settings.rs, models_host.rs, u003 session/manager/assistant_stream/wire/events, u004b terminal.rs, u004c model.rs, ui-core interaction.rs, and u142b model selection byte-identical. main.rs, desktop_remote.rs, Web client/backend, ui-settings-models section, and u004b shells.rs changed, but mechanical hunk overlap shows the main.rs changes are outside the lane synchronization regions and the added-line scan has zero occurrences of the lane repair terms. Post-fleet58 permission/runtime-context work is worker/agent-plane plumbing rather than GPUI approval waterfall dispatch; terminal ownership/settings changes are tests or web/backend behavior; Browser storage is workspace-scoped presentation state; provider-model catalog work does not reset picker generations or alter selectModel wire shape; the Account/Appearance/workspace-review/login-shell/docs changes do not intersect these seams.',
   'not_blindly_copied':True,
   'mechanical_files':['source-object-hashes.json','blob-comparison-fleet58-to-candidate.txt','post-fleet58-feature-overlap.json','post-fleet58-diff-line-overlap.json','relevant-region-diff-overlap.json','diffstat-fleet58-to-candidate-full.txt','diff-names-fleet58-to-candidate-full.txt','diff-fleet58-to-candidate-main.txt','diff-fleet58-to-candidate-event-window.txt','diff-fleet58-to-candidate-adjacent-features.txt','exact-candidate-tree-grep.txt','build-models-store-usage.txt','post-fleet58-commit-log.txt'],
   'new_lane_defects_found':0,
   'post_fleet58_features_reviewed':[
     'Project live permission rules into worker runtime context: touches runtime_boot, u002 composer, agent_plane_bridge, sandbox factories, and js bridge; no GPUI questions.rs/approval waterfall repair.',
     'Scope native Browser storage to its workspace: accounts for almost all main.rs churn; hunks start around imports/browser state and later Browser rendering/test code, outside host event/model/settings regions.',
     'Check credential-gated provider models in Desktop catalog: desktop_remote test/catalog behavior only; no resetConnected/resetGeneration or selectModel wire-shape change.',
     'Exercise Desktop terminals with real session owners and concurrent settings namespace tests: test coverage/session identity changes, not terminal dispose/drop broadcast or GPUI settings-event forwarding repair.',
     'Time-context system reminder, Account indicator, Appearance cards, Web workspace review controls/preview sizing, login-shell ordering, and docs: disjoint or visual/test ordering changes; u004b shell ordering does not affect multi-client terminal control-state synchronization.'
   ]
 },
 'defects':defects,'passing_overlap':passing,'runtime':runtime_details,
 'oracle':json.loads((ART/'oracle-revision.txt').read_text()) if (ART/'oracle-revision.txt').exists() else {},'oracle_path':'/Users/devin/repos/deepseek-harness'
}
matrix={'lane':'sync-terminal-settings-residual','central_commit':NEW,'generated_at':result['generated_at'],'overall':'fail','defect_count':len(defects),'rows':rows}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
print(json.dumps({'result':str(ART/'result.json'),'defect_count':len(defects),'runtime_status':runtime_status},indent=2))
