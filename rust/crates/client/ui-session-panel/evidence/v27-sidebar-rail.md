# V27 sidebar rail evidence

## Oracle source facts

Read live in dark mode at `http://127.0.0.1:3080/` through the existing Chrome CDP session, and cross-checked against the TypeScript oracle:

- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1311-1325` renders Add Workspace in the section header only when the directory flow exists; its rail glyph is `IconProjectAddOutlineRegular` at 18px.
- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1348-1363` renders Search as the separate collapsed control; its glyph is `IconSearchOutlineRegular` at 18px.
- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1365-1368` keeps the list seat mounted but renders the list body only for `wide`.
- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:287-334` gives both rail controls 36×36px boxes, 12px bottom rhythm, 12px (`--dsw-radius-md`) rounding, primary label ink, and the shared interactive hover fill.
- The live oracle collapsed rail button order and positions measured in dark mode were: Open sidebar (36×36 at x=10,y=18), New session (36×36 at x=10,y=66), Plugins (35×36 at x=10,y=114), Automation tasks (35×36 at x=10,y=162), More (36×36 at x=10,y=210), Add workspace (36×36 at x=10,y=258), Search sessions (36×36 at x=10,y=306). No Workspace or Session title rows are present. The raw DOM measurement is `oracle-collapsed-rail-dom.json`.

Captures:

- `oracle-collapsed-rail-dark.png` — live oracle dark collapsed rail.
- `rust-before-sidebar-dark.png` — Rust dark expanded sidebar before collapse.
- `rust-collapsed-before-dark.png` — first Rust collapsed capture (with Preview Notice visible).
- `rust-collapsed-before-clean-dark.png` — Rust collapsed rail; the rail stops after More and lacks the oracle's Add Workspace and Search controls.

The orchestrator's `/Users/devin/screenshots/dark-audit-report.md` and `dark-*.png` inventory were not present on this VM (`/Users/devin/screenshots` contained no `dark-*` files when checked), so the live oracle and running Rust app were used directly.

## Implemented inside this lane's ownership

`src/units/u126b/sidebar_rail.rs` now carries a compile-checked GPUI implementation of the oracle collapsed workspace rail:

- top-down Add Workspace then Search control order, with Add omitted when no directory flow exists;
- no compressed Workspace or Session rows (`collapsed_rail_shows_workspace_rows() == false`);
- exact 36×36px control size, 12px entry rhythm, 18px glyphs, 12px radius, primary ink, and interactive hover fill;
- exact oracle glyph ids already extracted in the Rust icon inventory: `project-add-outline` and `search-outline`;
- oracle Tooltip bubble typography and shortcut-keycap geometry (13/20 label, 3px vertical padding, 7px horizontal padding, 8px label/key gap, 11/14 keycaps, 16px keycap height, 4px keycap radius, tooltip key background);
- a permanently mounted empty flex list seat, matching the oracle's wide-only list body.

## Integration blocker / exact call-site need

The ownership assignment does not cover the crate or app shell that actually mounts the workspace browser. The visible defect cannot be fixed solely by changing runtime behavior in `rust/crates/client/ui-session-panel` because nothing in the collapsed sidebar consumes this crate.

The existing native workspace browser already hides row bodies in rail mode at `rust/crates/client/ui-workspace/src/units/u165c/view.rs:3340-3367` (`body = None` when `wide` is false) and already renders its rail search control. The running app shell simply does not mount that browser in its collapsed branch: `rust/apps/dsh-gpui/src/main.rs:12601-12635` renders toggle, New Session, panel navigation, then a plain `.child(div().flex_1())` spacer at line 12620 before account chrome.

The required integration edit, owned by the app/integration lane, is to replace that spacer in `rust/apps/dsh-gpui/src/main.rs` with the workspace browser entity (or mount the rail implementation through whichever crate the integration lane chooses), so the collapsed branch contains:

```rust
.child(self.workspace_browser.clone())
```

`sync_workspace_sessions` already publishes `snapshot.wide = self.sidebar_open && !self.sidebar_state.collapsed` at `rust/apps/dsh-gpui/src/main.rs:8961`, so once mounted the existing `ui-workspace` rail path receives the correct collapsed state. No `ui-session-panel` API dependency is required for that minimal correct fix.
