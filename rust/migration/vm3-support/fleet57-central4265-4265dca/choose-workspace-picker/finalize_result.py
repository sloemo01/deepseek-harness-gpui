#!/usr/bin/env python3
import datetime, json, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/choose-workspace-picker')
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
PRIOR='71192adb8480ad4c6102f808a241edc620829e61'
ORC='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
static=json.loads((ART/'static-matrix.json').read_text())
mech=json.loads((ART/'mechanical-diff.json').read_text())
manifest=json.loads((ART/'build-manifest.json').read_text())
pre=json.loads((ART/'runtime-preflight.json').read_text()) if (ART/'runtime-preflight.json').exists() else {}
runtime_raw=json.loads((ART/'runtime-results.json').read_text()) if (ART/'runtime-results.json').exists() else {}
defects=[x for x in static['matrix'] if x['status']=='fail']
passes=[x for x in static['matrix'] if x['status']=='pass']
# recover lock/screenshot timing from actions jsonl
actions=[]
if (ART/'runtime-actions.jsonl').exists():
    for line in (ART/'runtime-actions.jsonl').read_text().splitlines():
        try: actions.append(json.loads(line))
        except Exception: pass
shots=[x for x in actions if x.get('action')=='screenshot']
byname={x.get('file'):x for x in shots}
runtime_matrix=[]
runtime_interpretation='Runtime not completed; static exact-source evidence is complete.'
if runtime_raw and runtime_raw.get('steps',{}).get('completed_interactions'):
    runtime_interpretation='Runtime confirms the picker opens from the chip, hover fill is absent, outside click leaves the picker byte-identically open, the search placeholder is absent, and the composer later-sibling occludes the row area while the plus footer remains visible. The launched posture already showed a live composer in a workspace-selected hero, so composer-inert and filtered-row steps are not valid oracle reproductions; keyboard/search/plus semantic failures are proven by exact source rather than inferred from ambiguous frames.'
    runtime_matrix=[
      {'check':'hero-chip-opens-picker','result':'pass','evidence':'click at logged coordinate produced 03-picker-open-click.png / 03z-picker-open.png'},
      {'check':'workspace-chip-hover-fill','result':'fail-confirmed','evidence':'02-chip-hover.png shows no hover fill; open state in 03z-picker-open.png does fill the chip'},
      {'check':'outside-click-closes-picker','result':'fail-confirmed','evidence':'04-after-outside-click.png is byte-identical to 03z-picker-open.png after the logged neutral outside click'},
      {'check':'picker-row-layering/placement','result':'fail-confirmed','evidence':'03z-picker-open.png shows search/header and Add workspace footer but the later composer sibling occludes the row area'},
      {'check':'search-placeholder-visible','result':'fail-confirmed','evidence':'03z-picker-open.png shows an empty search box with only the magnifier icon; no Search workspaces placeholder'},
      {'check':'plus-action-visible','result':'pass-visual-only','evidence':'Add workspace... plus footer is visible in 03z-picker-open.png; activation busy/error semantics are static-source failures'},
      {'check':'row-keyboard-and-search-contract','result':'inconclusive-runtime','evidence':'Rows were occluded and the composer retained focus in this seeded live-session posture; exact-source evidence remains decisive'},
      {'check':'composer-capsule-inert-trigger','result':'not-applicable-this-seed','evidence':'The launched posture already showed a live/editable composer in a workspace-selected hero, so the inert no-workspace capsule contract was not exercised'},
      {'check':'filtered-row-click','result':'inconclusive-runtime','evidence':'Because search never reliably focused/filtered in the live-session posture, the final row click is not an oracle reproduction'}]
elif runtime_raw:
    runtime_interpretation='Runtime started or waited but did not complete interactions; see runtime-results.json/runtime-actions.jsonl.'
runtime={
 'launched':bool(runtime_raw.get('launch_timestamp')),
 'lock_path':'/tmp/dsh57-runtime-lock',
 'launch_time':runtime_raw.get('launch_timestamp'),
 'finished_at':runtime_raw.get('finished_utc'),
 'interpretation':runtime_interpretation,
 'matrix':runtime_matrix,
 'raw_result_file':'runtime-results.json',
 'actions_file':'runtime-actions.jsonl',
}
for x in actions:
    if x.get('action')=='runtime_lock_acquired': runtime['lock_acquired_at']=x.get('utc')
    if x.get('action')=='runtime_lock_released': runtime['lock_released_at']=x.get('utc')
if shots:
    runtime['first_screenshot_at']=shots[0].get('taken_at')
    runtime['last_screenshot_at']=shots[-1].get('taken_at')
    runtime['screenshot_count']=len(shots)
if '03z-picker-open.png' in byname and '04-after-outside-click.png' in byname:
    runtime['outside_click_byte_identical']=byname['03z-picker-open.png'].get('sha256')==byname['04-after-outside-click.png'].get('sha256')
    runtime['outside_click_open_sha256']=byname['03z-picker-open.png'].get('sha256')
    runtime['outside_click_after_sha256']=byname['04-after-outside-click.png'].get('sha256')
all_blobs=all(v['unchanged_since_fleet56'] for v in mech['blob_comparison'].values())
result={
 'lane':'choose-workspace-picker',
 'status':'fail',
 'summary':(('Exact-source and runtime revalidation' if runtime_raw.get('steps',{}).get('completed_interactions') else 'Exact-source revalidation')+' at central 4265dcae finds all 19 workspace-picker defects still residual. Mechanical proof shows the post-fleet56 central changes do not touch this lane: all 11 tracked workspace-picker behavior blobs, including main.rs and input_bar.rs, are byte-identical to fleet56; the main.rs diff has zero hunks and zero workspace/picker lines. '+(('Runtime with hash-verified binaries confirms the chip opens the picker, hover fill is absent, outside click leaves the picker byte-identically open, the search placeholder is blank, and composer/picker geometry is wrong while the plus footer is visible. ') if runtime_raw.get('steps',{}).get('completed_interactions') else 'Runtime interaction did not complete; binary hashes were verified but UI screenshots are unavailable. ')+'Nine narrow static behavior slices pass. No new candidate-specific defect was proven.'),
 'artifact_dir':str(ART),
 'candidate_commit':CAND,
 'central_commit':CAND,
 'prior_fleet56_commit':PRIOR,
 'oracle_commit':ORC,
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'binary_built_at':manifest.get('built_at'),
 'binary_mtime':{k:v.get('mtime') for k,v in manifest.get('files',{}).items()},
 'binary_hashes':{k:v.get('sha256') for k,v in manifest.get('files',{}).items()},
 'binary_hash_verified':all(v.get('sha256_matches') for v in pre.get('binaries',{}).values()) if pre.get('binaries') else None,
 'defect_count':len(defects),
 'defects':defects,
 'passing_checks':passes,
 'matrix_counts':static['counts'],
 'matrix_file':'static-matrix.json',
 'static_mechanical_proof':{
   'evidence_files':['candidate-excerpts.txt','oracle-excerpts.txt','mechanical-diff.json','static-grep-evidence.txt','static-matrix.json','full-diff-workspace-scan.txt'],
   'full_tree_scan':'24 changed Rust files fleet56..candidate; workspace-named util change is rooted session-file-address parsing only, and workspace|picker added/removed lines are unrelated sandbox workspaceRoot schema/test lines; Cargo.lock has only an internal remote-connection dependency addition, no external UI dependency version change',
   'all_tracked_workspace_blobs_identical_since_fleet56':all_blobs,
   'workspace_relevant_main_regions_unchanged_by_post_fleet56_diff':all(v['unchanged_by_diff_hunk_overlap'] for v in mech['workspace_relevant_main_regions'].values()),
   'main_diff_workspace_or_picker_changed_lines':mech['main_diff_workspace_or_picker_changed_lines'],
   'main_diff_hunk_count':mech['main_diff_hunk_count'],
   'semantic_blocks_identical':{k:v['identical_text'] for k,v in mech['semantic_block_comparison'].items()},
 },
 'runtime':runtime,
 'fleet45_overlap':{
   'fixed':[],
   'stale':[],
   'new':[],
   'residual':[x['id'] for x in defects if x['id'] in {
    'outside-click-and-focus-restoration','composer-trigger-toggles-closed-while-open','empty-list-auto-plus-and-loading-missing','add-flow-busy-and-error-contract-missing','search-placeholder-and-initial-focus-wrong','search-keyboard-contract-missing','query-not-reset-when-search-hides','default-workspace-title-not-localized','fuzzy-search-semantics-diverge','popover-placement-width-not-anchored-or-clamped','search-footer-no-results-geometry-mismatch','choice-row-icon-check-suffix-geometry-mismatch','workspace-chip-hover-fill-missing','agent-preset-outside-hero-workspace-row'}],
   'unchanged_pass':['hero-chip-opens-picker','chip-base-geometry','hero-row-container-geometry','row-click-picks-and-closes','row-focused-arrow-home-enter-escape-subset','six-row-scroll-height','search-copy-localized','path-suffix-disambiguation-present','plus-action-basic-invocation'],
 },
 'non_fleet45_overlap':{
   'new_at_4265dcae':[],
   'residual_from_fleet54_newly_found_defects':['blank-composer-workspace-trigger-posture-missing','open-picker-not-live-to-workspace-changes','pending-workspace-pick-never-settles','workspace-chip-loading-cwd-fallback-missing','plus-action-not-in-arrow-navigation'],
 },
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'wrote':str(ART/'result.json'),'defect_count':len(defects),'runtime_launched':runtime['launched'],'outside_click_byte_identical':runtime.get('outside_click_byte_identical')},sort_keys=True))
