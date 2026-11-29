#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/sync-terminal-settings-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/sync-terminal-settings-residual/result.json')
NEW='4265dcaee0524760e053106a80a1dab890e3831f'
OLD='71192adb8480ad4c6102f808a241edc620829e61'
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
    runtime_note='fresh manifest-matched binaries launched under /tmp/dsh57-runtime-lock; see runtime-summary.json/runtime-analysis.json'
elif runtime_status=='blocked':
    runtime_note=runtime_summary.get('reason','runtime blocked')
# Import the detailed fleet56 lane defect objects only after exact mechanical revalidation:
# every direct GPUI/session/terminal/model-selection blob named by them is byte-identical
# at 4265dcae, while post-fleet56 feature diffs do not touch those seams.
defects=[]
for d in base['defects']:
    x=dict(d)
    x.pop('fleet55_classification', None)
    x['fleet56_classification']='residual at fleet56 candidate 71192adb; independently rechecked rather than copied'
    x['fleet56_to_fleet57_assessment']='still residual at 4265dcae: direct implicated Rust blob byte-identical to fleet56 unless otherwise noted; post-fleet56 feature diff does not intersect the seam'
    x['status']='residual-confirmed-static'
    x['fleet45_overlap']=x.get('fleet45_overlap','residual/stale-carried-forward').replace('residual/stale-carried-forward','residual/stale-carried-forward')
    if 'source-object-hashes.json' not in x['evidence']: x['evidence'].append('source-object-hashes.json')
    if 'post-fleet56-feature-overlap.json' not in x['evidence']: x['evidence'].append('post-fleet56-feature-overlap.json')
    defects.append(x)
# Correct and sharpen STS-104 for a fact visible in the exact candidate: an invalidation
# bridge implementation exists in models_host.rs, but the live constructors bypass it.
for x in defects:
    if x['id']=='STS-104':
        x['defect']=(
            'NativeModelsSection loads its provider/settings snapshot when first opened and after its own edits, but the live section itself has no settings/document-updated, credentials/record-updated, credentials/reference-updated, llm/adapters-updated, or connection/reset subscription. main.rs separately constructs ModelsSettingsStore with NativeModelsHost::new and NativeModelsSection::new; it never calls models_host::build_models_store, the only construction path that would spawn the invalidation bridge. Exact tree grep finds build_models_store only at its definition (migration overlap text aside), so the apparently oracle-like bridge in models_host.rs is dead product wiring for the live desktop Models page. ensure_loaded returns unless status is Idle, so revisiting the section does not resynchronize it. The oracle explicitly refreshes an already loaded Models store on all those pushed invalidations/reset.'
        )
        x['evidence']=list(dict.fromkeys(x['evidence']+['excerpts/rust-models-host-invalidation-bridge.txt','build-models-store-usage.txt']))
# Runtime corroboration annotations when available.
if runtime_status=='completed':
    for x in defects:
        if x['id']=='STS-001':
            rp=(runtime_analysis.get('restart_probe') or {})
            if rp.get('initial_session_follow_opened') and rp.get('restart_events_opened') and not rp.get('restart_session_follow_opened'):
                x['runtime_corroboration']='replacement Host generation reopened $events but no replacement session/follow during the measured window'
                x['status']='residual-confirmed-static-and-runtime'
            else:
                x['runtime_corroboration']='runtime restart measurement inconclusive; static proof remains decisive'
        if x['id']=='STS-103':
            sp=(runtime_analysis.get('settings_probe') or {})
            if sp.get('gpui_settings_describe_after_mutation') and not sp.get('gpui_model_catalog_after_mutation'):
                x['runtime_corroboration']='external settings mutation produced settings/document-updated and a GPUI settings/describe request without session/modelCatalog'
                x['status']='residual-confirmed-static-and-runtime'
            else:
                x['runtime_corroboration']='runtime settings mutation measurement inconclusive; static proof remains decisive'
passing=[]
for d in base['passing_overlap']:
    x=dict(d)
    x['fleet56_classification']=x.pop('fleet55_classification','fixed at fleet56')
    x['fleet56_to_fleet57_assessment']='still passing at 4265dcae: terminal client model blob byte-identical and close() still joins operation_lock before remote.close'
    x['status']='fixed-still-passing-static'
    if 'post-fleet56-feature-overlap.json' not in x['evidence']: x['evidence'].append('post-fleet56-feature-overlap.json')
    passing.append(x)
rows=[]
for x in defects:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'fail','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
for x in passing:
    rows.append({'id':x['id'],'surface':x['surface'],'result':'pass','classification':x['status'],'severity':x['severity'],'fleet45_overlap':x['fleet45_overlap'],'evidence':x['evidence']})
rows.append({'id':'RUNTIME','surface':'fresh binary runtime measurement','result':'pass' if runtime_status=='completed' else 'blocked','classification':runtime_note,'severity':'info','evidence':['freshness.json','runtime-summary.json','runtime-analysis.json','logs/runtime-actions.jsonl']})
result={
 'lane':'sync-terminal-settings-residual','status':'fail','central_commit':NEW,'generated_at':utc(),'defect_count':len(defects),'active_defect_count':len(defects),'passing_overlap_count':len(passing),'fleet56_baseline_commit':OLD,
 'candidate_change_assessment':{
   'summary':'fleet56 71192adb→fleet57 4265dcae leaves every direct lane-implicated GPUI/session/terminal/model-selection blob byte-identical: remote.rs, main.rs, questions.rs, models_settings.rs, models_host.rs, u003 session/manager/assistant_stream/wire, u004b terminal, u004c model, ui-core interaction, and u142b model selection. The changed post-fleet56 files are browser presentation/prompt timezone/context rows, remote-connection status/pairing, sandbox approvals, subagent metadata, workspace paths, node worker plumbing, and a title projection test expectation; they do not repair the synchronization seams.',
   'not_blindly_copied':True,
   'mechanical_files':['source-object-hashes.json','blob-comparison-fleet56-to-candidate.txt','post-fleet56-feature-overlap.json','diffstat-fleet56-to-candidate-full.txt','diff-names-fleet56-to-candidate-full.txt','diff-fleet56-to-candidate-remote-connection.txt','diff-fleet56-to-candidate-adjacent-sync.txt'],
   'new_lane_defects_found':0,
   'post_fleet56_features_reviewed':['Web failed-turn/context/error layout, browser time zone prompts, injected-context disclosures: browser_app/browser_transcript/css diffs are presentation and prompt payload changes; they do not alter GPUI remote.rs/questions.rs/main.rs synchronization.','oracle Bash request schema and live subagent tool descriptions: package/node-worker/subagent changes have no terminal controller, session-follow, settings invalidation, or model picker generation overlap.','rooted session file paths in sidebar addresses: workspace-path change only; no lane seam.','native desktop remote connection status/pairing: desktop_remote adds remoteConnection/status and pairingRequests endpoints and app-boot adds the pairing service; oracle uses polling for this surface, and no lane repair terms or GPUI synchronization code changed.','standalone file sandbox approvals: sandbox/ui-approval changes do not implement GPUI approval/request waterfall handling.','shipped session-title projection: candidate diff is a title registration test expectation in projection_publication.rs, not transport revision/reconnect/repair behavior.']
 },
 'defects':defects,'passing_overlap':passing,
 'runtime':{'status':runtime_status,'note':runtime_note,'binary_manifest_verified':bool((fresh.get('files') or {}).get('dsh',{}).get('manifest_match') and (fresh.get('files') or {}).get('dsh-gpui',{}).get('manifest_match')),'manifest_built_at':(fresh.get('manifest') or {}).get('built_at'),'dsh_sha256':(fresh.get('files') or {}).get('dsh',{}).get('sha256'),'dsh_gpui_sha256':(fresh.get('files') or {}).get('dsh-gpui',{}).get('sha256'),'summary':runtime_summary,'analysis':runtime_analysis},
 'oracle':json.loads((ART/'oracle-revision.txt').read_text()) if (ART/'oracle-revision.txt').exists() else {},'oracle_path':'/Users/devin/repos/deepseek-harness'
}
matrix={'lane':'sync-terminal-settings-residual','central_commit':NEW,'generated_at':result['generated_at'],'overall':'fail','defect_count':len(defects),'rows':rows}
(ART/'result.json').write_text(json.dumps(result,indent=2)+'\n')
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
print(json.dumps({'result':str(ART/'result.json'),'defect_count':len(defects),'runtime_status':runtime_status},indent=2))
