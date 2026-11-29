# Lane `usage-panel-dismiss` — TurnUsagePanel parity evidence

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)
- Rust clone repo: `/Users/devin/repos/deepseek-harness-gpui` (analyzed read-only at the exact commit via `git show`/`git grep`; the working tree is at a different commit `57a22bc1c974` and was NOT used for conclusions)
- TypeScript oracle repo: `/Users/devin/repos/deepseek-harness`
- Static analysis timestamps: 2026-11-29T03:38–03:50Z
- Build manifest `/Users/devin/dsh-fleet40-runtime/build-manifest.json`: ABSENT at first check 03:43:06Z; polled once per minute in background (see result.json for final status)

## Shipped render path (at b94d86436)

The live path is: `apps/dsh-gpui/src/main.rs` builds transcript rows via
`dsh_client_ui_chat::units::u116c::turn_tail::transcript_tail_rows` (main.rs:96,647,16972)
and renders `Row::TurnTail` through `render_turn_tail_node` (u116b/turn_tail.rs:135)
which embeds `render_turn_usage_panel` (u116b/usage.rs:202, used at u116b/turn_tail.rs:167).
Token accounting derives in `derive_turn_token_usage` (u116c/turn_tail.rs:204),
a faithful port of the oracle state machine.

The older copy in `u115a/view.rs` (`turn_tail_row_with_state`, lines 1134–1290; inline
expansion panel, 22px pill) is NOT referenced outside its own file at this commit
(verified by `git grep render_chat_node_with_state` — only hits inside view.rs). Residual
risk only, not user-facing.

## Oracle references

- `packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx` — trigger + portaled dialog
- `packages/client/ui-chat/src/client/chat/stat-dialog.ts` — open seat, dismissal wiring
- `packages/client/ui-chat/src/client/chat/stat-dialog.module.css` — anchored/fixed panel placement, position-try fallbacks
- `packages/client/ui-chat/src/client/chat/TurnUsagePanel.module.css` — trigger geometry
- `packages/client/ui-chat/src/client/chat/token-format.ts` — compact/exact formatting, cache-hit rounding
- `packages/llm/token-meter/src/turn-usage.ts` — `deriveTurnTokenUsage` lifecycle fold
- `packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx` — detailed-mode gating (line 74), closing-null early-out

## PASS matrix (content/timing/click — static, mechanical comparison)

| Surface | Oracle | Rust @ b94d86436 | Verdict |
|---|---|---|---|
| Detail rows set/order | model?, cacheHit?, input, cacheRead?, cacheWrite?, output(+reasoning) — TurnUsagePanel.tsx:82-113 | identical order in `turn_usage_detail_rows` usage.rs:39-111 | PASS |
| Exact counts in dialog, compact in trigger | formatExactCount / formatCompactCount | same split usage.rs:15-27, 211 | PASS |
| Cache-hit never rounds partial to 100; 1-decimal base precision | token-format.ts `formatCacheHitPercent` | exact port in u115a/format.rs `format_cache_hit_percent` (verified line-by-line incl. binary-search `rounded_percent_units`) | PASS |
| Reasoning suffix tertiary-colored, locale string with leading space | TurnUsagePanel.tsx:102-106 `.reasoning` span | separate tertiary suffix element usage.rs:172-182 | PASS |
| Title row: database icon + title + exact total, divider under title | TurnUsagePanel.tsx:61-69 | usage.rs:130-149 incl. icon size 14, 0.5px rule | PASS |
| Dialog min/max width 300/440, padding 16, 12px/18px text, menu bg, prominent elevation | stat-dialog.module.css | usage.rs:117-129 (min_w 300, max_w 440, p 16, bg specific_menu, elevation_prominent) | PASS |
| Panel above trigger with 8px gap | `bottom: calc(anchor(top) + 8px)` | absolute bottom 36px over a 28px trigger = 8px gap, usage.rs:246-247 | PASS (at rest; see D4) |
| Trigger geometry 28px high, padding 8px, 15px icon, tertiary label, hover/open bg | TurnUsagePanel.module.css `.trigger` | usage.rs:216-244 h 28 / px 8 / icon 15 / hover + open bg | PASS |
| Keyboard activation: Enter/Space, no auto-repeat | native `<button>` | `action_control` controls.rs:30-35 (`!event.is_held`, enter/space) | PASS |
| Click toggles open state | `setOpen(!open)` TurnUsagePanel.tsx:47 | toggle insert/remove main.rs:17294-17296 | PASS |
| Pill only in `detailed` performance-usage mode | TurnTailNodeView.tsx:74 | main.rs:17142-17147 `detailed_usage` gate, turn_tail.rs:162 | PASS |
| No pill/panel when `closing` is null | TurnTailNodeView.tsx:56 early return | u116b/turn_tail.rs:158-159 early return | PASS |
| Derivation lifecycle fold (turn/start..turn/end state machine, safe-integer guards, route attribution, optional-bucket all-or-nothing) | token-meter/turn-usage.ts | u116c/turn_tail.rs:100-520 — exact port incl. MAX_SAFE_INTEGER 2^53-1 guard, retry/retry-started handling, normalizeUsage contradiction rejection | PASS |
| Session switch clears open panels | oracle remounts dialog state per session | main.rs:17441 `usage_open_turns.clear()` on session id change | PASS |
| Locale strings | locale.ts turnUsage.* | locale_data.rs turnUsage.* identical en/zh values | PASS |

## FAIL matrix — defects

### D1 (major): No outside-pointer dismissal
- Oracle: `useDismissOnOutsidePointer(rootRef, open, setOpen, panelRef)` (stat-dialog.ts:40) closes on pointerdown outside trigger AND portaled panel; plus a capture-phase `click` listener closing for keyboard-activated sibling triggers (stat-dialog.ts:49-58).
- Rust: `git grep on_mouse_down_out` over ui-chat/dsh-gpui turn-usage path — no hit in `u116b/usage.rs`, none keyed to `usage_open_turns` in `main.rs`. The only closes are trigger-toggle (main.rs:17295) and session switch (main.rs:17441, 8802, 9961).
- Repro: open the usage panel on any completed turn, then click the transcript body, composer, or sidebar → panel stays open. Oracle: closes.

### D2 (major): No Escape dismissal
- Oracle: `keydown` listener `e.key === 'Escape' → setOpen(false)` (stat-dialog.ts:44-48).
- Rust: no Escape handling in the usage path. `escape_key_down` (main.rs:7759) only closes drawer surfaces. `close_stats_popover_on_escape` (main.rs:5842) covers only `composer_stats_open` — and is itself dead code, never registered as a listener anywhere in main.rs (verified: single grep hit at its definition). The usage trigger (`action_control`) handles only enter/space.
- Repro: open usage panel, press Escape → nothing happens. Oracle: panel closes.

### D3 (moderate): Multiple usage panels can be open simultaneously; no sibling exclusion
- Oracle: capture-phase outside click closes any open dialog before a sibling trigger opens → effectively one dialog at a time.
- Rust: `usage_open_turns: BTreeSet<u32>` (main.rs:3295) accumulates; opening turn B's panel leaves turn A's open. Only eviction is the `MAX_RESIDENT_TURN_TAILS` cap (main.rs:17297-17302), which is a resource bound, not oracle behavior.
- Repro: click usage pill on turn 1, then on turn 2 → both panels visible. Oracle: turn 1's closes.

### D4 (moderate): Panel placement lacks viewport clamping and flip fallbacks
- Oracle: CSS anchor positioning with `position-try-fallbacks` (window/opposite/wide-opposite/tall/viewport), 12px viewport insets, `max-height` with scroll (stat-dialog.module.css).
- Rust: fixed `absolute().bottom(px(36.0)).left(px(0.0))` inside the row (usage.rs:245-249), no clamping, no flip, no max-height/scroll.
- Repro: open the usage panel of the earliest visible turn near the top of the viewport (or resize the window small) → panel is clipped/off-screen in Rust; oracle flips below or clamps within 12px insets. Long detail lists (many routes) can overflow the viewport with no scrolling.

### D5 (residual risk, not user-facing at this commit): divergent legacy implementation
- `u115a/view.rs:1134-1290` carries a second, divergent TurnUsage implementation (inline in-flow expansion instead of an anchored dialog, 22px trigger vs 28px, 13px icon vs 15px, no reasoning-suffix color split). Dead at this commit but a trap for future wiring.

## Notes on non-defects
- Oracle `role="dialog"`/aria semantics have no GPUI equivalent surface; not counted.
- The `copied` feedback 1s reset in the tail row is outside this lane's scope.
