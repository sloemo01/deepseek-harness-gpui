# fleet44 lane usage-panel-dismiss-residual — evidence

- Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (devin/vm3-central6eebbc-ui-validation, central26c6 integration of `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`)
- Analysis window: 2026-11-29T05:20–05:22Z (static, exact-commit `git show`/`git grep`; never the mutable checkout)
- Binary freshness: `/Users/devin/dsh-fleet44-runtime/dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` **matches** `/Users/devin/dsh-fleet44-runtime/build-manifest.json` (candidate_commit = exact candidate), built 2026-11-29T05:19:43Z, verified 05:21:58Z. No runtime launch performed, so `/tmp/dsh44-runtime-lock` was never touched.
- fleet40 baseline revalidated, not copied: `fleet40-b94d86436/usage-panel-dismiss/result.json` (4 defects D1–D4 + residual D5).

## Exact commands

```
git cat-file -t 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1          # -> commit
git log -1 --format='%ci %s' 2675a9d...                           # 2026-11-28 21:19:30 -0800 Fix central26 integration compile validation
git show 2675a9d...:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git show 2675a9d...:rust/apps/dsh-gpui/src/main.rs | grep/sed     # wiring references below
git show 2675a9d...:rust/crates/client/ui-chat/src/units/u115a/view.rs | grep usage
git grep -n "u115a::view" 2675a9d... -- rust/apps rust/crates     # no app wiring (dead code)
shasum -a 256 /Users/devin/dsh-fleet44-runtime/dsh-gpui
cat /Users/devin/dsh-fleet44-runtime/build-manifest.json
# oracle (TypeScript, read in working tree — oracle repo is the comparison reference):
packages/client/ui-chat/src/client/chat/stat-dialog.ts
packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts
```

## Pass/fail matrix vs oracle

| Behavior | Oracle | Candidate 2675a9d | Verdict |
|---|---|---|---|
| Outside pointerdown closes panel | `stat-dialog.ts:40` + `useDismissOnOutsidePointer.ts:24-33` | `usage.rs:325-332` `on_mouse_down_out` → `CloseOutside`; `main.rs:19958-19987` dispatch wired | **PASS (fleet40 D1 FIXED)** |
| Same-trigger click does not reopen after outside close | capture/bubble ordering in browser | position-keyed suppression `usage.rs:126-166`, unit-tested | PASS |
| Escape closes panel | `stat-dialog.ts:44-48` any-Escape document keydown | `main.rs:20447` live `capture_key_down` → `shortcut_key_down` (8973-8975) → `escape_key_down` branch (9219-9224) → `close_stats_popover_on_escape` (7216-7232) | **PASS with edge residuals (fleet40 D2 FIXED; see D7)** |
| Panel closes on click, not on press | trigger inside root → no outside-close on trigger press | trigger is outside the deferred panel → `CloseOutside` fires at mouse-down on the trigger | **FAIL minor (D6, new)** |
| Sibling exclusion, mouse path | outside-pointerdown closes sibling before its trigger click | same effect via `on_mouse_down_out` | PASS (improved since fleet40) |
| Sibling exclusion, keyboard activation | capture-phase click listener `stat-dialog.ts:49-58` closes siblings even without pointerdown | no equivalent; `usage_open_turns` BTreeSet keeps both open | **FAIL minor (D3 residual, downgraded)** |
| Escape with modifiers / terminal focus / active modal | still closes | filtered before usage-close branch (`main.rs:9192-9219`) | **FAIL minor (D7)** |
| Viewport clamping / flip fallbacks / scroll | `stat-dialog.module.css` anchor positioning + position-try + insets + max-height scroll | fixed `absolute bottom 36 left 0`, no clamp/flip/scroll (`usage.rs:321-323`) | **FAIL moderate (D4 residual, unchanged)** |
| Session switch clears panels | — | `main.rs:10416-10417`, `11597-11598` | PASS |
| Content/timing rows, formatting, skin | TurnUsagePanel.tsx / token-format.ts | unchanged from fleet40 passes; `turn_usage_detail_rows` unit-tested in usage.rs | PASS |
| Legacy u115a implementation | n/a | still present, still unwired dead code (8 usage refs in `u115a/view.rs:1127+`, no `u115a::view` consumer in rust/apps) | residual wiring trap (D5, unchanged) |

## Defect summary (open at candidate)

1. **D4 moderate, residual** — no placement clamping/flip/scroll; panel can clip off-viewport.
2. **D3 minor, residual (downgraded)** — keyboard activation of a sibling trigger leaves multiple panels open.
3. **D6 minor, new** — press-time (not click-time) close on the trigger; press-and-drag-away closes the panel where oracle keeps it open.
4. **D7 minor, residual edge of fixed D2** — Escape filtered in terminal region / with modifiers / with active modal.

## Fixed since fleet40

- **D1 (major) FIXED**: outside-pointer dismissal fully wired through deferred panel + shell dispatch.
- **D2 (major) FIXED**: Escape dismissal wired through a live capture-phase listener chain; fleet40's "dead code" concern resolved (`main.rs:20447`).

## Runtime note

No GUI runtime smoke: every open defect is a provable absence of behavior in source (no handler branch, no placement constraint), and both fixes are provable presences of wiring plus unit-tested state machines. The runtime lock was therefore never acquired; no processes launched; no temp state to clean.
