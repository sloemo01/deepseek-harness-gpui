#!/usr/bin/env python3
import json, pathlib, subprocess
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/usage-panel-dismiss-residual')
LOCK=pathlib.Path('/tmp/dsh54-runtime-lock')
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def write(rel,obj):
    p=ART/rel
    if isinstance(obj,str): p.write_text(obj)
    else: p.write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
def lockobs():
    info={'path':str(LOCK),'checked_at':utc(),'present':LOCK.exists()}
    if LOCK.exists():
        info['entries']=sorted(p.name for p in LOCK.iterdir())
        info['owner_raw_utf8']=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
        info['pid_raw_utf8']=(LOCK/'pid').read_text(errors='replace') if (LOCK/'pid').exists() else ''
        try:
            pid=int(info['pid_raw_utf8'].strip())
            info['pid_process_alive']=subprocess.run(['kill','-0',str(pid)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
        except Exception: info['pid_process_alive']=None
        info['decision']='runtime GUI/app probe not launched; lock is owned by another lane and this lane never steals it'
    else:
        info['decision']='runtime GUI/app probe not launched; static wiring decisive and no process was needed'
    return info
mech=json.loads((ART/'mechanical_compare.json').read_text())
binver=json.loads((ART/'binary-verification.json').read_text())
final_lock=lockobs(); write('runtime-lock-final.json',final_lock)
written=utc()

defects=[
 {
  'id':'UP54-D1','severity':'moderate','title':'Outside pointer/click dismissal is absent',
  'classification':'residual unchanged from fleet53 at exact source level; new regression/reintroduction relative to fleet45',
  'fleet45_overlap':'D1 outside pointer dismissal was fixed in fleet45 (fleet45 usage gesture/main integration), but exact 4e9cc501 has no outside-close path; unchanged relevant source since fleet52/fleet53',
  'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-33','packages/client/ui-chat/src/client/chat/stat-dialog.ts:39-47','packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-32'],
  'rust_refs':['rust/crates/client/ui-chat/src/units/u116b/usage.rs:195-252','rust/apps/dsh-gpui/src/main.rs:20693-20712','rust/apps/dsh-gpui/src/main.rs:4658,6283,10813,11989,19983,20143-20150,20173,20561'],
  'mechanical_evidence':{
    'candidate_usage_module_has_outside_handler':mech['checks']['candidate_usage_module_has_outside_handler'],
    'root_mouse_handlers_mention_usage':mech['checks']['root_mouse_handlers_mention_usage'],
    'oracle_outside_pointerdown':mech['checks']['oracle_outside_pointerdown'],
    'oracle_capture_click_sibling_close':mech['checks']['oracle_capture_click_sibling_close'],
    'usage_open_turn_lines':mech['checks']['candidate_main_usage_open_turn_lines'],
  },
  'reproduction':['Open a completed detailed-mode turn usage panel.','Press or click outside both the pill and panel (blank transcript space, composer, or another control).','Oracle closes on outside pointerdown and outside capture-phase click. Exact candidate has no outside handler or usage_open_turns mutation in shell mouse handling, so the panel remains open.']
 },
 {
  'id':'UP54-D2','severity':'moderate','title':'Escape never dismisses TurnUsagePanel',
  'classification':'residual unchanged from fleet53 at exact source level; new regression relative to fleet45 basic Escape behavior',
  'fleet45_overlap':'D2 basic Escape dismissal was fixed in fleet45; exact 4e9cc501 Escape handling again never clears usage state',
  'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47'],
  'rust_refs':['rust/apps/dsh-gpui/src/main.rs:9610-9621','rust/apps/dsh-gpui/src/main.rs:10711-10736','rust/apps/dsh-gpui/src/main.rs:7690-7698','rust/apps/dsh-gpui/src/main.rs:20693'],
  'mechanical_evidence':{
    'escape_key_down_mentions_usage':mech['checks']['escape_key_down_mentions_usage'],
    'close_drawer_surface_mentions_usage':mech['checks']['close_drawer_surface_mentions_usage'],
    'close_stats_popover_mentions_usage':mech['checks']['close_stats_popover_mentions_usage'],
    'oracle_escape_any_keydown':mech['checks']['oracle_escape_any_keydown'],
  },
  'reproduction':['Open a completed detailed-mode turn usage panel.','Press plain unmodified Escape while the shell has focus.','Oracle document keydown closes the dialog. Candidate escape_key_down delegates only to close_drawer_surface; neither that path nor close_stats_popover_on_escape clears usage_open_turns, so the panel remains open.']
 },
 {
  'id':'UP54-D3','severity':'minor','title':'Sibling trigger activation leaves multiple usage panels open',
  'classification':'residual from fleet45 and fleet53; still broadened because outside dismissal is absent',
  'fleet45_overlap':'D3 sibling exclusion was a keyboard-only residual in fleet45; absence of outside dismissal broadens it at exact 4e9cc501',
  'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-31','packages/client/ui-chat/src/client/chat/stat-dialog.ts:39-47'],
  'rust_refs':['rust/apps/dsh-gpui/src/main.rs:4658','rust/apps/dsh-gpui/src/main.rs:19983','rust/apps/dsh-gpui/src/main.rs:20139-20156','rust/crates/client/ui-chat/src/units/u116b/controls.rs:14-35'],
  'mechanical_evidence':{
    'oracle_capture_click_sibling_close':mech['checks']['oracle_capture_click_sibling_close'],
    'toggle_capacity_eviction_only':mech['checks']['toggle_capacity_eviction_only'],
    'toggle_clears_siblings_before_insert':mech['checks']['toggle_clears_siblings_before_insert'],
    'toggle_is_multi_member_btree_set':mech['checks']['toggle_is_multi_member_btree_set'],
  },
  'reproduction':['Open usage for turn 1.','Activate usage for turn 2 with a mouse click, or focus it and press Enter/Space.','Oracle capture-click closure closes the first dialog before the sibling opens. Candidate stores open IDs in a multi-member BTreeSet and toggles only the activated turn; both panels can remain open. Capacity eviction is not sibling exclusion.']
 },
 {
  'id':'UP54-D4','severity':'moderate','title':'Panel placement lacks viewport clamping, flip fallbacks, and scrolling',
  'classification':'residual unchanged from fleet45/fleet53',
  'fleet45_overlap':'D4 placement/clamping/flip/scroll remains residual',
  'oracle_refs':['packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34','packages/client/ui-chat/src/client/chat/stat-dialog.module.css:106-149'],
  'rust_refs':['rust/crates/client/ui-chat/src/units/u116b/usage.rs:244-252'],
  'mechanical_evidence':{
    'candidate_panel_fixed_above_trigger':mech['checks']['candidate_panel_fixed_above_trigger'],
    'candidate_panel_has_flip_or_position_fallback':mech['checks']['candidate_panel_has_flip_or_position_fallback'],
    'candidate_panel_has_max_height':mech['checks']['candidate_panel_has_max_height'],
    'candidate_panel_has_overflow_scroll':mech['checks']['candidate_panel_has_overflow_scroll'],
    'oracle_panel_clamps_flips_scrolls':mech['checks']['oracle_panel_clamps_flips_scrolls'],
  },
  'reproduction':['Open TurnUsagePanel on a turn near the viewport top, right/bottom edge, or with enough provider/model route content to exceed available height.','Candidate remains fixed at bottom=36px/left=0 with no max-height, clamping, flip fallback, or scrolling; oracle clamps/flips within viewport insets and scrolls long content.']
 }
]
write('defects.json',defects)
rows=[
 {'behavior':'Detail row set/order/content: optional routes, cache hit, input, cache read/write, output/reasoning suffix','evidence':'oracle TurnUsagePanel.tsx:68-104; candidate usage.rs:40-111,113-197','runtime':'not run','verdict':'pass'},
 {'behavior':'Compact/exact token formatting and cache-hit rounding without false 100%','evidence':'oracle token-format.ts:9-98; candidate ui-core/chat/format.rs:8-123','runtime':'not run','verdict':'pass'},
 {'behavior':'Usage action appears only after turn closing data','evidence':'oracle TurnTailNodeView.tsx:47-50,74-76; candidate turn_tail.rs:157-174','runtime':'not run','verdict':'pass'},
 {'behavior':'Usage action appears only in detailed performance mode and when token usage exists','evidence':'oracle TurnTailNodeView.tsx:31,74-76; candidate turn_tail.rs:161-174 and main.rs:19977-19983','runtime':'not run','verdict':'pass'},
 {'behavior':'Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle','evidence':'oracle TurnUsagePanel.tsx:42-48; candidate controls.rs:29-35 has on_click and no on_mouse_down','runtime':'not run','verdict':'pass'},
 {'behavior':'Same-trigger click toggles an open panel closed','evidence':'candidate main.rs:20143-20144 insert/remove toggle mirrors oracle TurnUsagePanel.tsx:47','runtime':'not run','verdict':'pass'},
 {'behavior':'Outside pointerdown/click dismisses panel','defect':'UP54-D1','evidence':'no candidate outside handler or usage clear in shell mouse path','runtime':'not run','verdict':'fail'},
 {'behavior':'Plain unmodified Escape dismisses panel','defect':'UP54-D2','evidence':'Escape path has no usage_open_turns mutation','runtime':'not run','verdict':'fail'},
 {'behavior':'Sibling mouse/keyboard activation leaves exactly one usage panel open','defect':'UP54-D3','evidence':'multi-member BTreeSet toggle never clears siblings','runtime':'not run','verdict':'fail'},
 {'behavior':'Panel clamps/flips within viewport and scrolls long content','defect':'UP54-D4','evidence':'candidate fixed bottom/left only; no max height, overflow scroll, or fallback','runtime':'not run','verdict':'fail'},
 {'behavior':'Clicking inside the open panel does not itself dismiss it','evidence':'no usage dismissal is wired to panel clicks; shell mouse down only closes language menu','runtime':'not run','verdict':'pass'},
 {'behavior':'Session selection/replacement clears stale usage panels','evidence':'main.rs:10813,11989,20561 clear usage_open_turns on session replacement/selection','runtime':'not run','verdict':'pass'},
 {'behavior':'Fresh-binary GUI interaction probe','evidence':'runtime lock /tmp/dsh54-runtime-lock owned by another lane at initial/final checks; no process launched by this lane','runtime':'blocked','verdict':'blocked'},
]
write('pass-fail-matrix.json',{'candidate_commit':COMMIT,'rows':rows,'written_at':written})
overlap={
 'D1_outside_pointer_dismissal':'residual from fleet53, but still a new regression/reintroduction relative to fleet45 as UP54-D1',
 'D2_escape_dismissal':'residual from fleet53, but still a new regression relative to fleet45 basic Escape behavior as UP54-D2',
 'D3_sibling_exclusion':'residual and broadened as UP54-D3',
 'D4_placement_clamping_flip_scroll':'residual unchanged as UP54-D4',
 'D5_legacy_u115a_dead_implementation':'residual maintenance trap, still not counted as a separate user-visible defect',
 'D6_trigger_press_close':'fixed at exact 4e9cc501 by click-only activation in controls.rs:29-35',
 'D7_filtered_escape_edges':'stale/superseded because even plain Escape no longer closes (UP54-D2)',
}
result={
 'lane':'usage-panel-dismiss-residual','status':'fail','central_commit':COMMIT,'defect_count':4,'defects':defects,
 'binary_built_at':'','manifest_binary_built_at':binver['binary_built_at'],
 'binary_sha256_verified':{'dsh':binver['binaries']['dsh']['sha256'],'dsh-gpui':binver['binaries']['dsh-gpui']['sha256'],'matches_manifest':binver['ok'],'verified_at':binver['verified_at']},
 'oracle':{'checkout':'/Users/devin/repos/deepseek-harness','commit':mech['oracle_commit'],'clean_at_validation':mech['oracle_status_porcelain_empty']},
 'runtime':{'launched':False,'launch_time':'','screenshot_time':'','reason':'/tmp/dsh54-runtime-lock owned by other lanes at checks; static wiring decisive','lock_final':final_lock},
 'validation_mode':'static-only exact-candidate mechanical oracle comparison. No dsh/dsh-gpui/app process was launched because the serialized runtime lock was continuously contended/owned by other lanes. Missing outside/Escape state transitions are statically decisive: exact-source enumeration of every usage_open_turns mutation shows no gesture path for those dismissals.',
 'exact_candidate_diff_vs_fleet53_relevant_paths':'relevant raw blocks/files exact-equal; see diff-6839-relevant.txt. This is freshness evidence, not a copied conclusion: every predicate was recomputed from immutable 4e9cc501 objects.',
 'mechanical_identity_to_fleet53':{k:(not v.get('changed_since_fleet53')) for k,v in mech['hash_compare'].items()},
 'fleet45_overlap_classification':overlap,
 'pass_fail_matrix_file':'pass-fail-matrix.json',
 'artifact_files':['result.json','evidence.md','defects.json','pass-fail-matrix.json','mechanical_compare.json','binary-verification.json','build-manifest-copy.json','runtime-lock.json','runtime-lock-final.json','validate_static.py','validate_static.stdout.json','validate_static.stderr.log','write_results.py','commands.txt','diff-6839-relevant.txt','excerpts/'],
 'analysis_window_utc':'2026-11-29T11:37-11:42Z','result_written_at':written,
}
write('result.json',result)

evidence=f'''# fleet54 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `{COMMIT}`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `{mech['oracle_commit']}`, clean at validation time: `{mech['oracle_status_porcelain_empty']}`
- Validation window: `2026-11-29T11:37-11:42Z`
- Verdict: **FAIL — 4 user-visible defects**

This lane did not blindly copy fleet53 conclusions. `validate_static.py` re-extracted immutable exact-candidate objects with `git show {COMMIT}:path`, recomputed every predicate, mechanically compared the oracle, enumerated every `usage_open_turns` mutation, and wrote `mechanical_compare.json` plus numbered excerpts. `diff-6839-relevant.txt` is supplementary freshness evidence: the usage/turn-tail/controls/format/u115a files and the raw Escape/drawer/stats/toggle blocks are exact-equal to fleet53, but the conclusions here come from newly recomputed exact-candidate predicates.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, line references, oracle facts, complete `usage_open_turns` inventory.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `validate_static.stderr.log`, `write_results.py`, `commands.txt` — reproducible extraction/check commands.
- `diff-6839-relevant.txt` — exact relevant-file/block equality versus immediate fleet53 baseline.
- `excerpts/` — small numbered exact-candidate, fleet45-overlap, and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.
- No screenshots: no GUI/app process was launched because the serialized runtime lock was owned by other lanes; static wiring is decisive for counted failures.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet54-runtime/build-manifest.json` is present and exact for the required candidate:

- manifest candidate: `{COMMIT}`
- built at: `{binver['binary_built_at']}`
- verified at: `{binver['verified_at']}`
- `dsh` sha256 `{binver['binaries']['dsh']['sha256']}`, size `{binver['binaries']['dsh']['size']}` — matched manifest
- `dsh-gpui` sha256 `{binver['binaries']['dsh-gpui']['sha256']}`, size `{binver['binaries']['dsh-gpui']['size']}` — matched manifest

No `dsh`/`dsh-gpui`/app process was launched. `/tmp/dsh54-runtime-lock` was present at the initial check and final check (`{final_lock['checked_at']}`); final owner data: `{final_lock.get('owner_raw_utf8','').strip()}`. Per lane rules this lane never steals another lane's lock. Runtime rows are therefore blocked/not run. This is not a product-runtime pass claim; the counted failures are direct consequences of immutable exact-candidate state wiring. The complete exact-source `usage_open_turns` occurrence/mutation set is construction/field initialization (`main.rs:4658`, `6283`), session replacement/selection clears (`10813`, `11989`, `20561`), trigger toggle/removal/capacity eviction (`20143-20150`), and read/projection (`19983`, `20173`). No outside-pointer or Escape path mutates it. The structured-output `binary_built_at` is empty because this is static-only/blocked validation, even though binary freshness was verified above.

## Exact commands

Representative exact commands are recorded in `commands.txt`; the extraction script implements binary hashing and JSON emission without copying large runtime state. Key forms:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/controls.rs
git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n usage_open_turns {COMMIT} -- rust/apps/dsh-gpui/src/main.rs
shasum -a 256 /Users/devin/dsh-fleet54-runtime/dsh /Users/devin/dsh-fleet54-runtime/dsh-gpui
python3 validate_static.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 4e9cc501 |
|---|---|
| Detail row set/order/content, optional facts, compact/exact token formatting, cache-hit rounding, reasoning suffix | PASS (static exact-source oracle match) |
| Usage action appears only after turn closing data and only in detailed performance mode | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS — fleet45 D6 fixed |
| Same-trigger click toggles open panel closed | PASS |
| Outside pointerdown/click dismisses panel | **FAIL — UP54-D1** |
| Plain unmodified Escape dismisses panel | **FAIL — UP54-D2** |
| Sibling mouse or keyboard activation leaves exactly one usage panel open | **FAIL — UP54-D3** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — UP54-D4** |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Runtime GUI probe | blocked/not run due to serialized lock ownership; static wiring decisive |

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `main.rs:19977-19983` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `main.rs:20143-20144` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 4e9cc501.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP54-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `usage.rs:244-252` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `main.rs:20693-20712` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` occurrence; no outside gesture can clear it. This is **residual unchanged from fleet53** and remains a **new regression/reintroduction relative to fleet45**.
2. **UP54-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`main.rs:9610-9621`) delegates only to `close_drawer_surface`; that function (`main.rs:10711-10736`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`main.rs:7690-7698`) only clears composer stats, not turn usage. This is **residual unchanged from fleet53** and remains a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP54-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4658`). The toggle at `main.rs:20139-20156` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45/fleet53**, broadened because outside dismissal is absent.
4. **UP54-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:244-252` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45/fleet53**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136` while the u115a turn tail delegates to u116b at `u115a/view.rs:1242`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 4e9cc501 classification |
|---|---|
| D1 outside pointer dismissal | **residual from fleet53; still a new regression/reintroduction relative to fleet45** as UP54-D1 |
| D2 basic Escape dismissal | **residual from fleet53; still a new regression relative to fleet45** as UP54-D2 |
| D3 sibling exclusion | **residual and broadened** as UP54-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP54-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP54-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show {COMMIT}:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
'''
write('evidence.md',evidence)
print(json.dumps({'written':written,'defect_count':4,'final_lock':final_lock},indent=2))
