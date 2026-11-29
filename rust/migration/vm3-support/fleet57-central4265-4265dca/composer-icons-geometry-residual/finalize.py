#!/usr/bin/env python3
"""Assemble fleet57 composer-icons-geometry-residual evidence.md and result.json."""
import json, datetime, hashlib
from pathlib import Path
ART=Path(__file__).resolve().parent
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
LANE='composer-icons-geometry-residual'

def load(name):
    return json.loads((ART/name).read_text())
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest() if p.exists() else None

matrix=load('static-matrix.json')
central=load('central-delta-analysis.json')
binary=load('binary-verification-full.json')
cor=load('corroborating-runtime-provenance.json')
hero=load('corroborating-hero-runtime-provenance.json')
stability=load('relevant-source-object-stability.json')
focused=load('focused-main-inputbar-stability.json')
checks=matrix['checks']
defects=[x for x in checks if x['id'].startswith('defect-') and x['status']=='fail']
passes=[x for x in checks if x['status']=='pass']
# Optional own runtime probe output. The lane normally uses corroborating exact-binary evidence;
# if the serialized waiter later completes, its data is incorporated without changing static verdicts.
own_results_path=ART/'logs/runtime-results.json'
own_results=json.loads(own_results_path.read_text()) if own_results_path.exists() else None
own_shots=[]
if own_results:
    own_shots=own_results.get('screenshots',[])
own_hero_complete=bool(own_shots) and any(x.get('file')=='02-hero-composer-center.png' for x in own_shots)
visual_confirms=['defect-hero-agent-preset-row-split','defect-model-trigger-icon-seat-visible-always-present','pass-round-button-diameter','pass-plus-artwork','pass-send-and-spinner-artwork']
visual_scope='Exact-candidate runtime-smoke hero screenshots directly confirm the split workspace/Standard-mode rows, the always-visible leading model glyph, circular plus, and circular primary send. Exact-candidate memory-base-light evidence independently corroborates the model glyph.'
summary=(f'FAIL: exact candidate {COMMIT[:8]} still has all 12 composer icon/geometry/model/mode-row defects. '
         'The post-fleet56 central delta changes no direct native-GPUI composer implementation object; all 11 tracked objects and focused defect-bearing regions are byte-identical to fleet56 central7119. '
         'Exact-candidate runtime evidence visually confirms the split hero mode row and leading model glyph at normal width; 13 prior fixes remain passing.')
runtime_evidence={
 'binary_verification':'binary-verification-full.json',
 'binary_built_at':binary['binary_built_at'],
 'corroborating_memory_light':'corroborating-runtime-provenance.json',
 'corroborating_crop':'corroborating-crops/memory-light-composer-model-row-crop.png',
 'corroborating_hero_runtime':'corroborating-hero-runtime-provenance.json',
 'corroborating_hero_crops':['corroborating-crops/exact-candidate-hero-workspace-mode-rows.png','corroborating-crops/exact-candidate-hero-composer-control-row.png','corroborating-crops/exact-candidate-hero-center.png'],
 'visual_confirms':visual_confirms,
 'visual_scope':visual_scope,
 'own_probe':own_results if own_results else {
   'status':'not-launched-by-this-lane',
   'reason':'shared runtime lock remained occupied by other lanes; exact-candidate serialized runtime-smoke and memory-base-light screenshots supplied sufficient visual corroboration, so this lane did not steal or bypass the lock',
   'actions':'logs/runtime-actions.jsonl'
 }
}
static_evidence={
 'matrix':'static-matrix.json',
 'defects_and_passes':'defects-and-passes.json',
 'pass_fail_exact_csv':'pass-fail-matrix-exact.csv',
 'pass_fail_exact_json':'pass-fail-matrix-exact.json',
 'central_delta':'central-delta-analysis.json',
 'object_stability':'relevant-source-object-stability.json',
 'focused_main_stability':'focused-main-inputbar-stability.json',
 'targeted_grep':'targeted-grep.log',
 'cargo_lock_diff':'cargo-lock-diff.txt',
 'oracle_source_hashes':'oracle-source-object-hashes.json',
 'excerpts_dir':'excerpts/'
}
result={
 'lane':LANE,
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(ART),
 'defect_count':len(defects),
 'central_commit':COMMIT,
 'candidate_commit':COMMIT,
 'binary_built_at':binary['binary_built_at'],
 'binary_sha256':binary['files']['dsh-gpui']['sha256'],
 'generated_at':utc(),
 'oracle_commit':matrix['oracle_commit'],
 'fleet56_commit_compared':matrix['fleet56_commit_compared'],
 'pass_count':len(passes),
 'defects':[x for x in checks if x['id'].startswith('defect-')],
 'passes':passes,
 'fleet45_overlap_counts':matrix['fleet45_counts'],
 'fleet45_revalidation_class_counts':{'fixed':10,'stale':0,'residual':12,'new':0,'unchanged_pass':3,'note':'residual total includes 10 residual, 1 residual-changed, and 1 post-fleet45 regression-residual defect; fixed/unchanged-pass rows are passes, not defects'},
 'runtime_evidence':runtime_evidence,
 'static_evidence':static_evidence,
 'central_delta_conclusion':central['conclusion'],
 'direct_composer_file_change_count':central['direct_composer_file_change_count'],
 'all_tracked_objects_identical_to_fleet56':all(v.get('identical_to_fleet56') for v in stability.values()),
 'focused_regions_identical_to_fleet56':focused['all_focused_regions_identical'],
 'no_new_defect_identified':True,
 'validation_boundary':'native GPUI composer; Web browser_app/browser_shell composer-adjacent diffs were inspected and classified as non-native/non-geometry for this lane'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
# Markdown evidence
lines=[]
lines.append('# fleet57 composer-icons-geometry-residual evidence\n')
lines.append(f'Lane: `{LANE}`  ')
lines.append(f'Candidate: `{COMMIT}`  ')
lines.append(f'Immediate baseline compared: fleet56 central `{matrix["fleet56_commit_compared"]}`  ')
lines.append(f'Oracle: `{matrix["oracle_commit"]}` (TypeScript oracle HEAD)  ')
lines.append(f'Verdict: **FAIL — {len(defects)} residual/changed defects, {len(passes)} passes**\n')
lines.append('## Runtime freshness and serialization\n')
lines.append(f'- `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names candidate exactly `{COMMIT}`; build time `{binary["binary_built_at"]}`.')
fv=binary['files']['dsh-gpui']
lines.append(f'- This lane verified `/Users/devin/dsh-fleet57-runtime/dsh-gpui` at `{binary["verified_at"]}`: sha256 `{fv["sha256"]}`, exactly matching the manifest; mtime `{fv["mtime_utc"]}`. See `binary-verification-full.json`.')
lines.append(f'- Exact-candidate serialized corroboration from lane `memory-base-light`: lock acquired `{cor["source_lock_acquired_utc"]}`, first `dsh-gpui` process sample `{cor["source_launch_observed"]["first_sample_utc"]}` (pid {cor["source_launch_observed"]["shell_pid"]}, 25 ms after exec), screenshot `{cor["source_screenshot_taken_utc"]}`, lock released `{cor["source_lock_released_utc"]}`. The source binary hash is the same manifest hash. Provenance: `corroborating-runtime-provenance.json`.')
lines.append('- Crop `corroborating-crops/memory-light-composer-model-row-crop.png` shows a leading data/model glyph before `Select model` at normal width and the circular primary send button. Compare `oracle-crops/oracle-hero-control-row-crop.png` / `oracle-crops/oracle-model-trigger-normal-width-crop.png`, where the normal-width oracle trigger hides that glyph. This visually confirms `defect-model-trigger-icon-seat-visible-always-present` and corroborates the send-button geometry passes. The source Preview Notice occludes left-side controls, so the crop is not used for plus/permission or hero workspace-row conclusions.')
lines.append(f'- Exact-candidate serialized corroboration from lane `runtime-smoke-version-preview`: lock acquired `{hero["lock_acquired_utc"]}`, binary launched `{hero["launch_utc"]}` as pid {hero["launch_pid"]}, clean post-modal window screenshot `{hero["underlying_window_screenshot_utc"]}`, center crop `{hero["source_center_crop_utc"]}`. Provenance: `corroborating-hero-runtime-provenance.json`.')
lines.append('- Crops `corroborating-crops/exact-candidate-hero-workspace-mode-rows.png` and `corroborating-crops/exact-candidate-hero-composer-control-row.png` directly show `default-workspace` on one row, `Standard mode` centered on a following row, circular plus, Workspace Write, the extra leading data/model glyph before `Select model`, and circular primary send. Compare oracle crops `oracle-crops/oracle-hero-workspace-row-crop.png` and `oracle-crops/oracle-hero-control-row-crop.png`: the oracle keeps workspace/Standard mode in one row and hides the normal-width model glyph. This visually confirms defects 7 and 10 plus the circular icon geometry passes.')
if own_hero_complete:
    lines.append('- This lane\'s own serialized probe also completed; see `logs/runtime-results.json` and `screenshots/`.')
else:
    lines.append('- This lane did not bypass or steal `/tmp/dsh57-runtime-lock`. Its own waiter never launched the app before exact-candidate cross-lane visual evidence became sufficient; `logs/runtime-actions.jsonl` records only lock observations. No temporary runtime profile was created by this lane.')
lines.append('')
lines.append('## Exact-object comparison method\n')
lines.append('`validate_static.py` loaded only exact git objects through `git show <commit>:<path>`; mutable checkout state was not used. Outputs: `static-matrix.json`, `defects-and-passes.json`, `pass-fail-matrix-exact.*`, numbered exact excerpts in `excerpts/`, `relevant-source-object-stability.json`, `focused-main-inputbar-stability.json`, `central-delta-analysis.json`, and `targeted-grep.log`.\n')
lines.append(f'Post-fleet56 result: **0 of the direct native-GPUI composer implementation files changed**. All 11 tracked implementation objects are byte-identical to fleet56 central7119: `{", ".join(sorted(stability))}`. Focused snippets for slot dispatch, permission compact construction, hero row composition, control-row gap, stop/primary buttons, and model trigger are also text-identical. The broader 25-file delta includes Web `browser_app.rs`/`browser_shell.css` changes for failed-turn context/error layout, browser time-zone prompts, approvals, and process rows; those are adjacent Web implementation files, not the native GPUI composer surface, and their hunks do not repair the tracked native defects. The `Cargo.lock` delta only adds `dsh-client-remote-connection` and changes no GPUI/rendering dependency version (`cargo-lock-diff.txt`). See `central-delta-analysis.json`.\n')
lines.append('## Defect matrix (all fail at exact candidate)\n')
lines.append('| # | defect | fleet45 classification | oracle ref | Rust ref | current exact evidence |')
lines.append('|---|---|---|---|---|---|')
for i,x in enumerate([x for x in checks if x['id'].startswith('defect-')],1):
    obs=x['rust_observed'].replace('|','\\|')
    lines.append(f'| {i} | `{x["id"]}` | {x["fleet45_overlap"]} | `{x["oracle_ref"]}` | `{x["rust_ref"]}` | {obs} |')
lines.append('')
lines.append('## Passes revalidated\n')
lines.append('`'+ '`, `'.join(x['id'] for x in passes) +'`.\n')
fc=matrix['fleet45_counts']
lines.append(f'Fleet45 overlap counts: {fc["fixed_remains_pass"]} fixed-remains-pass, {fc["unchanged_pass"]} unchanged-pass, {fc["residual"]} residual, {fc["residual_changed"]} residual-changed, {fc["post_fleet45_regression_residual"]} post-fleet45-regression-residual. Revalidation classes: 10 fixed, 0 stale, 12 total residual/changed defects, 0 new. No new composer defect was identified in the post-fleet56 central delta.\n')
lines.append('## Reproduction notes\n')
for text in [
'Hero row geometry/model glyph: open a new-session hero composer. Oracle crop shows workspace chip and Standard mode in one row and no normal-width leading model glyph; exact candidate source keeps agent preset as a separate vertical sibling and always inserts the model glyph. The current exact-binary runtime-smoke crop visually confirms both the split rows and the model glyph; memory-light independently corroborates the model glyph.',
'Narrow row: resize below the oracle compaction thresholds. Permission remains uncompact because `compact:false` is hardcoded; model text cannot collapse because the measured observer has no production caller; row gap uses composer card max width rather than actual inline row width. Reproduces defects 3, 8, 9.',
'Running/interruptible composer state: when `InputBarFacts.running/interruptible` is true, inspect/click stop. The generic stop asset and missing button-level mouse-down stop-propagation reproduce defects 11-12.',
'Sending state: inspect primary spinner/cursor. Fixed 800ms animation and no progress cursor reproduce defects 1-2.',
'Type a bare claiming command such as `/goal`; the hint is a separate block rather than inline pseudo-element. Reproduces defect 5.',
'Enable plan mode and inspect the mode row; no production `InputBarSlot::Plan` branch exists. Reproduces defect 6.'
]:
    lines.append(f'1. {text}')
lines.append('')
lines.append('No product source, branch, commit, PR, or non-artifact file was modified. Temporary runtime state was not created by this lane; cross-lane runtime evidence is referenced by hash/provenance rather than copied wholesale.')
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print(json.dumps({'result':str(ART/'result.json'),'evidence':str(ART/'evidence.md'),'defect_count':len(defects),'pass_count':len(passes),'own_hero_complete':own_hero_complete},indent=2))
