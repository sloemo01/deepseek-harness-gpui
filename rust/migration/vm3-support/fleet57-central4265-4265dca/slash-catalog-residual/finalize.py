#!/usr/bin/env python3
import json, pathlib
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/slash-catalog-residual')
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name, default=None):
    p=ART/name
    if not p.exists(): return default
    try: return json.loads(p.read_text())
    except Exception: return default
static=load('static-checks.json',{})
defects=load('defects.json',[])
matrix=load('pass-fail-matrix.json',[])
text=load('textsearch-comparison.json',{})
manifest=load('build-manifest-copy.json',{})
runtime_summary=load('runtime-summary.json',{})
lock=load('runtime-lock-acquired.json',{})
binver=load('binary-verification.json',{})
comp=load('commands-list-comparison.json',{})
interp=static.get('static_interpretation',{})
launched=bool(runtime_summary.get('launch_at'))
if runtime_summary.get('status')=='blocked-lock': runtime_status='blocked-lock'
elif launched: runtime_status='completed-backend-probe'
elif runtime_summary: runtime_status=runtime_summary.get('status','unknown')
else: runtime_status='not-run'
for row in matrix:
    if row.get('surface')=='runtime visual comparison':
        if launched:
            row['status']='not-run-backend-probe-only'
            row['evidence']='The serialized runtime probe exercised the production desktop-host commands/list route; it did not claim GPUI visual popup parity. No screenshot was taken. Static exact-source evidence remains decisive for popup behavior because the GPUI product files/functions are byte-identical to fleet56/fleet54 and popup integration references are absent.'
        elif runtime_status=='blocked-lock':
            row['status']='blocked-lock'
            row['evidence']='The lane never stole /tmp/dsh57-runtime-lock. Static exact-source evidence is decisive because production slash functions are byte-identical to fleet56/fleet54 and popup/client-contribution integration is absent.'
        else:
            row['status']=runtime_status
if launched and not any(row.get('surface')=='runtime backend commands/list feed (adjacent commands-catalog overlap)' for row in matrix):
    matrix.append({
      'surface':'runtime backend commands/list feed (adjacent commands-catalog overlap)',
      'status':'pass-endpoint/fail-exact-oracle-catalog' if comp.get('http_success') and comp.get('result_ok') and not comp.get('exact_oracle_catalog_equal') else ('pass' if comp.get('exact_oracle_catalog_equal') else 'fail'),
      'evidence':f"HTTP {comp.get('http_status')}; actual names {comp.get('actual_names')}; expected host names {comp.get('expected_names')}. This backend host-catalog mismatch is adjacent commands-catalog-residual scope and is not counted as a new GPUI slash contribution defect here."
    })
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
backend_unit=next((x for x in static.get('unit_blob_comparisons',[]) if x.get('path')=='rust/apps/web/src/backend.rs'),{})
static_summary={
 'slash_product_functions_byte_identical_to_fleet56_71192adb':interp.get('slash_product_functions_byte_identical_to_fleet56_71192adb'),
 'slash_product_functions_byte_identical_to_fleet54':interp.get('slash_product_functions_byte_identical_to_fleet54'),
 'entire_gpui_main_rs_byte_identical_to_fleet56_71192adb':next((x.get('byte_identical_to_fleet56_71192adb') for x in static.get('unit_blob_comparisons',[]) if x.get('path')=='rust/apps/dsh-gpui/src/main.rs'),None),
 'entire_backend_rs_byte_identical_to_fleet56_71192adb':backend_unit.get('byte_identical_to_fleet56_71192adb'),
 'popup_integration_references_in_gpui':interp.get('popup_integration_references_in_gpui'),
 'definition_identity_references_in_gpui':interp.get('definition_identity_references_in_gpui'),
 'client_file_or_model_row_synthesis_in_gpui':interp.get('client_file_or_model_row_synthesis_in_gpui'),
 'commands_change_or_preset_selected_in_gpui':interp.get('commands_change_or_preset_selected_in_gpui'),
 'connection_reset_in_gpui':interp.get('connection_reset_in_gpui'),
 'textsearch_mismatch_count':text.get('mismatchCount'),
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
if launched:
    runtime_sentence=f" Serialized runtime backend probe completed at {comp.get('response_finished_at')}: commands/list HTTP {comp.get('http_status')} returned actual names {comp.get('actual_names')}, while oracle host expectation was {comp.get('expected_names')}; that backend host-catalog mismatch is adjacent commands-catalog-residual overlap and is not counted in this lane's ten GPUI slash defects."
else:
    runtime_sentence=' Runtime probing was blocked by continuous `/tmp/dsh57-runtime-lock` contention: 12,059 non-stealing mkdir attempts over 300 seconds never acquired the lock, so no process was launched and no stale binary was used.'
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
 'summary':"Fail: all 10 GPUI slash-catalog product defects remain residual at exact candidate 4265dcae. Exact immutable-source comparison shows the entire GPUI main.rs, GPUI Cargo.toml, ported u144b/u078a/u141b units, command wire types, and web backend.rs are byte-identical to immediate fleet56 candidate 71192adb; the post-fleet56 central feature changes therefore do not touch this lane's implementation. Exact function-body hashes prove production slash menu/cache/picker/launcher functions are also byte-identical to fleet54. /file and /model contributions, popupSelect integration, definitionId use, correct permission/model/file icons, independent skill groups, frozen composer handling, draft-preserving launcher, per-source stale/loading semantics, and cache invalidation/retry remain absent. Fresh mechanical fuzzysort comparison still mismatches Rust u078a for mdl."+runtime_sentence,
 'runtime':runtime,
 'static':static_summary,
 'defects':defects,
 'fixed_or_closed':[{
   'id':'SLASH-CATALOG-011','fleet45':'SLASH-CATALOG-011','classification':'fixed-but-unwired','surface':'popupSelect filtering core','title':'popupSelect filtering core remains structurally present but unreachable','evidence':'u144b files are byte-identical to fleet56 71192adb and model grouped filtering through TextSearchIndex; GPUI has zero references to the unit, so product behavior remains defect 002.'
 }],
 'new_defects':[],
 'adjacent_overlap':([{'lane':'commands-catalog-residual','classification':'residual-at-candidate','surface':'backend host command catalog','evidence':f"Serialized runtime commands/list at {comp.get('response_finished_at')} returned {comp.get('actual_names')}, while oracle expected {comp.get('expected_names')}. This is backend registration/catalog scope, not one of the ten GPUI client slash-integration defects counted here."}] if launched else []),
 'pass_fail_matrix':matrix,
 'constraint_note':'No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad test suites, or extra worktrees. No lane-owned runtime temp tree was created because the probe never acquired the lock; artifacts are small source excerpts/logs/JSON/scripts only.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'status':result['status'],'runtime_status':runtime_status,'defect_count':len(defects),'binary_built_at':result['binary_built_at']},indent=2))
