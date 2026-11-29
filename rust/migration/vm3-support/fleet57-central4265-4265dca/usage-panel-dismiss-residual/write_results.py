#!/usr/bin/env python3
"""Emit final machine-readable evidence for fleet57 usage-panel-dismiss-residual."""
import json, pathlib, re, shutil, subprocess
from datetime import datetime, timezone

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/usage-panel-dismiss-residual')
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
FLEET56='71192adb8480ad4c6102f808a241edc620829e61'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def write(rel,obj):
    p=ART/rel; p.parent.mkdir(parents=True,exist_ok=True)
    p.write_text(obj if isinstance(obj,str) else json.dumps(obj,indent=2,sort_keys=True)+'\n')
def lockobs():
    info={'path':str(LOCK),'checked_at':utc(),'present':LOCK.exists()}
    if LOCK.exists():
        info['entries']=sorted(p.name for p in LOCK.iterdir())
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
        pidtxt=(LOCK/'pid').read_text(errors='replace') if (LOCK/'pid').exists() else ''
        if not pidtxt:
            m=re.search(r'pid=(\d+)',owner); pidtxt=m.group(1)+'\n' if m else ''
        info['owner_raw_utf8']=owner; info['pid_raw_utf8']=pidtxt
        try: info['pid_process_alive']=subprocess.run(['kill','-0',pidtxt.strip()],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
        except Exception: info['pid_process_alive']=None
        info['decision']='lock directory is owned by another lane; this lane never steals it'
    else:
        info['decision']='no lock held or acquired: no runtime process was launched because immutable exact-source wiring is decisive'
    return info

mech=json.loads((ART/'mechanical_compare.json').read_text())
binver=json.loads((ART/'binary-verification.json').read_text())
baseline=json.loads((ART/'diff-71192-relevant.json').read_text())
for rec in binver.get('binaries',{}).values():
    if rec.get('exists'):
        rec['mtime_iso_utc']=datetime.fromtimestamp(rec['mtime_epoch'],timezone.utc).isoformat().replace('+00:00','Z')
write('binary-verification.json',binver)
(ART/'logs').mkdir(exist_ok=True)
for name in ['validate_static.stdout.json','validate_static.stderr.log']:
    src=ART/name
    if src.exists(): shutil.copyfile(src,ART/'logs'/name)
final_lock=lockobs(); write('runtime-lock-final.json',final_lock)
written=utc()
refs=mech['line_refs']; checks=mech['checks']; usage_lines=checks['candidate_main_usage_open_turn_lines']
main_occ='rust/apps/dsh-gpui/src/main.rs:'+','.join(map(str,usage_lines))
usage_panel=refs['usage_panel_placement']; usage_trigger=refs['usage_trigger_content']; toggle_ref=refs['usage_toggle']
escape_ref=refs['escape_key_down']; drawer_ref=refs['close_drawer_surface']; stats_ref=refs['close_stats_popover']
shellmouse_ref=refs['shell_mouse_wiring']; detailed_ref=refs['detailed_mode_projection']; session_clear_ref=refs['session_switch_clear']

defects=[]
if not checks['candidate_usage_module_has_outside_handler'] and not checks['root_mouse_handlers_mention_usage']:
    defects.append({
      'id':'UP57-D1','severity':'moderate','title':'Outside pointer/click dismissal is absent',
      'classification':'residual unchanged from fleet56 in every relevant raw block/file; new regression/reintroduction relative to fleet45',
      'fleet45_overlap':'D1 outside pointer dismissal was fixed in fleet45, but exact 4265dcae has no outside-close path; relevant source is byte-identical to fleet56',
      'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-33','packages/client/ui-chat/src/client/chat/stat-dialog.ts:39-47','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-32'],
      'rust_refs':[usage_trigger,usage_panel,shellmouse_ref,main_occ],
      'mechanical_evidence':{
        'candidate_usage_module_has_outside_handler':checks['candidate_usage_module_has_outside_handler'],
        'root_mouse_handlers_mention_usage':checks['root_mouse_handlers_mention_usage'],
        'oracle_outside_pointerdown':checks['oracle_outside_pointerdown'],
        'oracle_capture_click_sibling_close':checks['oracle_capture_click_sibling_close'],
        'usage_open_turn_lines':usage_lines,
      },
      'reproduction':['Open a completed detailed-mode turn usage panel.','Press or click outside both the pill and panel (blank transcript space, composer, or another control).','Oracle closes on outside pointerdown and outside capture-phase click. Exact candidate has no outside handler or usage_open_turns mutation in shell mouse handling, so the panel remains open.'],
    })
if not checks['escape_key_down_mentions_usage'] and not checks['close_drawer_surface_mentions_usage'] and not checks['close_stats_popover_mentions_usage']:
    defects.append({
      'id':'UP57-D2','severity':'moderate','title':'Escape never dismisses TurnUsagePanel',
      'classification':'residual unchanged from fleet56 in the exact Escape/drawer/stats blocks; new regression relative to fleet45 basic Escape behavior',
      'fleet45_overlap':'D2 basic Escape dismissal was fixed in fleet45; exact 4265dcae Escape handling never clears usage state',
      'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47'],
      'rust_refs':[escape_ref,drawer_ref,stats_ref,shellmouse_ref],
      'mechanical_evidence':{
        'escape_key_down_mentions_usage':checks['escape_key_down_mentions_usage'],
        'close_drawer_surface_mentions_usage':checks['close_drawer_surface_mentions_usage'],
        'close_stats_popover_mentions_usage':checks['close_stats_popover_mentions_usage'],
        'oracle_escape_any_keydown':checks['oracle_escape_any_keydown'],
      },
      'reproduction':['Open a completed detailed-mode turn usage panel.','Press plain unmodified Escape while the shell has focus.','Oracle document keydown closes the dialog. Candidate escape_key_down delegates only to close_drawer_surface; neither that path nor close_stats_popover_on_escape clears usage_open_turns, so the panel remains open.'],
    })
if checks['toggle_is_multi_member_btree_set'] and not checks['toggle_clears_siblings_before_insert']:
    defects.append({
      'id':'UP57-D3','severity':'minor','title':'Sibling trigger activation leaves multiple usage panels open',
      'classification':'residual from fleet45/fleet56 and still broadened because outside dismissal is absent',
      'fleet45_overlap':'D3 sibling exclusion was a keyboard-only residual in fleet45; absence of outside dismissal broadens it at exact 4265dcae',
      'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-31','packages/client/ui-chat/src/client/chat/stat-dialog.ts:39-47'],
      'rust_refs':['rust/apps/dsh-gpui/src/main.rs:4599',detailed_ref,toggle_ref,'rust/crates/client/ui-chat/src/units/u116b/controls.rs:14-35'],
      'mechanical_evidence':{
        'oracle_capture_click_sibling_close':checks['oracle_capture_click_sibling_close'],
        'toggle_capacity_eviction_only':checks['toggle_capacity_eviction_only'],
        'toggle_clears_siblings_before_insert':checks['toggle_clears_siblings_before_insert'],
        'toggle_is_multi_member_btree_set':checks['toggle_is_multi_member_btree_set'],
      },
      'reproduction':['Open usage for turn 1.','Activate usage for turn 2 with a mouse click, or focus it and press Enter/Space.','Oracle capture-click closure closes the first dialog before the sibling opens. Candidate stores open IDs in a multi-member BTreeSet and toggles only the activated turn; both panels can remain open. Capacity eviction is not sibling exclusion.'],
    })
if checks['candidate_panel_fixed_above_trigger'] and not (checks['candidate_panel_has_max_height'] and checks['candidate_panel_has_overflow_scroll'] and checks['candidate_panel_has_flip_or_position_fallback']):
    defects.append({
      'id':'UP57-D4','severity':'moderate','title':'Panel placement lacks viewport clamping, flip fallbacks, and scrolling',
      'classification':'residual unchanged from fleet45/fleet56',
      'fleet45_overlap':'D4 placement/clamping/flip/scroll remains residual',
      'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34','packages/client/ui-chat/src/client/chat/stat-dialog.module.css:106-149'],
      'rust_refs':[usage_panel],
      'mechanical_evidence':{
        'candidate_panel_fixed_above_trigger':checks['candidate_panel_fixed_above_trigger'],
        'candidate_panel_has_flip_or_position_fallback':checks['candidate_panel_has_flip_or_position_fallback'],
        'candidate_panel_has_max_height':checks['candidate_panel_has_max_height'],
        'candidate_panel_has_overflow_scroll':checks['candidate_panel_has_overflow_scroll'],
        'oracle_panel_clamps_flips_scrolls':checks['oracle_panel_clamps_flips_scrolls'],
      },
      'reproduction':['Open TurnUsagePanel on a turn near the viewport top, right/bottom edge, or with enough provider/model route content to exceed available height.','Candidate remains fixed at bottom=36px/left=0 with no max-height, clamping, flip fallback, or scrolling; oracle clamps/flips within viewport insets and scrolls long content.'],
    })
write('defects.json',defects)

rows=[
 {'behavior':'Detail row set/order/content: optional routes, cache hit, input, cache read/write, output/reasoning suffix','evidence':'oracle TurnUsagePanel.tsx:68-104; candidate usage.rs:40-111,113-197','runtime':'not run','verdict':'pass'},
 {'behavior':'Compact/exact token formatting and cache-hit rounding without false 100%','evidence':'oracle token-format.ts:9-98; candidate ui-core/chat/format.rs:8-123','runtime':'not run','verdict':'pass'},
 {'behavior':'Usage action appears only after turn closing data','evidence':'oracle TurnTailNodeView.tsx:47-50,74-76; candidate turn_tail.rs:157-174','runtime':'not run','verdict':'pass'},
 {'behavior':'Usage action appears only in detailed performance mode and when token usage exists','evidence':'oracle TurnTailNodeView.tsx:31,74-76; candidate turn_tail.rs:161-174 and '+detailed_ref,'runtime':'not run','verdict':'pass'},
 {'behavior':'Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle','evidence':'oracle TurnUsagePanel.tsx:42-48; candidate controls.rs:29-35 has on_click and no on_mouse_down','runtime':'not run','verdict':'pass'},
 {'behavior':'Same-trigger click toggles an open panel closed','evidence':'candidate '+toggle_ref+' insert/remove toggle mirrors oracle TurnUsagePanel.tsx:47','runtime':'not run','verdict':'pass'},
 {'behavior':'Outside pointerdown/click dismisses panel','defect':'UP57-D1','evidence':'no candidate outside handler or usage clear in shell mouse path','runtime':'not run','verdict':'fail'},
 {'behavior':'Plain unmodified Escape dismisses panel','defect':'UP57-D2','evidence':'Escape path has no usage_open_turns mutation','runtime':'not run','verdict':'fail'},
 {'behavior':'Sibling mouse/keyboard activation leaves exactly one usage panel open','defect':'UP57-D3','evidence':'multi-member BTreeSet toggle never clears siblings','runtime':'not run','verdict':'fail'},
 {'behavior':'Panel clamps/flips within viewport and scrolls long content','defect':'UP57-D4','evidence':'candidate fixed bottom/left only; no max height, overflow scroll, or fallback','runtime':'not run','verdict':'fail'},
 {'behavior':'Clicking inside the open panel does not itself dismiss it','evidence':'no usage dismissal is wired to panel clicks; shell mouse down only closes language menu','runtime':'not run','verdict':'pass'},
 {'behavior':'Session selection/replacement clears stale usage panels','evidence':'exact-candidate main.rs lines 10767,11944,20563 clear usage_open_turns on session replacement/selection; first anchor '+session_clear_ref,'runtime':'not run','verdict':'pass'},
 {'behavior':'Fresh-binary GUI interaction probe','evidence':'no runtime process launched: exact immutable source wiring is decisive for failure; lock was absent at the initial check and final ownership is recorded in runtime-lock-final.json','runtime':'not run','verdict':'not run'},
]
write('pass-fail-matrix.json',{'candidate_commit':COMMIT,'rows':rows,'written_at':written})
overlap={
 'D1_outside_pointer_dismissal':'residual unchanged from fleet56; new regression/reintroduction relative to fleet45 as UP57-D1',
 'D2_escape_dismissal':'residual unchanged from fleet56; new regression relative to fleet45 basic Escape behavior as UP57-D2',
 'D3_sibling_exclusion':'residual from fleet45/fleet56 and broadened as UP57-D3',
 'D4_placement_clamping_flip_scroll':'residual unchanged as UP57-D4',
 'D5_legacy_u115a_dead_implementation':'residual maintenance trap, still not counted as a separate user-visible defect',
 'D6_trigger_press_close':'fixed at exact 4265dcae by click-only activation in controls.rs:29-35',
 'D7_filtered_escape_edges':'stale/superseded because even plain Escape no longer closes (UP57-D2)',
}
identity56={k:(not v.get('changed_since_fleet56')) for k,v in mech['hash_compare'].items()}
result={
 'lane':'usage-panel-dismiss-residual','status':'fail','central_commit':COMMIT,'defect_count':len(defects),'defects':defects,
 'binary_built_at':'','manifest_binary_built_at':binver['binary_built_at'],
 'binary_sha256_verified':{ 'dsh':binver['binaries']['dsh']['sha256'], 'dsh-gpui':binver['binaries']['dsh-gpui']['sha256'], 'matches_manifest':binver['ok'], 'verified_at':binver['verified_at'], 'mtime_iso_utc':{k:v.get('mtime_iso_utc') for k,v in binver['binaries'].items()} },
 'oracle':{'checkout':'/Users/devin/repos/deepseek-harness','commit':mech['oracle_commit'],'clean_at_validation':mech['oracle_status_porcelain_empty']},
 'runtime':{'launched':False,'launch_time':'','screenshot_time':'','reason':'static exact-source wiring decisive; no dsh/dsh-gpui/app process launched and no lock acquired','lock_final':final_lock},
 'validation_mode':'static-only exact-candidate mechanical oracle comparison. Every usage_open_turns mutation was enumerated from immutable 4265dcae objects. Missing outside/Escape state transitions are statically decisive; runtime interaction could not alter absent wiring.',
 'exact_candidate_diff_vs_fleet56_relevant_paths':'All relevant files, including main.rs, are byte-identical to fleet56 exact candidate 71192adb; post-fleet56 candidate changes affect other files only. See diff-71192-relevant.txt/json, relevant-diff-stat-71192-4265.txt (empty), and overall-diff-stat-71192-4265.txt. Predicates were recomputed from immutable 4265dcae objects, not copied.',
 'mechanical_identity_to_fleet56':identity56,
 'immediate_baseline_comparison':baseline,
 'fleet45_overlap_classification':overlap,
 'pass_fail_matrix_file':'pass-fail-matrix.json',
 'artifact_files':['result.json','evidence.md','defects.json','pass-fail-matrix.json','mechanical_compare.json','binary-verification.json','build-manifest-copy.json','runtime-lock.json','runtime-lock-final.json','validate_static.py','validate_static.stdout.json','validate_static.stderr.log','write_results.py','write_results.stdout.json','write_results.stderr.log','compare_baseline.py','compare_baseline.stdout.json','compare_baseline.stderr.log','commands.txt','diff-71192-relevant.txt','diff-71192-relevant.json','overall-diff-stat-71192-4265.txt','relevant-diff-stat-71192-4265.txt','product-usage-open-turns-grep.txt','repo-wide-usage-open-turns-grep.txt','excerpts/','logs/'],
 'analysis_window_utc':'2026-11-29T13:45Z','result_written_at':written,
}
write('result.json',result)

matrix_md='\n'.join(f"| {row['behavior']} | {row['verdict'].upper()}{(' — '+row['defect']) if row.get('defect') else ''} |" for row in rows)
block_summary='\n'.join(f"- `{row['block']}` exact-equal to fleet56: `{row['exact_equal']}`" for row in baseline['main_blocks'])
file_summary='\n'.join(f"- `{row['path']}` byte-identical to fleet56: `{row['whole_file_equal']}`" for row in baseline['files'])
evidence=f'''# fleet57 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `{COMMIT}`
- Immediate baseline: fleet56 exact candidate `{FLEET56}`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `{mech['oracle_commit']}`, clean at validation time: `{mech['oracle_status_porcelain_empty']}`
- Validation window: `2026-11-29T13:45Z`; result written `{written}`
- Verdict: **FAIL — {len(defects)} user-visible defects**

This lane did not blindly copy fleet56 conclusions. `validate_static.py` re-extracted immutable exact-candidate objects with `git show {COMMIT}:path`, recomputed every oracle/candidate predicate, enumerated every `usage_open_turns` mutation, and wrote `mechanical_compare.json` plus numbered excerpts. A separate immediate-baseline comparison (`diff-71192-relevant.txt/json`) verifies that the post-fleet56 candidate changes did not alter the relevant usage implementation.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, line references, oracle facts, complete `usage_open_turns` inventory.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `validate_static.stderr.log`, `write_results.py`, `write_results.stdout.json`, `write_results.stderr.log`, `compare_baseline.py`, `compare_baseline.stdout.json`, `compare_baseline.stderr.log`, `commands.txt` — reproducible extraction/check commands.
- `diff-71192-relevant.txt/json` — exact relevant-file/block equality versus immediate fleet56 baseline.
- `overall-diff-stat-71192-4265.txt` and `relevant-diff-stat-71192-4265.txt` — proof that the candidate changed other central files while the relevant-path diff is empty. `product-usage-open-turns-grep.txt` proves every product-source `usage_open_turns` occurrence is in `main.rs`; `repo-wide-usage-open-turns-grep.txt` records the unfiltered tree grep including frozen migration evidence.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, extraction trees, or large runtime state were copied.
- No screenshots: no GUI/app process was launched because immutable exact-source wiring is decisive for counted failures.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet57-runtime/build-manifest.json` is present and exact for the required candidate:

- manifest candidate: `{COMMIT}`
- built at: `{binver['binary_built_at']}`
- verified at: `{binver['verified_at']}`
- `dsh` sha256 `{binver['binaries']['dsh']['sha256']}`, size `{binver['binaries']['dsh']['size']}`, mtime `{binver['binaries']['dsh'].get('mtime_iso_utc')}` — matched manifest sha256/size
- `dsh-gpui` sha256 `{binver['binaries']['dsh-gpui']['sha256']}`, size `{binver['binaries']['dsh-gpui']['size']}`, mtime `{binver['binaries']['dsh-gpui'].get('mtime_iso_utc')}` — matched manifest sha256/size

No `dsh`/`dsh-gpui`/app process was launched and no runtime lock was acquired. `/tmp/dsh57-runtime-lock` was absent at the initial check (`runtime-lock.json`); by the final check it was owned by another lane (`runtime-lock-final.json`), and this lane never steals or removes another lane's lock. Runtime rows are therefore **not run**. This is not a product-runtime pass claim; the counted failures are direct consequences of immutable exact-candidate state wiring. The structured-output `binary_built_at` is empty because this is static-only validation, even though binary freshness was verified above.

## Immediate baseline freshness comparison

Whole relevant files:
{file_summary}

Extracted `main.rs` blocks:
{block_summary}

In fact every relevant file including `main.rs` is byte-identical to fleet56. The overall fleet56→4265dcae diff is nonempty only outside this lane's relevant paths (`overall-diff-stat-71192-4265.txt`), covering the post-fleet56 Web failed-turn/error layout, browser prompts/disclosures, remote connection/pairing, sandbox approvals, session-title projection, and related surfaces called out by the fleet brief. Those changes do not reach the TurnUsagePanel implementation.

## Exact commands

Representative exact commands are recorded in `commands.txt`; extraction implements binary hashing and JSON emission without copying large runtime state. Additional command forms used here:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {FLEET56} {COMMIT} -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat/src/units/u116b rust/crates/client/ui-core/src/chat/format.rs rust/crates/client/ui-chat/src/units/u115a/view.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {FLEET56} {COMMIT}
python3 validate_static.py
python3 write_results.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 4265dcae |
|---|---|
{matrix_md}

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `{detailed_ref}` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `{toggle_ref}` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 4265dcae.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP57-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `{usage_panel}` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `{shellmouse_ref}` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` occurrence; no outside gesture can clear it. This is **residual unchanged from fleet56** and remains a **new regression/reintroduction relative to fleet45**.
2. **UP57-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`{escape_ref}`) delegates only to `close_drawer_surface`; that function (`{drawer_ref}`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`{stats_ref}`) only clears composer stats, not turn usage. This is **residual unchanged from fleet56** and remains a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP57-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4599`). The toggle at `{toggle_ref}` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45/fleet56**, broadened because outside dismissal is absent.
4. **UP57-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `{usage_panel}` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45/fleet56**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136` while the u115a turn tail delegates to u116b at `u115a/view.rs:1242`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 4265dcae classification |
|---|---|
| D1 outside pointer dismissal | **residual unchanged from fleet56; new regression/reintroduction relative to fleet45** as UP57-D1 |
| D2 basic Escape dismissal | **residual unchanged from fleet56; new regression relative to fleet45** as UP57-D2 |
| D3 sibling exclusion | **residual and broadened** as UP57-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP57-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP57-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show {COMMIT}:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
'''
write('evidence.md',evidence)
print(json.dumps({'written':written,'defect_count':len(defects),'final_lock':final_lock},indent=2,sort_keys=True))
