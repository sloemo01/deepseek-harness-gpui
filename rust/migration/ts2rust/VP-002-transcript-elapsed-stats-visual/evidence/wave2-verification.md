# VP-002 wave 2 verification evidence

## Oracle extraction baseline

The required hardened bundle command was rerun successfully after the assignments schema correction. The authoritative extraction is `../ts2rust-ir.json`; `../skeleton-index.json` records complete extraction of `StatsPills.tsx` (349 lines, 13,993 bytes) and `InputBar.tsx` (607 lines, 31,808 bytes) with zero parse diagnostics. Unfinished generated Rust todo skeletons were removed and are not production code.

## Reproduced pre-edit mismatch

`wave2-reproduction.md` was committed before these production edits. It records the exact mismatch: the Rust InputBar showed only a plain `context_used_percent` reading rather than the oracle ContextMeter; StatsPills/ContextMeter panels lacked the oracle viewport width/height clamps; browser/native transcript chrome hardcoded English/system locale rather than accepting the host language; and the production runtime is composed outside the owned crates.

## Post-fix implementation evidence

- ContextMeter is now real composer state in `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`: pressure/breakdown facts enter `InputBarFacts` at lines 76-77, `InputBar::update` refreshes and auto-closes unavailable occupancy at lines 492 and 522, and render dispatches toggle/close gestures and passes the measured window viewport to `render_context_meter` at lines 879-918.
- Shared oracle popover arithmetic is public in `rust/crates/client/ui-conversation/src/units/u117c/styles.rs` lines 11-58: `calc(100vw - 24px)` width yield, independent min/max width clamps, and the oracle max-height/frame-overlay calculation. It is re-exported through `u117c/mod.rs` for feature adapters.
- Native ContextMeter uses those clamps at `u117c/context_meter.rs` lines 458-467 and retains outside-pointer dismissal, Escape-on-focused-trigger close, occupancy-loss close, proportional breakdown segments, locale-owned labels, and exact compact token rounding. Focused tests at lines 570-583 cover 264px, 176px narrow-viewport, zero-width degenerate, and max-height cases.
- Native StatsPills use the same detailed-dialog width/height constraints at `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs` lines 565-579. Tests at lines 819-833 cover the oracle 300/440px preferred bounds, the 296px narrow-viewport yield, and 456px max height for a 320x480 viewport.
- `InputBarSlotRenderer` now receives the measured `PopoverViewport` and `&App` (`input_bar.rs` lines 418-419), so feature-owned dock entries can render theme/theme-aware anchored popovers rather than being limited to static elements. `stats_pills_dock_slot_renderer` at `stats_pills.rs` lines 732-764 is the replacement-compatible native bridge for the two ordered `conversation.composer.dock` entries.
- Browser render adapters in `rust/crates/client/ui-chat/src/leptos.rs` now expose trigger/portal pairs (`AnchoredBrowserPopover`, line 597), exact StatsPills trigger/dialog structure and icons (lines 757-793), ordered two-pill emission, ContextMeter ring/breakdown markup (line 846), exact CSS viewport clamps, `position-anchor`, and oracle `position-try-fallbacks` plus reusable `@position-try` style resources at lines 582-594.
- Browser transcript locale is explicit host input through `TranscriptRenderOptions` and `transcript_html_for_locale` at `leptos.rs` lines 955-1148. The running footer includes the oracle whale-tail SVG path and localized running text; reasoning/running rows retain projection language in `u115a/transcript.rs` lines 44, 91, 667, and 908.

## Validation results

All edited Rust files were formatted with `rustfmt --edition 2024`.

Passed after the final edits with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2`:

- `cargo check -p dsh-client-ui-chat -p dsh-client-ui-conversation`
- `cargo test -p dsh-client-ui-chat --lib leptos` — 5 passed
- `cargo test -p dsh-client-ui-chat --lib stats_pills` — 4 passed
- `cargo test -p dsh-client-ui-chat --lib u115a::transcript` — 2 passed
- `cargo test -p dsh-client-ui-chat --lib browser::tests::transcript_memory_indexes_and_streaming_arguments_are_bounded` — 1 passed
- `cargo test -p dsh-client-ui-conversation --lib u117c::context_meter` — 6 passed
- `cargo test -p dsh-client-ui-conversation --lib u119c::input_bar` — 5 passed

The shared target occasionally serialized behind other lane lock holders and once reused stale dependency metadata for `ui-conversation`; changing the public re-export/import path and recompiling produced the passing results above. No source outside the lane-owned crates was edited.

## Memory evidence

Count/byte evidence is bounded and test-backed, but no whole-app RSS measurement was run and none is claimed.

- `rust/crates/client/ui-chat/src/browser.rs` keeps the fixed-size turn-facts projection at `MAX_TURN_FACTS = 1024` (line 37), evicts oldest entries when over budget (line 551), and the focused memory test applies 1,100 turn/start events and asserts both assembler and snapshot lengths remain exactly 1024 (lines 1401, 1437-1439). The same test covers bounded request-configuration retention and byte-truncated streaming tool arguments.
- New/touched popover state is fixed-size: `ComposerStatsOpen` is two booleans; `ContextMeterState` is two copyable projection options plus one boolean; ContextMeter proportional segments are at most system/tools/messages; the ordered browser stats adapter emits at most activity/usage entries. There are no new unbounded caches, event-log mirrors, or per-row popover allocations retained across renders.
- Browser adapter nodes are render outputs rather than retained state. Their row counts are fixed by the stats dialog model or the three context breakdown buckets; transcript HTML still derives from the bounded browser projection.

## Runtime/integration blocker evidence

A live oracle-vs-Rust transcript screenshot pair is still not claimed. The production native shell does not currently compose the owned InputBar/StatsPills/ContextMeter surface: `rust/apps/dsh-gpui/src/main.rs` constructs primitive `ComposerInput` directly at lines 926-931 and renders transcript rows directly through `browser_rows_within`/`render_row` at lines 5633-5670. That file is outside this lane's ownership. Likewise, no production reference to `stats_pills_dock_slot_renderer` exists outside the owned feature crates. Running the current production shell would therefore measure the old composition, not the repaired owned components.

This is a service/composition blocker, not a styling gap that can be hidden in this lane. The owned crates now provide the platform-neutral state, GPUI renderer, slot bridge, and browser adapters; the unowned app/web composition seats must instantiate them before a truthful live runtime pair can be captured.

## Remaining parity gaps

- GPUI does not implement CSS anchor positioning or `@position-try` fallback selection; it uses trigger-relative deferred panels with the exact width/height constraints. The browser adapter carries the exact anchor/fallback CSS contract, but host wiring must emit the style resources and portal panels.
- Escape dismissal is implemented for the focused native trigger/reducer path, and outside-pointer dismissal is implemented on panels. Document-level capture-phase keyboard/pointer ownership remains a shell composition responsibility.
- Full advanced tool-card interactive behavior, recursive collapse/mouse affordances, markdown interaction parity, timer reconciliation against live backend events, responsive drawer interactions, and whole-app font-delta/responsive visual proof remain incomplete.
- The existing paired artifact `oracle-rust-static-comparison.html/.png` is static geometry evidence only. It is not represented as a live oracle-app/Rust-app screenshot pair.
