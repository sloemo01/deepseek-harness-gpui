# fleet46 usage-panel-dismiss-residual validation evidence

Lane: `usage-panel-dismiss-residual`  
Candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation`, centralec5 integration)  
Fleet45 baseline revalidated: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation started: `2026-11-29T06:34:25Z`  
Verdict: **FAIL — 4 residual user-visible oracle divergences**

## Decisive finding

The relevant candidate implementation did **not** change since fleet45 in any way that affects TurnUsagePanel content, completed-turn timing, trigger click behavior, outside dismissal, sibling exclusion, placement, or Escape filtering:

- `rust/crates/client/ui-chat/src/units/u116b/usage.rs` is byte-identical between fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` and exact fleet46 candidate `31fa71b4669701467269b310d760e99e69779a77` (`sha256 5d9f7f10c340e12d19cc6c9cc64a2646cd40e26a3f65399a8da4d4552c49c0b5`).
- `turn_tail.rs`, `controls.rs`, `u115a/view.rs`, and `ui-core/src/chat/format.rs` are also byte-identical (`relevant-source-hash-comparison.json`).
- In `main.rs`, the exact extracted regions for `close_stats_popover_on_escape`, `escape_key_down`, production usage dispatch wiring, and root capture/pointer listeners are byte-identical even though unrelated line numbers shifted (`mechanical_compare.json`).
- Therefore central ec5e99a5 / wave26 visual-parity work neither fixed nor altered the four fleet45 usage-dismissal defects. They are **residual**, not stale copies.

## Exact-source oracle comparison

Small numbered excerpts are machine-readable evidence:

- `excerpts/oracle-numbered.txt` — oracle `TurnUsagePanel.tsx`, `stat-dialog.ts`, `useDismissOnOutsidePointer.ts`, `stat-dialog.module.css`, `TurnTailNodeView.tsx`, `token-format.ts`.
- `excerpts/rust-u116b-usage-numbered.txt` — exact candidate u116b usage implementation.
- `excerpts/rust-u116b-controls-click-keyboard.txt` — exact click/keyboard event distinction.
- `excerpts/rust-main-relevant-numbered.txt` — exact shell state, Escape filtering, dispatch, and session-clear wiring.
- `excerpts/rust-format-numbered.txt` — exact candidate token/cache formatting implementation.
- `mechanical_compare.json` and `relevant-source-hash-comparison.json` — exact byte/region comparisons and behavior predicates.

### Passing static parity

1. **Content:** row order and optional facts match the oracle: provider/model routes, cache hit, input, cache read/write, output, and reasoning suffix. Compare oracle `TurnUsagePanel.tsx:34-38,65-103` with candidate `usage.rs:19-117`; token formatting and cache rounding compare oracle `token-format.ts:9-98` with candidate `format.rs:9-123`.
2. **Timing/placement in transcript lifecycle:** usage appears only once the turn tail has closing data and only in detailed performance mode. Oracle `TurnTailNodeView.tsx:50,74-76`; candidate `turn_tail.rs:157-174`, dispatch input at `main.rs:20232-20247`.
3. **Basic outside dismissal:** candidate `usage.rs:325-333` emits `CloseOutside`; `usage.rs:168-171` removes the open turn. This matches oracle `useDismissOnOutsidePointer.ts:24-32` for genuinely outside pointerdowns.
4. **Same-trigger click suppression:** candidate position-keyed suppression (`usage.rs:120-127,147-174`) prevents the completion click of the same mouse sequence from reopening the popover after outside close.
5. **Basic plain Escape:** candidate `main.rs:9576-9581` reaches `close_stats_popover_on_escape`, which clears `usage_open_turns` at `main.rs:7573-7589`.
6. **Session replacement:** `usage_open_turns` is cleared on session/workspace replacement paths (`main.rs:10773,11954,20619`).

These passes do not overcome the four residual failures below.

## Residual defects

Full machine-readable detail: `defects.json`. Reproduction steps are exact source-derived behavior, not speculative visual similarity.

### D4 — moderate residual — no viewport clamping, flip fallbacks, or scrolling

Oracle CSS gives the portaled panel a viewport-derived `max-height`, `overflow-y: auto`, window insets, anchor clamping, and several `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:320-334` uses only `.absolute().bottom(px(36.0)).left(px(0.0))`; `mechanical_compare.json` confirms no max height and no overflow scroll. A long route/content panel or a trigger near an edge can overflow or clip instead of flipping/clamping/scrolling.

### D3 — minor residual — keyboard activation of a sibling leaves multiple panels open

Oracle document capture-click handling (`stat-dialog.ts:39-47`) closes an existing dialog before a keyboard-activated sibling opens; the comments at `stat-dialog.ts:28-32` explicitly require this behavior. Candidate keyboard activation intentionally has no pointer position (`controls.rs:20-29`), so it produces no outside close for the first panel. `usage_open_turns` is a multi-member `BTreeSet` (`main.rs:4671`) and `apply_turn_usage_gesture` (`usage.rs:147-174`) toggles only the activated turn. The high `MAX_RESIDENT_TURN_TAILS` eviction at `main.rs:20211-20217` is capacity management, not sibling exclusion.

### D6 — minor residual — trigger press dismisses at mouse-down, before click completion

Oracle keeps the trigger inside `rootRef` (`TurnUsagePanel.tsx:41-51`), so pressing it is not outside; activation happens on click. Candidate renders the trigger as a sibling outside `gpui::deferred(panel)` (`usage.rs:317-334`) and attaches `on_mouse_down_out` only to the panel. Pressing the already-open trigger therefore hits the outside-mouse-down path and closes immediately. Press-drag-release-away closes without a completed click in the candidate, while the oracle leaves the panel open.

### D7 — minor residual — Escape dismissal filtered in contexts where oracle closes

Oracle closes on every document keydown whose `key` is `Escape` (`stat-dialog.ts:36-38`). Candidate returns before the usage-close branch when focus is in the terminal region (`main.rs:9546-9551`) or when Escape is held/repeating, composed, modified, or a modal is active (`main.rs:9552-9575`). The usage close is later at `main.rs:9576-9581`, so those filtered paths never reach it.

### Un-counted D5 wiring trap

The legacy u115a usage implementation remains at `u115a/view.rs:1127-1187`, byte-identical to fleet45, while production wires u116b directly at `main.rs:20198-20247`. Consistent with fleet44/fleet45 accounting, this remains a maintenance trap but is not counted as a separate user-visible defect.

## Runtime freshness and serialization record

The runtime manifest was present, exact, and fresh for this candidate:

- manifest candidate: `31fa71b4669701467269b310d760e99e69779a77`
- manifest built at: `2026-11-29T06:28:47.371348+00:00`
- `dsh` sha256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16` — matched
- `dsh-gpui` sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b` — matched
- verification time: `2026-11-29T06:37:36.600460Z`

Machine-readable verification: `logs/binary-verification-runtime.json` and `logs/binary-verification-command.out`; manifest copy: `build-manifest-copy.json`.

A serialized GUI probe was prepared (`driver/runtime_control.py prepare`, seed log in `logs/seeded-session.v4.jsonl`) and a non-stealing lock waiter was started. It never stole `/tmp/dsh46-runtime-lock`; observed owners are recorded in `logs/acquire-launch.log`. Runtime interaction evidence is reported in `logs/runtime-final-status.json`. The counted defects do not depend on runtime: they are direct consequences of immutable exact-candidate source wiring. No runtime pass/fail is claimed without a visible panel.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict |
|---|---|
| Detail row set/order/content, optional facts, compact/exact formatting, cache-hit rounding, reasoning suffix | PASS |
| Usage action only for completed turn and detailed mode | PASS |
| Outside pointerdown closes panel | PASS |
| Same-trigger completed click does not reopen after outside close | PASS |
| Already-open panel survives trigger mouse-down until click | FAIL — D6 |
| Press-drag-release-away leaves panel open | FAIL — D6 |
| Keyboard activation of sibling leaves exactly one panel open | FAIL — D3 |
| Plain unmodified Escape outside filtered regions closes | PASS |
| Escape edge contexts match oracle | FAIL — D7 |
| Panel clamps/flips within viewport and scrolls long content | FAIL — D4 |
| Session switch/replacement clears stale usage panels | PASS |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Runtime temporary state is confined to `/private/tmp/dsh46-usage-panel-runtime` and is removed by `driver/runtime_control.py cleanup` if a launch occurs. Artifacts contain only JSON, logs, small source excerpts, and screenshots if runtime acquisition succeeds; no binaries, node_modules, payload caches, target dirs, or extraction trees.
