# V4 transcript / elapsed / stats oracle parity evidence

Scope: `ui-chat` / `ui-conversation` transcript, running and closed elapsed rows,
process disclosure chrome, action-row reveal state, width axis, memory bounds, and
browser SSR adapter. Oracle paths are read-only under
`/Users/devin/repos/deepseek-harness/packages`.

Live GPUI/browser screenshots were not captured in this lane because central
first-run composition is still blocked by the acknowledged settings mutation /
ready-state defects and terminal route failure documented in the lane brief. This
file therefore records exact host-independent geometry, token, copy, state, and
DOM/SSR comparison evidence rather than substituting screenshots for unlaunched
product surfaces.

## Exact oracle measurements now mirrored

| Surface | Oracle source and exact rule | Rust implementation |
|---|---|---|
| Closed process row outer box | `ui-chat/src/client/chat/TurnProcessNodeView.module.css:7`: `height: calc(33px + var(--dsh-content-font-delta, 0px))`; line 10 `.5px` bottom border | `rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs`: `h(px(33.0 + delta))`, `pb(8)`, `.5px` border |
| Closed process text | same stylesheet lines 47/54: line-height `calc(24px + delta)`; duration numerals use tabular nums | same Rust file uses theme `content_font_size`, `line_height(px(24.0 + delta))`; flat-row adapter in `u115a/transcript.rs` applies the theme code family plus `tnum` only to numeric duration fragments |
| Closed chevron | stylesheet lines 32/40: one 14px chevron rotated `180deg` when open, not a different chevron asset | `u126a/turn_process_view.rs` uses one regular `chevron-down-outline` SVG rotated by PI radians when open; SSR `leptos.rs` emits the exact oracle path `M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6` |
| Closed elapsed copy | `TurnProcessNodeView.tsx:22-31`: elapsed is `max(1000,end-start)`; stopped/error replace elapsed with Stopped/Failed; otherwise label is `message.turnProcess.took` + duration | `u126a/turn_process_view.rs` and SSR `leptos.rs` implement the same branches; the regression fixture renders English `Completed in 48s`, with no leading-zero minute/second fragments |
| Running elapsed copy | `RunningStatus.tsx:34`: `formatRunDuration(Math.max(1000, now - startTime), t)` | `u126a/running.rs` uses `(now_ms - start).max(1000)`; legacy `u115a/view.rs` now delegates to this same renderer instead of the prior sparkle/fixed-size approximation |
| Running row geometry | `ChatView.module.css:267-294`: content `gap:6`, `margin-top:4`, height `calc(28px + delta)`, text tabular, whale box `calc(14px + delta)` | `u126a/running.rs` uses content-font-minus-2, `22px + delta`, `mt(4)`, `28px + delta`, and a `14px + delta` original running-whale asset. Browser SSR uses the same values in `client/web/src/browser_shell.css` |
| Running holding slot | `RunningStatus.tsx` keeps an invisible slot while a completed/open-turn transition is waiting for the tail replacement | `u126a/running.rs` keeps a `32px + delta` transparent slot for `holding`; browser SSR emits `data-holding`/`aria-hidden` and CSS keeps the slot invisible |
| Running divider | `ChatView.module.css`: divider starts hidden and becomes visible only when the prior transcript item is output/process | Browser SSR computes the prior-row class and emits `data-divider="visible"` only for output/process rows. GPUI divider blend remains a documented approximation because GPUI has no CSS `color-mix` primitive |
| Turn-tail action reveal | `TurnTailNodeView.tsx:61`: `data-actions-reveal={endsWithResponse ? 'always' : 'hover'}`; `MessageIconActions.module.css:43` hides/restores actions on hover/focus | `u116b/turn_tail.rs` uses `ends_with_response`; non-response tails start opacity 0 and reveal through `group_hover("turn-tail")`, with focus visibility retained as far as GPUI exposes it |
| Adaptive/explicit width axis | `ui-conversation/.../ConversationWidthControls.tsx:24`: adaptive `max(680,min(column*.64,880))`; explicit clamp `[640,max(640,column-176)]` | duplicated wrong `u119c/layout.rs` logic removed; layout delegates to oracle-derived `u117c::resolve_content_width` and obsolete centered-drag test/helper was deleted |
| Embedded conversation clearance | `ConversationRoot.module.css:554`: embedded `--dsh-composer-side-clearance: 8px` | `u119c/layout.rs` test now pins 8px instead of the incorrect 12px |
| Tool-detail arrays | `process-activity.ts:58`: raw string arrays join with `', '` before whitespace normalization, producing `a b , c` for the fixture | `u116c/process_activity.rs` test corrected to oracle behavior rather than forcing implementation divergence |
| Process scroll initial position | `use-process-scroll.ts:39,70`: uncapped sync does not consume pending initial position; only closed/ungrouped layout clears it | `u116c/process_scroll.rs` tests split and pin both exact branches |

## Browser SSR adapter DOM/state evidence

The static SSR adapter in `rust/crates/client/ui-chat/src/leptos.rs` now emits:

- `<section class="dsh-chat-transcript" data-running=... data-revision=... role="log" aria-live=...>`.
- Closed turn rows as buttons with `data-kind`, `data-open` only when open, `aria-expanded` when process content exists, `disabled="disabled"` when collapse is impossible (including stopped/error always-open semantics).
- A single SVG chevron with exact oracle viewBox/path and CSS rotation for open state.
- No non-oracle visible `Process data` disclosure, assistant metadata, or raw JSON details in the normal transcript path.
- Duration fragments with `class="dsh-chat-duration-number"`, `font-variant-numeric: tabular-nums`, and no leading-zero `04` minute fixture output.
- Running rows with `dsh-chat-running`, `dsh-chat-running-divider`, `dsh-chat-running-content`, original `assets/ui-chat/running-whale@2x.png`, holding aria state, and conditional divider state.

The SSR stylesheet installed by the browser shell is
`rust/crates/client/web/src/browser_shell.css`; the V4 block reproduces the oracle
measurements above rather than leaving class-only DOM unstyled.

## Stats/context-meter composer integration evidence

`rust/apps/dsh-gpui/src/main.rs:11619-11667` composes the dock exactly in the
active non-hero path: session stats prefer runtime projections and fall back to
bounded transcript derivation; activity and usage pill models render through
`render_stats_pills`; `render_context_meter` is appended in the same dock. The
integration is hidden in hero mode or while no session is connected, matching
oracle first-run ownership. Context occupancy/pressure rounding and stats dialog
copy/state are covered by `ui-conversation` and `ui-chat` unit suites.

Browser WASM still has only the static composer seat (`ib-activity` currently
contains an empty display-contents placeholder); live browser StatsPills/context
meter data wiring remains a documented gap below rather than being faked.

## Memory / residency bounds evidence

- Streaming preparation arguments are per-call bounded at `MAX_PREPARING_ARGUMENT_BYTES = 256 KiB` and total preparation state at `MAX_PREPARING_TOTAL_BYTES = 1 MiB` in `rust/crates/client/ui-chat/src/browser.rs:37-38`; oversized deltas truncate with diagnostics (`browser.rs:738-754`).
- Request-config/provider/diagnostic indexes are bounded (`MAX_REQUEST_CONFIGS`, `MAX_PROVIDER_METADATA`, `MAX_DIAGNOSTICS`, `MAX_MATCHES_PER_CONTEXT`) and covered by `transcript_memory_indexes_and_streaming_arguments_are_bounded`.
- `u115a/transcript.rs:1088-1127` implements `browser_rows_tail_within`, a bounded sink that never materializes the full row projection before discarding older rows. It enforces per-item, item-count, and total-byte budgets and preserves stable tail order.
- `tail_projection_preserves_order_within_count_and_byte_budgets` proves newest rows `row-28..row-32` survive a five-row budget and `row-31..row-32` survive the measured two-row byte budget.
- `retain_rows_tail_within` is shared after turn-tail rows are merged because those rows are added after bounded browser projection.

## Validation notes and remaining exactness gaps

Focused tests must be read together with the command log in `validation.log`.
At the time this evidence was written, compile artifacts in the shared target were
being rebuilt after cross-lane target contention; do not treat a linker-only
missing-rlib failure as a product regression.

Known remaining gaps not hidden by this lane:

1. GPUI cannot use CSS anchor positioning for StatsPills dialogs; it uses bounded
   absolute panel placement. Trigger ownership, first-open fallback, localized
   copy, and exclusive-open behavior are implemented and tested, but exact
   viewport-edge collision behavior still differs from CSS anchor positioning.
2. GPUI cannot reproduce CSS `color-mix(in srgb, border-l1 75%, border-l2)` or
   selector `:has()`/sibling hiding semantics exactly. Current GPUI divider/state
   behavior is close but not pixel-perfect in every transcript composition.
3. Browser/GPUI live screenshots are blocked by first-run backend composition
   defects outside this lane; this is a capture limitation, not a justification
   for static layout divergence.
4. Browser WASM live StatsPills/context-meter wiring is absent: the shell has
   the composer seat, but no session projection fields or dynamic dock entries.
   GPUI composition is implemented and validated; browser live parity remains open.
5. Terminal/shell 404 panel behavior and settings mutation acknowledgement are
   owned by shell/settings lanes, not this transcript lane. They remain central P0
   defects and were not masked here.
