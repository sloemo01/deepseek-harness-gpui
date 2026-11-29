# V25 session panel post-fix evidence

Baseline mismatch reproduced before the rewrite: the live crate was one approximate inline `u126b/mod.rs` implementation. It did not expose the oracle element ids, exact probe/presentation matrix, persisted-section-order splice semantics, workspace path fallback/target protocol, panel details rows, or the exact CSS-derived panel/toggle geometry.

Post-fix implementation is mechanically split into oracle-owned units:

- `src/units/u126b/visibility.rs`: `dsh.sessionPanel.pinned`, exact `presentationOf` matrix, any-probe room semantics, at-most-one overlay, canonical JSON boolean persistence, exact-`false` restore, stable observable snapshot identities, bounded probe/session maps with detach/dispose removal.
- `src/units/u126b/sections.rs`: `dsh.sessionPanel.sectionOrder`, Environment-first ordering, registered-order fallback, insertion at the Environment anchor, exact splice behavior including the forced `after` placement for Environment and complete-live-order persistence.
- `src/units/u126b/geometry.rs`: 40px clear, 8px edge, 300/360px dock bounds, 280px overlay cap, 348px docking boundary, fractional probe widths, panel max-height calculation, and row/section metrics transcribed from the CSS oracle.
- `src/units/u126b/behavior.rs`: 200ms enter/exit decision state machine, reduced-motion and room-change suppression, composition guard, overlay dismissal decisions, focus return, drag-half/drop target state, and bounded one-shot transition state.
- `src/units/u126b/rows.rs`: POSIX-only home abbreviation, exact path splitting/root separator behavior, current→createdIn→workspace fallback, `{"kind":"directory","value":{"sessionId","path"}}` activation payload, project row and fold geometry.
- `src/units/u126b/details.rs`: status dot, token/duration facts using `database-outline` and `clock-outline`, exact font/line/gap metrics, elapsed-time formatting.
- `src/units/u126b/panel.rs`: `dsh-session-panel-${sessionId}` / `dsh-session-panel-toggle-${sessionId}`, 28px flat-list toggle with 6px indicator ring at top/right 5px, dock probe, panel chrome, separators, section heads/actions/grips/drop lines, scrollable panel, and enter/exit opacity+8px translation equivalent.
- `src/units/u126b/locales.rs` and `l10n.rs`: oracle key set and language→en→zh fallback behavior.

Validation after the final edit, run from `rust/` with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target CARGO_BUILD_JOBS=2`:

```text
cargo fmt --all -- --check                         PASS
cargo check -p dsh-client-ui-session-panel         PASS
cargo test -p dsh-client-ui-session-panel          PASS: 27 passed, 0 failed; doc-tests 0
```

The focused tests cover the oracle matrices for visibility/probe room/persistence, section ordering and movement, geometry boundaries, path abbreviation/fallback/protocol payloads, motion/composition/focus/reorder behavior, and locale key/fallback behavior.

Integration needs outside this lane's ownership:

1. The host shell must observe `session-panel-dock-probe` width (0..1px), feed `SessionPanelState::set_probe_width`, and reserve transcript room when `pinned` is true.
2. The host must route keyboard/pointer overlay dismissal, drag/drop pointer positions, focus return, context menus, and section slot bodies into the exported pure behavior/render inputs.
3. `SessionPanelRenderInput::reserve_requested` is the explicit native replacement for the DOM-only `data-session-panel-reserve` marker and must be consumed by the integration lane.
