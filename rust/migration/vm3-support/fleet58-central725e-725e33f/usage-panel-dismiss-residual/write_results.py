#!/usr/bin/env python3
import json
import os
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/usage-panel-dismiss-residual')
CANDIDATE = '725e33f29b3c3e336fa9aade145c7de68d95701b'
BASELINE = '4265dcaee0524760e053106a80a1dab890e3831f'
now = datetime.now(timezone.utc).isoformat()
mech = json.loads((ART / 'mechanical_compare.json').read_text())
manifest = json.loads((ART / 'build-manifest-copy.json').read_text())

# Fresh binary verification. These are verification data only; no binary was launched.
def sha256(path):
    return subprocess.check_output(['shasum', '-a', '256', path], text=True).split()[0]
def file_info(path):
    st = os.stat(path)
    return {
        'sha256': sha256(path),
        'size': st.st_size,
        'mtime_iso_utc': datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat(),
    }
binaries = {}
for name in ['dsh', 'dsh-gpui']:
    path = f'/Users/devin/dsh-fleet58-runtime/{name}'
    info = file_info(path)
    expected = manifest['files'][name]
    info['matches_manifest_sha256'] = info['sha256'] == expected['sha256']
    info['matches_manifest_size'] = info['size'] == expected['size']
    info['manifest_mtime'] = expected['mtime']
    binaries[name] = info
binary_verification = {
    'verified_at': datetime.now(timezone.utc).isoformat(),
    'manifest_candidate_commit': manifest.get('candidate_commit'),
    'manifest_built_at': manifest.get('built_at'),
    'manifest_build_exit': manifest.get('build_exit'),
    'binaries': binaries,
    'all_match_manifest': all(v['matches_manifest_sha256'] and v['matches_manifest_size'] for v in binaries.values()) and manifest.get('candidate_commit') == CANDIDATE and manifest.get('build_exit') == 0,
    'launched': False,
    'launch_time': None,
    'screenshot_time': None,
    'reason_not_launched': 'Exact immutable source is decisive: the usage module and every relevant shell dismissal/toggle block are byte-identical to the fleet57 candidate, and no code path can clear usage_open_turns for outside/Escape. The runtime lock was observed owned by another lane; it was not stolen.',
}
(ART / 'binary-verification.json').write_text(json.dumps(binary_verification, indent=2, sort_keys=True) + '\n')

defects = [
    {
        'id': 'UP58-D1',
        'title': 'Outside pointer/click dismissal is absent',
        'severity': 'moderate',
        'classification': 'residual unchanged from fleet57 in every relevant implementation block; reintroduced regression relative to the fleet45 fixed state',
        'fleet45_overlap': 'fleet45 D1 outside pointer dismissal was fixed there, but exact 725e33f2 has no outside-close path; the relevant implementation is byte-identical to fleet57',
        'oracle_refs': [
            'packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47',
            'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-32',
        ],
        'rust_refs': [
            'rust/crates/client/ui-chat/src/units/u116b/usage.rs:195-252',
            'rust/apps/dsh-gpui/src/main.rs:20900-20920',
            'rust/apps/dsh-gpui/src/main.rs:4630,10821,11998,20162,20322-20329,20352,20764',
        ],
        'mechanical_evidence': {
            'oracle_outside_pointerdown': True,
            'oracle_capture_click_sibling_close': True,
            'candidate_usage_module_has_outside_handler': mech['behavior_facts']['candidate_usage_module_has_outside_handler'],
            'candidate_root_mouse_clears_usage': mech['behavior_facts']['candidate_root_mouse_clears_usage'],
            'usage_open_turns_lines': mech['candidate_lines']['usage_open_lines'],
        },
        'reproduction': [
            'Open a completed detailed-mode turn usage panel.',
            'Press or click outside both the pill and panel (blank transcript space, composer, or another control).',
            'Oracle closes on outside pointerdown and outside capture-phase click. Exact candidate has neither a panel/root outside handler nor any usage_open_turns mutation in shell mouse handling, so the panel remains open.',
        ],
    },
    {
        'id': 'UP58-D2',
        'title': 'Escape never dismisses TurnUsagePanel',
        'severity': 'moderate',
        'classification': 'residual unchanged from fleet57 in the exact Escape/drawer/stats blocks; reintroduced regression relative to fleet45 basic Escape behavior',
        'fleet45_overlap': 'fleet45 D2 basic Escape dismissal was fixed there; exact 725e33f2 Escape handling never clears usage state, so fleet45 D7 edge filtering is stale/superseded',
        'oracle_refs': ['packages/client/ui-chat/src/client/chat/stat-dialog.ts:34-47'],
        'rust_refs': [
            'rust/apps/dsh-gpui/src/main.rs:9603-9613',
            'rust/apps/dsh-gpui/src/main.rs:10719-10743',
            'rust/apps/dsh-gpui/src/main.rs:7677-7684',
            'rust/crates/client/ui-chat/src/units/u116b/usage.rs:195-198',
        ],
        'mechanical_evidence': {
            'oracle_escape_any_keydown': True,
            'escape_key_down_mentions_usage': mech['main_function_continuity']['escape_key_down']['mentions_usage_open_turns'],
            'close_drawer_surface_mentions_usage': mech['main_function_continuity']['close_drawer_surface']['mentions_usage_open_turns'],
            'close_stats_popover_mentions_usage': mech['main_function_continuity']['close_stats_popover_on_escape']['mentions_usage_open_turns'],
        },
        'reproduction': [
            'Open a completed detailed-mode turn usage panel.',
            'Press plain unmodified Escape while the shell has focus.',
            'Oracle document keydown closes the dialog. Candidate escape_key_down delegates only to close_drawer_surface; neither that path nor close_stats_popover_on_escape clears usage_open_turns, so the panel remains open.',
        ],
    },
    {
        'id': 'UP58-D3',
        'title': 'Sibling trigger activation leaves multiple usage panels open',
        'severity': 'minor',
        'classification': 'residual from fleet45/fleet57 and still broadened because outside dismissal is absent',
        'fleet45_overlap': 'fleet45 D3 sibling exclusion was a keyboard-only residual there; absence of outside dismissal broadens it at exact 725e33f2',
        'oracle_refs': [
            'packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47',
        ],
        'rust_refs': [
            'rust/apps/dsh-gpui/src/main.rs:4630',
            'rust/apps/dsh-gpui/src/main.rs:20318-20335',
        ],
        'mechanical_evidence': {
            'oracle_capture_click_sibling_close': True,
            'toggle_is_multi_member_btree_set': True,
            'toggle_clears_siblings_before_insert': mech['usage_toggle_block']['clears_siblings_before_insert'],
            'toggle_capacity_eviction_only': mech['usage_toggle_block']['capacity_eviction_present'],
        },
        'reproduction': [
            'Open usage for turn 1.',
            'Activate usage for turn 2 with a mouse click, or focus it and press Enter/Space.',
            'Oracle capture-click closure closes the first dialog before the sibling opens. Candidate stores open IDs in a multi-member BTreeSet and toggles only the activated turn; both panels can remain open. Capacity eviction is not sibling exclusion.',
        ],
    },
    {
        'id': 'UP58-D4',
        'title': 'Panel placement lacks viewport clamping, flip fallbacks, and scrolling',
        'severity': 'moderate',
        'classification': 'residual unchanged from fleet45/fleet57',
        'fleet45_overlap': 'fleet45 D4 placement/clamping/flip/scroll remains residual unchanged',
        'oracle_refs': ['packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34,106-149'],
        'rust_refs': ['rust/crates/client/ui-chat/src/units/u116b/usage.rs:243-252'],
        'mechanical_evidence': {
            'oracle_clamp_flip_scroll': True,
            'candidate_panel_has_viewport_clamp_or_scroll': mech['behavior_facts']['candidate_panel_has_viewport_clamp_or_scroll'],
            'candidate_fixed_position_line': mech['candidate_lines']['panel_absolute_bottom_left'],
        },
        'reproduction': [
            'Open the usage panel for a turn near the top, bottom, or side of a small viewport, or use enough rows/content to exceed viewport height.',
            'Oracle clamps within viewport insets, falls back to opposite/wide/tall/viewport positions, and scrolls overflow.',
            'Candidate is always absolute bottom 36px/left 0 relative to the trigger with no max height, overflow scrolling, clamping, or flip fallback.',
        ],
    },
]
(ART / 'defects.json').write_text(json.dumps(defects, indent=2, sort_keys=True) + '\n')

rows = [
    ('Detail row set/order/content: optional routes, cache hit, input, cache read/write, output/reasoning suffix', 'pass', 'oracle TurnUsagePanel.tsx:68-104; candidate usage.rs:40-111,113-197; candidate unit expectations usage.rs:260-319', None),
    ('Compact/exact token formatting and cache-hit rounding without false 100%', 'pass', 'oracle token-format.ts:9-98; candidate ui-core/chat/format.rs:8-123 byte-identical to fleet57', None),
    ('Usage action appears only after turn closing data', 'pass', 'oracle TurnTailNodeView.tsx:47-50,74-76; candidate turn_tail.rs:157-174', None),
    ('Usage action appears only in detailed performance mode and when token usage exists', 'pass', 'oracle TurnTailNodeView.tsx:31,74-76; candidate turn_tail.rs:161-174 and main.rs:20156-20162', None),
    ('Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle', 'pass', 'oracle TurnUsagePanel.tsx:42-48; candidate controls.rs:14-36 uses on_click/non-held keys and no on_mouse_down', None),
    ('Same-trigger click toggles an open panel closed', 'pass', 'candidate main.rs:20318-20335 insert/remove toggle mirrors oracle TurnUsagePanel.tsx:47', None),
    ('Outside pointerdown/click dismisses panel', 'fail', 'no candidate outside handler or usage clear in shell mouse path', 'UP58-D1'),
    ('Plain unmodified Escape dismisses panel', 'fail', 'Escape path has no usage_open_turns mutation', 'UP58-D2'),
    ('Sibling mouse/keyboard activation leaves exactly one usage panel open', 'fail', 'multi-member BTreeSet toggle never clears siblings', 'UP58-D3'),
    ('Panel clamps/flips within viewport and scrolls long content', 'fail', 'candidate fixed bottom/left only; no max height, overflow scroll, or fallback', 'UP58-D4'),
    ('Clicking inside the open panel does not itself dismiss it', 'pass', 'no usage dismissal is wired to panel clicks; shell mouse down only closes language menu', None),
    ('Session selection/replacement clears stale usage panels', 'pass', 'main.rs:10821,11998,20764 clear usage_open_turns on session replacement/selection', None),
    ('Fresh-binary GUI interaction probe', 'not run', 'not needed to establish the negative wiring: exact immutable source has no outside/Escape path; lock was owned by another lane and was not stolen', None),
]
matrix = {
    'candidate_commit': CANDIDATE,
    'oracle_commit': mech['oracle_commit'],
    'written_at': now,
    'rows': [
        {'behavior': b, 'verdict': v, 'evidence': e, **({'defect': d} if d else {}), 'runtime': 'not run'}
        for b, v, e, d in rows
    ],
}
(ART / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2, sort_keys=True) + '\n')

result = {
    'lane': 'usage-panel-dismiss-residual',
    'status': 'fail',
    'analysis_window_utc': '2026-11-29T14:26Z/2026-11-29T14:33Z',
    'central_commit': CANDIDATE,
    'candidate_commit': CANDIDATE,
    'fleet57_baseline_commit': BASELINE,
    'oracle_commit': mech['oracle_commit'],
    'artifact_dir': str(ART),
    'binary_built_at': '',
    'binary_sha256_verified': binary_verification,
    'runtime': {
        'launched': False,
        'launch_time': '',
        'screenshot_time': '',
        'lock_policy': 'No dsh/dsh-gpui/app process was launched, so no lock was acquired. Initial /tmp/dsh58-runtime-lock observation is recorded in runtime-lock-observed.txt; ownership was memory-base-light/pid 44126 and the lock was not stolen.',
    },
    'defect_count': len(defects),
    'defects': defects,
    'pass_fail_matrix': 'pass-fail-matrix.json',
    'mechanical_comparison': 'mechanical_compare.json',
    'fixed_or_stale_dispositions': {
        'fleet45_D1_outside_pointer_dismissal': 'residual at candidate as UP58-D1; reintroduced relative to fleet45 fixed state',
        'fleet45_D2_basic_escape_dismissal': 'residual at candidate as UP58-D2; reintroduced relative to fleet45 fixed state',
        'fleet45_D3_sibling_exclusion': 'residual and broadened as UP58-D3',
        'fleet45_D4_placement_clamping_flip_scroll': 'residual unchanged as UP58-D4',
        'fleet45_D5_legacy_u115a_dead_implementation': 'residual maintenance trap, not counted as a separate user-visible defect',
        'fleet45_D6_trigger_press_close': 'fixed: click-only activation remains in controls.rs:14-36',
        'fleet45_D7_filtered_escape_edges': 'stale/superseded because even plain Escape never closes at exact 725e33f2',
    },
    'changed_since_fleet57': {
        'lane_files_byte_identical': {k: v['byte_identical_to_fleet57_candidate'] for k, v in mech['file_continuity'].items()},
        'main_changed_overall_but_relevant_blocks_identical': {
            'close_stats_popover_on_escape': mech['main_function_continuity']['close_stats_popover_on_escape']['byte_identical_to_fleet57_candidate'],
            'escape_key_down': mech['main_function_continuity']['escape_key_down']['byte_identical_to_fleet57_candidate'],
            'close_drawer_surface': mech['main_function_continuity']['close_drawer_surface']['byte_identical_to_fleet57_candidate'],
            'usage_toggle_block': mech['usage_toggle_block']['byte_identical_to_fleet57_candidate'],
            'root_mouse_key_block': mech['root_mouse_key_block']['byte_identical_to_fleet57_candidate'],
        },
        'relevant_diff_file': 'relevant-diff-4265-725e.txt (empty)',
        'relevant_main_diff_grep': 'relevant-main-diff-grep.txt (no matching usage/dismissal hunks)',
    },
    'artifact_files': sorted(p.name for p in ART.iterdir() if p.is_file()) + ['excerpts/'],
    'written_at': now,
}
(ART / 'result.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')

md = f'''# usage-panel-dismiss-residual — fleet58 central725e / 725e33f2

## Verdict

**FAIL** at exact candidate `{CANDIDATE}`. Four TurnUsagePanel defects remain: outside pointer/click dismissal is absent, plain Escape never dismisses the panel, sibling activation can leave multiple panels open, and the panel still lacks viewport clamping/flip/scroll behavior. Content, compact/exact token formatting, completed-turn timing, detailed-mode gating, click-only trigger activation, same-trigger toggle close, inside-click non-dismissal, and session-switch clearing pass by exact-source comparison.

This is not copied from fleet57: every lane-relevant non-`main.rs` file is byte-identical between `{BASELINE}` and `{CANDIDATE}`, while `main.rs` changed overall but its `escape_key_down`, `close_drawer_surface`, `close_stats_popover_on_escape`, usage-toggle, and root mouse/key blocks are byte-identical. See `mechanical_compare.json`, `relevant-diff-4265-725e.txt` (empty), and `relevant-main-diff-grep.txt` (no relevant hunks).

## Runtime provenance and lock discipline

The fresh manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` is for the exact candidate and build exit 0, built `{manifest.get('built_at')}`. Both binary hashes/sizes match the manifest (`binary-verification.json`). No GUI/app process was launched, no screenshot was taken, and `binary_built_at` is intentionally empty in the lane result because this is a static-only decisive validation. `/tmp/dsh58-runtime-lock` was observed owned by `memory-base-light` pid 44126; it was not stolen or modified. Since the exact immutable source contains no code path capable of dismissing usage state for outside/Escape, runtime GUI interaction cannot overturn those negative results.

## Exact oracle references

Oracle commit `{mech['oracle_commit']}`:

- `packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx:31-110` — trigger, dialog, detail rows.
- `packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47` — outside pointerdown, capture click, Escape dismissal.
- `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-32` — outside pointerdown logic.
- `packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34,106-149` — max height, scrolling, clamps, position fallbacks.
- `packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx:47-76` — closing/detailed/tokenUsage timing gate.
- `packages/client/ui-chat/src/client/chat/token-format.ts:9-98` — compact/exact/cache-hit formatting.
- `packages/client/ui-chat/tests/turn-usage-panel.client.spec.tsx:15-116` — oracle behavioral test expectations.

Exact candidate excerpts are under `excerpts/`.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 725e33f2 |
|---|---|
| Detail row set/order/content: optional routes, cache hit, input, cache read/write, output/reasoning suffix | PASS |
| Compact/exact token formatting and cache-hit rounding without false 100% | PASS |
| Usage action appears only after turn closing data | PASS |
| Usage action appears only in detailed performance mode and when token usage exists | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS |
| Same-trigger click toggles an open panel closed | PASS |
| Outside pointerdown/click dismisses panel | FAIL — UP58-D1 |
| Plain unmodified Escape dismisses panel | FAIL — UP58-D2 |
| Sibling mouse/keyboard activation leaves exactly one usage panel open | FAIL — UP58-D3 |
| Panel clamps/flips within viewport and scrolls long content | FAIL — UP58-D4 |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Fresh-binary GUI interaction probe | NOT RUN |

## Passing behavior

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision. The files are byte-identical to fleet57 but were re-read at exact 725e33f2.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `rust/apps/dsh-gpui/src/main.rs:20156-20162` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:14-36` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `main.rs:20318-20335` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 725e33f2.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP58-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `usage.rs:243-252` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `main.rs:20900-20920` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` occurrence; no outside gesture can clear it. Classification: **residual unchanged from fleet57; reintroduced regression relative to fleet45 fixed state**.
2. **UP58-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`main.rs:9603-9613`) delegates only to `close_drawer_surface`; that function (`main.rs:10719-10743`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`main.rs:7677-7684`) only clears composer stats, not turn usage. Classification: **residual unchanged from fleet57; reintroduced regression relative to fleet45 fixed state**. fleet45 D7 edge filtering is **stale/superseded** because even the plain path is broken.
3. **UP58-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires sibling activation to close the first dialog before the sibling opens (`stat-dialog.ts:28-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4630`). The toggle at `main.rs:20318-20335` inserts/removes only the activated turn and never clears siblings; `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. Classification: **residual from fleet45/fleet57**, broadened because outside dismissal is absent.
4. **UP58-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:243-252` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. Classification: **residual unchanged**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136` while the u115a turn tail delegates to u116b at `u115a/view.rs:1242`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 725e33f2 classification |
|---|---|
| D1 outside pointer dismissal | **residual unchanged from fleet57; reintroduced/new regression relative to fleet45 fixed state** as UP58-D1 |
| D2 basic Escape dismissal | **residual unchanged from fleet57; reintroduced/new regression relative to fleet45 fixed state** as UP58-D2 |
| D3 sibling exclusion | **residual and broadened** as UP58-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP58-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:14-36` |
| D7 filtered Escape edges | **stale/superseded** by UP58-D2 because plain Escape no longer closes at all |

## Exact commands

Representative commands are in `commands.txt`. All candidate source reads used immutable `git show {CANDIDATE}:path`; no mutable parent-checkout source was used as evidence.

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only; no binaries, node_modules, payload caches, target dirs, or extraction trees were copied.
'''
(ART / 'evidence.md').write_text(md)

commands = f'''# Exact commands/scripts used by this lane (artifact-relative paths unless absolute)
mkdir -p {ART}
cp /Users/devin/dsh-fleet58-runtime/build-manifest.json build-manifest-copy.json
shasum -a 256 /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui > binary-sha256.txt
stat -f '%N|%Sm|%z' /Users/devin/dsh-fleet58-runtime/dsh /Users/devin/dsh-fleet58-runtime/dsh-gpui > binary-stat.txt
python3 validate_static.py > validate_static.stdout.json 2> validate_static.stderr.log
# validate_static.py used immutable exact-source reads:
git -C /Users/devin/repos/deepseek-harness-gpui show {CANDIDATE}:<path>
git -C /Users/devin/repos/deepseek-harness-gpui show {BASELINE}:<path>
git -C /Users/devin/repos/deepseek-harness show HEAD:<path>
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
# Candidate/baseline mechanical diffs:
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {BASELINE} {CANDIDATE} -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat/src/units/u116b rust/crates/client/ui-chat/src/units/u115a/view.rs rust/crates/client/ui-core/src/chat/format.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=3 {BASELINE} {CANDIDATE} -- rust/crates/client/ui-chat/src/units/u116b/usage.rs rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs rust/crates/client/ui-chat/src/units/u116b/controls.rs rust/crates/client/ui-chat/src/units/u115a/view.rs rust/crates/client/ui-core/src/chat/format.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=3 {BASELINE} {CANDIDATE} -- rust/apps/dsh-gpui/src/main.rs | grep -C5 -E 'usage_open_turns|TurnTail|detailed_usage|escape_key_down|close_drawer_surface|close_stats_popover'
python3 write_results.py
# No dsh/dsh-gpui/app process was launched; /tmp/dsh58-runtime-lock was only observed, never acquired/modified.
'''
(ART / 'commands.txt').write_text(commands)
print(json.dumps({'ok': True, 'defect_count': len(defects), 'written_at': now}, indent=2))
