#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/sync-terminal-settings-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/sync-terminal-settings-residual/result.json')
NEW='725e33f29b3c3e336fa9aade145c7de68d95701b'
FLEET57='4265dcaee0524760e053106a80a1dab890e3831f'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(p,default=None):
    try: return json.loads(p.read_text())
    except Exception: return default
base=json.loads(BASE.read_text())
fresh=load(ART/'freshness.json',{})
runtime_summary=load(ART/'runtime-summary.json',{})
runtime_analysis=load(ART/'runtime-analysis.json',{})
runtime_status=runtime_summary.get('status','not-run')
runtime_note='runtime validation not completed'
if runtime_status=='completed':
    runtime_note='fresh manifest-matched binaries launched under /tmp/dsh58-runtime-lock; see runtime-summary.json/runtime-analysis.json'
elif runtime_status=='blocked':
    runtime_note='runtime lock held continuously during the driver wait; no lane lock was stolen and no app process was launched'

def norm_evidence(ev):
    out=[]
    for x in ev:
        x=x.replace('post-fleet56-feature-overlap.json','post-fleet57-feature-overlap.json')
        x=x.replace('blob-comparison-fleet56-to-candidate.txt','blob-comparison-fleet57-to-candidate.txt')
        if x in {'diff-fleet56-to-candidate-remote-connection.txt','diff-fleet56-to-candidate-adjacent-sync.txt'}: continue
        if x not in out: out.append(x)
    for x in ['post-fleet57-diff-line-overlap.json','relevant-region-diff-overlap.json']:
        if x not in out: out.append(x)
    return out

defects=[]
for d in base['defects']:
    x=dict(d)
    for k in ['fleet56_classification','fleet56_to_fleet57_assessment','runtime_corroboration']:
        x.pop(k,None)
    x['fleet57_to_fleet58_assessment']='still residual at 725e33f2: direct implicated Rust blob is byte-identical to fleet57 unless noted; candidate feature diff does not repair this seam'
    x['status']='residual-confirmed-static'
    x['evidence']=norm_evidence(x.get('evidence',[]))
    defects.append(x)

# Refresh exact candidate line references and sharpen candidate-specific assessments.
refs={
 'STS-001':'rust/apps/dsh-gpui/src/remote.rs:681-705,749-865,868-956; rust/crates/api/session-controller/src/units/u003/session.rs:672-710,980-1005,1680-1699; rust/crates/api/session-controller/src/units/u003/manager.rs:879-907',
 'STS-002R':'rust/apps/dsh-gpui/src/remote.rs:790-793,900-927; rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315',
 'STS-003':'rust/apps/dsh-gpui/src/remote.rs:809-834,894-898; rust/crates/api/session-controller/src/units/u003/session.rs:1081-1118,1308-1315; rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-245; rust/crates/api/session-controller/src/units/u003/wire.rs:830-940',
 'STS-004':'rust/apps/dsh-gpui/src/main.rs:3359-3488,7119-7128; rust/apps/dsh-gpui/src/questions.rs:46-128; rust/crates/client/ui-core/src/interaction.rs:49-132',
 'STS-006':'rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-766',
 'STS-007':'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:787-849',
 'STS-101':'rust/apps/dsh-gpui/src/main.rs:3359-3488,6856-6938,7119-7195',
 'STS-102':'rust/apps/dsh-gpui/src/main.rs:6902-6938; rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:653-707,2088-2135',
 'STS-103':'rust/apps/dsh-gpui/src/main.rs:3359-3488,7119-7195,7288-7320',
 'STS-104':'rust/apps/dsh-gpui/src/models_settings.rs:2478-2570,2788-2820; rust/apps/dsh-gpui/src/main.rs:5628-5650,8902-8927; rust/apps/dsh-gpui/src/models_host.rs:237-357,497-516',
 'STS-105':'rust/apps/dsh-gpui/src/questions.rs:52-90; rust/apps/dsh-gpui/src/main.rs:3450-3462; rust/crates/client/ui-user-questions/src/units/u123c/contract.rs:342-435,821-849',
}
for x in defects:
    x['rust']=refs[x['id']]
    if x['id']=='STS-003':
        x['fleet57_to_fleet58_assessment']='still residual at 725e33f2: session.rs/assistant_stream.rs/wire.rs are byte-identical; the new events.rs update_since/TransientTail path is only the GPUI render-window incremental read after object-layer acceptance and adds no transport cursor validation, page repair, assistant revision fence, or working restart generation'
        x['evidence']=list(dict.fromkeys(x['evidence']+['excerpts/rust-event-window-incremental-update.txt','excerpts/rust-main-incremental-transcript-update.txt','diff-fleet57-to-candidate-event-window.txt']))
    if x['id'] in {'STS-004','STS-101','STS-102','STS-103','STS-105'}:
        x['fleet57_to_fleet58_assessment'] += '; main.rs changed only for incremental transcript/browser presentation in the fleet57→725e diff, and the added-line mechanical scan contains no repair hit for this seam'
    if x['id']=='STS-104':
        x['evidence']=list(dict.fromkeys(x['evidence']+['excerpts/rust-models-host-invalidation-bridge.txt','build-models-store-usage.txt','excerpts/rust-main-models-loading.txt']))

passing=[]
for d in base['passing_overlap']:
    x=dict(d)
    for k in ['fleet56_classification','fleet56_to_fleet57_assessment','runtime_corroboration']:
        x.pop(k,None)
    x['fleet57_to_fleet58_assessment']='still passing at 725e33f2: terminal client model blob is byte-identical to fleet57 and close() still joins operation_lock before remote.close'
    x['finding']='close() joins operation_lock before remote.close, matching oracle await-this-creation ordering. The terminal client model blob is byte-identical to fleet57 and the fleet57→725e feature diff did not regress this ordering.'
    x['status']='fixed-still-passing-static'
    x['rust']=refs.get('STS-006','rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-766')
    x['evidence']=norm_evidence(x.get('evidence',[]))
    passing.append(x)

rows=[]
for x in defects:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'fail','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
for x in passing:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'pass','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
rows.append({'id':'RUNTIME','surface':'fresh binary runtime measurement','result':'pass' if runtime_status=='completed' else 'blocked','classification':runtime_note,'severity':'info','evidence':['freshness.json','runtime-summary.json','runtime-analysis.json','logs/runtime-actions.jsonl']})
result={
 'lane':'sync-terminal-settings-residual','status':'fail','central_commit':NEW,'generated_at':utc(),'defect_count':len(defects),'active_defect_count':len(defects),'passing_overlap_count':len(passing),'fleet57_baseline_commit':FLEET57,
 'candidate_change_assessment':{
   'summary':'fleet57 4265dcae→fleet58 725e33f2 leaves the direct lane-implemented synchronization blobs byte-identical: GPUI remote.rs/questions.rs/models_settings.rs/models_host.rs, u003 session/manager/assistant_stream/wire, u004b/u004c terminal, ui-core interaction, and u142b model selection. main.rs differs, but the restricted diff and added-line scan show incremental transcript/browser WebKit work only; no settings/document-updated routing, resetConnected/resetGeneration, attachWait, approval/request, or terminal synchronization repair. The new u003 events.rs update_since/TransientTail implementation is a local render-window read optimization after the object layer has already accepted events; it does not provide oracle transport cursor validation, repair, reconnection, or assistant revision fencing. desktop_remote/backend profile-default-model composition changes model payload wiring, not synchronization generations. Adjacent Rust Web changes do not repair native GPUI behavior.',
   'not_blindly_copied':True,
   'mechanical_files':['source-object-hashes.json','blob-comparison-fleet57-to-candidate.txt','post-fleet57-feature-overlap.json','post-fleet57-diff-line-overlap.json','relevant-region-diff-overlap.json','diffstat-fleet57-to-candidate-full.txt','diff-names-fleet57-to-candidate-full.txt','diff-fleet57-to-candidate-main.txt','diff-fleet57-to-candidate-event-window.txt','diff-fleet57-to-candidate-adjacent-features.txt','exact-candidate-tree-grep.txt','build-models-store-usage.txt'],
   'new_lane_defects_found':0,
   'post_fleet57_features_reviewed':[
     'Live profile model session turns/default-model composition: desktop_remote/backend/composer changes affect which model/catalog payload is composed; they do not implement resetGeneration/resetConnected, settings invalidation forwarding, or selectModel wire-shape repair.',
     'Standalone Web permission plane, workspace pending approvals, worker tool metadata, and typed sandbox rejections: added-line scan contains no GPUI approval/request implementation; GPUI still delegates every non-user-questions waterfall as next.',
     'Reduced idle redraws and incremental native streaming transcript updates: events.rs update_since/TransientTail and main.rs apply_window_update were read exactly. They are local observer-time projection optimizations, not transport generation/reconnect repair; no new lane defect was proven from them.',
     'Native workspace-change Web turns, changed-file cards/diffs, and Think disclosure while streaming/scrolling: transcript/presentation adjacent; no terminal, settings, model-selection, reconnect, or waterfall ownership repair.',
     'DeepSeek auth in worker readiness and oracle model-facing tool ordering: no overlap with this lane’s client synchronization seams.',
     'WebKit embedded in the native Browser sidebar: main.rs browser host/visibility/title additions are isolated from terminal/settings/event synchronization and account for most of the main.rs blob delta.'
   ]
 },
 'defects':defects,'passing_overlap':passing,
 'runtime':{'status':runtime_status,'note':runtime_note,'binary_manifest_verified':bool((fresh.get('files') or {}).get('dsh',{}).get('sha256_match') and (fresh.get('files') or {}).get('dsh-gpui',{}).get('sha256_match')),'manifest_built_at':(fresh.get('manifest') or {}).get('built_at'),'dsh_sha256':(fresh.get('files') or {}).get('dsh',{}).get('sha256'),'dsh_gpui_sha256':(fresh.get('files') or {}).get('dsh-gpui',{}).get('sha256'),'summary':runtime_summary,'analysis':runtime_analysis},
 'oracle':json.loads((ART/'oracle-revision.txt').read_text()) if (ART/'oracle-revision.txt').exists() else {},'oracle_path':'/Users/devin/repos/deepseek-harness'
}
matrix={'lane':'sync-terminal-settings-residual','central_commit':NEW,'generated_at':result['generated_at'],'overall':'fail','defect_count':len(defects),'rows':rows}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
(ART/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
print(json.dumps({'result':str(ART/'result.json'),'defect_count':len(defects),'runtime_status':runtime_status},indent=2))
