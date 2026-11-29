#!/usr/bin/env python3
import json,pathlib
from datetime import datetime,timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/slash-catalog-residual')
CAND='71192adb8480ad4c6102f808a241edc620829e61'
def utc():return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
 p=ART/name
 if not p.exists():return default
 try:return json.loads(p.read_text())
 except Exception:return default
static=load('static-checks.json',{})
defects=load('defects.json',[])
matrix=load('pass-fail-matrix.json',[])
text=load('textsearch-comparison.json',{})
manifest=load('build-manifest-copy.json',{})
runtime_summary=load('runtime-summary.json',{})
lock=load('runtime-lock-acquired.json',{})
binver=load('binary-verification.json',{})
interp=static.get('static_interpretation',{})
launched=bool(runtime_summary.get('launch_at'))
if runtime_summary.get('status')=='blocked-lock':
    runtime_status='blocked-lock'
elif launched:
    runtime_status='completed-backend-probe'
elif runtime_summary:
    runtime_status=runtime_summary.get('status','unknown')
else:
    runtime_status='not-run'
# Update matrix runtime row and add backend probe row when available.
for row in matrix:
    if row.get('surface')=='runtime visual comparison':
        if launched:
            row['status']='not-run-backend-probe-only'
            row['evidence']='The serialized runtime probe exercised the production desktop-host commands/list route; it did not claim GPUI visual popup parity. No screenshot was taken. Static exact-source evidence remains decisive for popup behavior because the GPUI product functions are byte-identical to fleet55/fleet54 and popup integration references are absent.'
        elif runtime_status=='blocked-lock':
            row['status']='blocked-lock'
            row['evidence']='The lane never stole /tmp/dsh56-runtime-lock. Static exact-source evidence is decisive because production slash functions are byte-identical to fleet55/fleet54 and popup/client-contribution integration is absent.'
        else:
            row['status']=runtime_status
if launched and not any(row.get('surface')=='runtime backend commands/list feed (adjacent commands-catalog overlap)' for row in matrix):
    comp=load('commands-list-comparison.json',{})
    matrix.append({
      'surface':'runtime backend commands/list feed (adjacent commands-catalog overlap)',
      'status':'pass-endpoint/fail-exact-oracle-catalog' if comp.get('http_success') and comp.get('result_ok') and not comp.get('exact_oracle_catalog_equal') else ('pass' if comp.get('exact_oracle_catalog_equal') else 'fail'),
      'evidence':f"HTTP {comp.get('http_status')}; actual names {comp.get('actual_names')}; expected host names {comp.get('expected_names')}. This backend host-catalog mismatch is adjacent commands-catalog-residual scope and is not counted as a new GPUI slash contribution defect here."
    })
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
static_summary={
 'slash_product_functions_byte_identical_to_fleet55_973e':interp.get('slash_product_functions_byte_identical_to_fleet55_973e'),
 'slash_product_functions_byte_identical_to_fleet54':interp.get('slash_product_functions_byte_identical_to_fleet54'),
 'popup_integration_references_in_gpui':interp.get('popup_integration_references_in_gpui'),
 'definition_identity_references_in_gpui':interp.get('definition_identity_references_in_gpui'),
 'client_file_or_model_row_synthesis_in_gpui':interp.get('client_file_or_model_row_synthesis_in_gpui'),
 'commands_change_or_preset_selected_in_gpui':interp.get('commands_change_or_preset_selected_in_gpui'),
 'connection_reset_in_gpui':interp.get('connection_reset_in_gpui'),
 'textsearch_mismatch_count':text.get('mismatchCount'),
 'backend_commands_list_registration_block_byte_identical_to_fleet55_973e':interp.get('backend_commands_list_registration_block_byte_identical_to_fleet55_973e'),
 'backend_live_registry_anchor':'rust/apps/web/src/backend.rs:5685-5697 reads the live registry with preset scoping; this is not a GPUI contribution/popup/cache integration fix'
}
runtime={
 'status':runtime_status,
 'manifest_candidate_commit':manifest.get('candidate_commit'),
 'manifest_built_at':manifest.get('built_at'),
 'binary_exact_manifest_match':all((binver.get('files') or {}).get(n,{}).get('sha256_match') and (binver.get('files') or {}).get(n,{}).get('size_match') for n in ('dsh','dsh-gpui')) if binver else None,
 'launch_at':runtime_summary.get('launch_at'),
 'ready_at':runtime_summary.get('ready_at'),
 'screenshot_at':None,
 'finished_at':runtime_summary.get('finished_at'),
 'lock_attempt':lock,
 'runtime_summary':runtime_summary,
 'note':'Static exact-source evidence is decisive for the ten GPUI product defects; runtime probe is corroborating backend evidence only. No stale binary was used.'
}
result={
 'lane':'slash-catalog-residual',
 'status':'fail',
 'candidate_commit':CAND,
 'central_commit':CAND,
 'oracle_repo_head':static.get('oracle_repo_head'),
 'artifact_dir':str(ART),
 'generated_at':utc(),
 'binary_built_at':manifest.get('built_at') if launched else '',
 'defect_count':len(defects),
 'summary':'Fail: all 10 fleet54/fleet55 GPUI slash-catalog product defects remain residual at exact candidate 71192adb. Exact function-body hashes prove production slash menu/cache/picker/launcher functions are byte-identical to both 973e205 and fleet54; /file and /model contributions, popupSelect integration, definitionId use, correct permission/model/file icons, independent skill groups, frozen composer handling, draft-preserving launcher, per-source stale/loading semantics, and cache invalidation/retry remain absent. Fresh mechanical fuzzysort comparison still mismatches Rust u078a for mdl. Post-fleet55 main.rs edits are unrelated question-reply/settings/test changes; backend commands/list registration is unchanged and still not a GPUI integration fix.' + (' Serialized runtime backend probe completed: commands/list returned export/feedback/permission only, missing oracle host compact/goal/plan; that backend host-catalog mismatch is adjacent commands-catalog-residual overlap and is not counted in this lane\'s ten GPUI slash defects.' if launched else ' Runtime probing was blocked by continuous lock contention; no process was launched and no lock was stolen.'),
 'runtime':runtime,
 'static':static_summary,
 'defects':defects,
 'fixed_or_closed':[{
   'id':'SLASH-CATALOG-011','fleet45':'SLASH-CATALOG-011','classification':'fixed-but-unwired','surface':'popupSelect filtering core','title':'popupSelect filtering core remains structurally present but unreachable','evidence':'u144b files are byte-identical to fleet55 and model grouped filtering through TextSearchIndex; GPUI has zero references to the unit, so product behavior remains defect 002.'
 }],
 'new_defects':[],
 'adjacent_overlap':([{'lane':'commands-catalog-residual','classification':'residual-at-candidate','surface':'backend host command catalog','evidence':'Serialized runtime commands/list at 2026-11-29T13:19:30Z returned only export/feedback/permission, while oracle expected compact/export/feedback/goal/permission/plan. This is backend registration/catalog scope, not one of the ten GPUI client slash-integration defects counted here.'}] if launched else []),
 'pass_fail_matrix':matrix,
 'constraint_note':'No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad test suites, or extra worktrees. Temporary runtime state is cleaned by the probe; artifacts are small source excerpts/logs/JSON only.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'status':result['status'],'runtime_status':runtime_status,'defect_count':len(defects),'binary_built_at':result['binary_built_at']},indent=2))
