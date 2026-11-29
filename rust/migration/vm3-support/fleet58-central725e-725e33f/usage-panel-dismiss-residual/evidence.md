# usage-panel-dismiss-residual — fleet58 central725e / 725e33f2

## Verdict

**FAIL** at exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`. Four TurnUsagePanel defects remain: outside pointer/click dismissal is absent, plain Escape never dismisses the panel, sibling activation can leave multiple panels open, and the panel still lacks viewport clamping/flip/scroll behavior. Content, compact/exact token formatting, completed-turn timing, detailed-mode gating, click-only trigger activation, same-trigger toggle close, inside-click non-dismissal, and session-switch clearing pass by exact-source comparison.

This is not copied from fleet57: every lane-relevant non-`main.rs` file is byte-identical between `4265dcaee0524760e053106a80a1dab890e3831f` and `725e33f29b3c3e336fa9aade145c7de68d95701b`, while `main.rs` changed overall but its `escape_key_down`, `close_drawer_surface`, `close_stats_popover_on_escape`, usage-toggle, and root mouse/key blocks are byte-identical. See `mechanical_compare.json`, `relevant-diff-4265-725e.txt` (empty), and `relevant-main-diff-grep.txt` (no relevant hunks).

## Runtime provenance and lock discipline

The fresh manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` is for the exact candidate and build exit 0, built `2026-11-29T14:26:27.184922+00:00`. Both binary hashes/sizes match the manifest (`binary-verification.json`). No GUI/app process was launched, no screenshot was taken, and `binary_built_at` is intentionally empty in the lane result because this is a static-only decisive validation. `/tmp/dsh58-runtime-lock` was initially observed owned by `memory-base-light` pid 44126 and finally observed owned by `plugin-install-activate-residual` pid 54591; it was never acquired, stolen, or modified by this lane. Since the exact immutable source contains no code path capable of dismissing usage state for outside/Escape, runtime GUI interaction cannot overturn those negative results.

## Exact oracle references

Oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`:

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

Representative commands are in `commands.txt`. All candidate source reads used immutable `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:path`; no mutable parent-checkout source was used as evidence.

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only; no binaries, node_modules, payload caches, target dirs, or extraction trees were copied.
