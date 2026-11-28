# Terminal controller/rendering lane

Status: fix committed locally; no push and no PR.

## Scope

Verified WTB-007, WTB-008, and WTB-009 against the TypeScript oracle and three Rust baselines:

- original requested baseline `/Users/devin/dsh-main-2de7` at `2de7d16d3d19438955e0dcc1b713f49cf266c4b7`
- post-vm4 baseline `/Users/devin/dsh-main-3e492` at `3e49246a50e10651a1e3444c3a977719dcd70068`
- final current baseline `/Users/devin/dsh-main-2e243` at `2e24373669f164d0503e9774c7786988497bb5d6`

The final fix branch is `vm3rem/terminal-controller-rendering`, one commit ahead of `origin/gpui-rust-rewrite` (`2e24373669`):

- commit `612ea0207c55ee5a16bc870611d5be53c4800101` — `Fix terminal styled rendering and scrollback ownership`

No read-only checkout was edited.

## Verification findings

### WTB-007: terminal controller integration/session scoping/reconnect/retention

No isolated lane defect requiring a patch was confirmed. Current Rust already has the host terminal-controller seam with session-keyed views and lifecycle/reconnect support:

- `rust/crates/api/terminal-controller/src/units/u004c/client.rs` stores views by `SessionId` and view key, persists bindings by session/content, implements `retain_tabs`, roster `watch`, `recover`, close cleanup, and background close semantics.
- `rust/crates/api/terminal-controller/src/units/u004c/model.rs` documents that a view survives UI unmount and its process only ends on explicit close; `adopt` invokes retain and mounted reconnect behavior.

This is not byte-for-byte parity with every backend serialization feature of the TypeScript oracle, but the specific controller integration/session scoping/reconnect/retention seam is present.

### WTB-008: resize ownership

No isolated lane defect requiring a patch was confirmed. The active terminal path in `rust/apps/dsh-gpui/src/main.rs` only resizes when the projected terminal is writable and the fitted grid changes. The collapsed sidebar is not rendered, matching the oracle rule that measurement/fitting only occurs for visible writable terminal views. The oracle reference is `packages/client/ui-sidebar-terminal/src/client/terminal.tsx`, where `measure()` returns early unless visible/writable and `fitScreen()` calls both `xterm.resize(cols, rows)` and `model.resize(cols, rows)`.

### WTB-009: styled rendering, scrollback, and scroll ownership

Defect confirmed at all three baselines. Static evidence is preserved in `baseline-repro.txt`:

- baseline `apps/dsh-gpui/src/main.rs` had a single `terminal_scroll: ScrollHandle` for all terminal tabs.
- baseline rendering consumed `state.screen_text.lines()` even though styled rows were already computed as `styled_screen` and reusable styled-row helpers existed in `dsh-client-ui-sidebar-terminal`.
- `crates/api/terminal-controller/src/units/u004b/screen.rs::wrap_linefeed` marked the pre-linefeed row as wrapped before moving to the continuation row, so wrapped logical lines were not joined correctly.

Oracle comparison: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx` uses xterm with styled terminal semantics and scrollback; the separate controller uses xterm's SerializeAddon for snapshots. Rust had the data path partly available in `capture_styled_screen`, but the GPUI app ignored it.

## Fixes made

Committed locally in `612ea0207c55ee5a16bc870611d5be53c4800101`; full diff in `fix.diff`.

1. Styled terminal rows are now rendered in `rust/apps/dsh-gpui/src/main.rs` using `terminal_row_styled_text` and `terminal_visible_rows` instead of plain `screen_text` lines.
2. Terminal scroll state is keyed by `(session_id, terminal_key)` using a new `TerminalScrollState` containing an independent `ScrollHandle` and existing `TerminalScrollFollow` model.
3. The scroll container now has a per-session/per-key identity (`terminal-scroll-{session}-{key}`), removing cross-tab/shared-scroll ownership.
4. Scroll-follow behavior observes current top/bottom and calls `scroll_to_bottom` only while following.
5. Cursor positioning uses the styled screen's absolute scrollback-aware row/column and is placed inside the scrollable content rather than the viewport.
6. Scroll state is removed on explicit tab close and roster-driven terminal close.
7. `rust/crates/api/terminal-controller/src/units/u004b/screen.rs::wrap_linefeed` now performs `linefeed()` before marking the current row wrapped, so the continuation row is marked and logical wrapping behaves correctly.
8. Added the terminal-controller crate-local dev dependency `tokio = { workspace = true }`; without it the crate's tokio test macro expansion failed because the macro refers to `tokio` in the consuming crate.
9. Added `styled_capture_preserves_sgr_cells_scrollback_order_and_absolute_cursor` in `rust/apps/dsh-gpui/src/terminal.rs` to document/stress the styled capture contract.

## Validation

Commands/results are represented in artifact logs:

- `rustfmt --edition 2024 --check apps/dsh-gpui/src/main.rs apps/dsh-gpui/src/terminal.rs crates/api/terminal-controller/src/units/u004b/screen.rs` — exit 0 (`rustfmt.log`, `rustfmt.exit`).
- `CARGO_TARGET_DIR=/tmp/dsh-terminal-final-check cargo test -p dsh-api-terminal-controller --lib` after the final `2e24373669` rebase — exit 0, 11 passed (`cargo-test-terminal-controller-2e243.log`). Key regression `carriage_rewrites_wrap_and_wide_text_render_logically` passes.
- Before the final baseline advanced, `CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=/tmp/dsh-terminal-check2 cargo check -p dsh-gpui -j2` completed successfully in 2m47s with warnings only (`cargo-check-dsh-gpui.log`). This validates the same lane diff after the `3e49246a50` rebase. A post-`2e243` broad GPUI rebuild was not rerun because the final central advance was an unrelated backend/persistence/provider/plugin wave, the rebase was conflict-free, disk was near capacity, and the disk instruction prohibited broad workspace builds.
- An attempted post-`3e492` `cargo test -p dsh-gpui terminal::tests` did not reach the focused tests because the shared VM ran out of disk while compiling unrelated dependency crates. This is environmental evidence, not a product failure; the terminal-controller focused tests pass and the GPUI package compile check passed.

## Residual parity gaps / blockers

- Rust backend snapshot/recovery still uses plain text in `u004b/screen.rs::serialize`, while the oracle uses xterm `SerializeAddon`; `u004b/terminal.rs` still leaves `encoded_screen`/`styled_screen` unset. Reconnected clients may lose some escape-sequence styling fidelity. This is larger backend parity work and was not isolated into this lane fix.
- `TerminalPresentation::view_state` still uses `TerminalTheme::default()` rather than fully wiring OSC palette/theme state.
- Font metrics are approximate in the GPUI cursor placement (`7.8px` cell width assumption); this lane did not implement full terminal font measurement.
- The final `2e243` rebase has focused crate validation but not a fresh full GPUI compile because of shared-VM disk constraints.

## Artifact index

- `baseline-repro.txt` — static baseline comparison for original, intermediate, and final baselines.
- `fix.diff` — complete final branch diff versus `origin/gpui-rust-rewrite` (`2e24373669`).
- `git-status.txt` / `git-log.txt` — branch state and recent commits.
- `rustfmt.log` / `rustfmt.exit` — formatting validation.
- `cargo-test-terminal-controller-2e243.log` / `.exit` — final focused terminal-controller validation.
- `cargo-test-terminal-controller.log` / `.exit` — same focused validation before the final baseline advancement.
- `cargo-check-dsh-gpui.log` — successful package-scoped GPUI compile validation on the pre-`2e243` lane state.
- `structured-output.json` — machine-readable lane summary.
