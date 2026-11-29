# fleet56 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- Immediate baseline: fleet55 exact candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at validation time: `True`
- Validation window: `2026-11-29T13:07-13:13Z`; result written `2026-11-29T13:14:36.939794Z`
- Verdict: **FAIL — 4 user-visible defects**

This lane did not blindly copy fleet55 conclusions. `validate_static.py` re-extracted immutable exact-candidate objects with `git show 71192adb8480ad4c6102f808a241edc620829e61:path`, recomputed every predicate, mechanically compared the oracle, enumerated every `usage_open_turns` mutation, and wrote `mechanical_compare.json` plus numbered excerpts. A separate immediate-baseline comparison (`diff-973e-relevant.txt/json`) verifies that post-fleet55 central edits did not alter the relevant usage blocks.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, line references, oracle facts, complete `usage_open_turns` inventory.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `validate_static.stderr.log`, `write_results.py`, `commands.txt` — reproducible extraction/check commands.
- `diff-973e-relevant.txt/json` — exact relevant-file/block equality versus immediate fleet55 baseline.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.
- No screenshots: no GUI/app process was launched because the serialized runtime lock was owned by other lanes; static wiring is decisive for counted failures.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet56-runtime/build-manifest.json` is present and exact for the required candidate:

- manifest candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- built at: `2026-11-29T13:05:31.842708+00:00`
- verified at: `2026-11-29T13:07:32.301727Z`
- `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size `60550000`, mtime `2026-11-29T13:05:31.650681Z` — matched manifest sha256/size
- `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size `60595824`, mtime `2026-11-29T13:05:31.715468Z` — matched manifest sha256/size

No `dsh`/`dsh-gpui`/app process was launched. `/tmp/dsh56-runtime-lock` was present at the initial check (`runtime-lock.json`, owner then `memory-base-light`) and final check (`2026-11-29T13:14:36.936596Z`, owner `lane=workspace-rows-icons-visual fleet56 pid=56583 token=1795958030710808000; acquired=2026-11-29T13:14:34.046664Z`). This lane never steals or removes another lane's lock. Runtime rows are therefore blocked/not run. This is not a product-runtime pass claim; the counted failures are direct consequences of immutable exact-candidate state wiring. The structured-output `binary_built_at` is empty because this is static-only/runtime-blocked validation, even though binary freshness was verified above.

## Immediate baseline freshness comparison

Whole relevant files:
- `rust/crates/client/ui-chat/src/units/u116b/usage.rs` byte-identical to fleet55: `True`
- `rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs` byte-identical to fleet55: `True`
- `rust/crates/client/ui-chat/src/units/u116b/controls.rs` byte-identical to fleet55: `True`
- `rust/crates/client/ui-core/src/chat/format.rs` byte-identical to fleet55: `True`
- `rust/crates/client/ui-chat/src/units/u115a/view.rs` byte-identical to fleet55: `True`
- `rust/apps/dsh-gpui/src/main.rs` byte-identical to fleet55: `False`

Extracted `main.rs` blocks:
- `escape_key_down` exact-equal to fleet55: `True`
- `close_drawer_surface` exact-equal to fleet55: `True`
- `close_stats_popover_on_escape` exact-equal to fleet55: `True`
- `usage_toggle` exact-equal to fleet55: `True`
- `root_key_mouse_wiring` exact-equal to fleet55: `True`
- `detailed_mode_projection` exact-equal to fleet55: `True`

`main.rs` itself changed for unrelated post-fleet55 surfaces (including copied Ask feedback), but the usage dismissal/timing blocks above are whitespace-exact and line numbers shifted only because unrelated code was inserted.

## Exact commands

Representative exact commands are recorded in `commands.txt`; the extraction script implements binary hashing and JSON emission without copying large runtime state. Additional command forms used here:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui diff --stat 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat/src/units/u116b rust/crates/client/ui-core/src/chat/format.rs rust/crates/client/ui-chat/src/units/u115a/view.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff -U8 973e20525b92dc7cd03d9f693c4dac30531dc9eb 71192adb8480ad4c6102f808a241edc620829e61 -- rust/apps/dsh-gpui/src/main.rs
python3 validate_static.py
python3 write_results.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 71192adb |
|---|---|
| Detail row set/order/content: optional routes, cache hit, input, cache read/write, output/reasoning suffix | PASS |
| Compact/exact token formatting and cache-hit rounding without false 100% | PASS |
| Usage action appears only after turn closing data | PASS |
| Usage action appears only in detailed performance mode and when token usage exists | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS |
| Same-trigger click toggles an open panel closed | PASS |
| Outside pointerdown/click dismisses panel | FAIL — UP56-D1 |
| Plain unmodified Escape dismisses panel | FAIL — UP56-D2 |
| Sibling mouse/keyboard activation leaves exactly one usage panel open | FAIL — UP56-D3 |
| Panel clamps/flips within viewport and scrolls long content | FAIL — UP56-D4 |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Fresh-binary GUI interaction probe | BLOCKED |

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `rust/apps/dsh-gpui/src/main.rs:19955-19961` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `rust/apps/dsh-gpui/src/main.rs:20117-20134` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 71192adb.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP56-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:244-252` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `rust/apps/dsh-gpui/src/main.rs:20696-20715` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` occurrence; no outside gesture can clear it. This is **residual unchanged from fleet55** and remains a **new regression/reintroduction relative to fleet45**.
2. **UP56-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`rust/apps/dsh-gpui/src/main.rs:9564-9575`) delegates only to `close_drawer_surface`; that function (`rust/apps/dsh-gpui/src/main.rs:10665-10690`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`rust/apps/dsh-gpui/src/main.rs:7638-7646`) only clears composer stats, not turn usage. This is **residual unchanged from fleet55** and remains a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP56-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4599`). The toggle at `rust/apps/dsh-gpui/src/main.rs:20117-20134` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45/fleet55**, broadened because outside dismissal is absent.
4. **UP56-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:244-252` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45/fleet55**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136` while the u115a turn tail delegates to u116b at `u115a/view.rs:1242`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 71192adb classification |
|---|---|
| D1 outside pointer dismissal | **residual unchanged from fleet55; new regression/reintroduction relative to fleet45** as UP56-D1 |
| D2 basic Escape dismissal | **residual unchanged from fleet55; new regression relative to fleet45** as UP56-D2 |
| D3 sibling exclusion | **residual and broadened** as UP56-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP56-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP56-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show 71192adb8480ad4c6102f808a241edc620829e61:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
