# V3 browser first-run continuation comparison evidence

## Live capture setup

- Oracle reference: `oracle-live-first-run-reference.png`, carried forward from the VP-001 live oracle capture because the TypeScript oracle surface was not changed in this lane.
- Current Rust capture: `rust-first-run-current.png`, captured at 1440×900 from the real Rust/Axum host and Rust/Leptos WASM artifact built in this worktree. Chrome required Playwright `bypassCSP` because the current Rust host CSP blocks its generated inline bootstrap; this is a host artifact/CSP migration limitation, not a presentation shortcut.
- Menu evidence: `rust-workspace-menu-current.png` and `rust-permission-menu-current.png` are live Rust captures.
- Machine measurements are in `runtime-geometry.json`.

## Exact preserved first-run geometry

Current Rust live geometry at 1440×900:

- workspace trigger: x `473.296875`, y `406`, height `28`, font `13px/20px`; oracle x/geometry baseline from VP-001 was x `473.296875`, y `406`, height `28`. Width differs only because the Rust host resolves the workspace label to `devin` in this capture.
- permission trigger: x `521.296875`, y `520`, width `159.25`, height `28`, font `13px/20px` — exact prior oracle geometry.
- model trigger: x `1070.703125`, y `520`, width `108.984375`, height `28`, font `13px/20px` — exact prior oracle geometry.
- composer card x `469.296875` matches the oracle x exactly. Its measured height is `116` in this backend-limited capture rather than the oracle's compact first-run height because catalog backends are absent and the Rust composer currently renders fallback controls/copy in a taller local arrangement; this remains a known mismatch.
- preset trigger now begins at x `560.859375` because it is placed after the actual workspace chip width. The prior standalone fixed-position 2px mismatch is therefore no longer the relevant comparison; final oracle-relative flex placement still needs live oracle comparison with the same workspace label.

## Continuation improvements implemented

- Session rows are real Host `session/list` rows bounded to 256 entries, grouped per workspace, filter subagent-origin rows, reuse blank sessions through explicit `sessionId`, show oracle localized New Session/Untitled titles, oracle relative-time buckets, row selection keyboard/click behavior, and StateDot ongoing/idle SVG/CSS semantics mechanically copied from `ui-primitives`.
- Active conversation transition: first prompt keeps the composer in active phase, bounded `session/events` pages (128 messages) render oracle user bubble geometry (`max-width: min(70.2% of chat column, 82%)`, padding `10px 16px`, radius xl, 14/22 typography) and assistant text rows.
- Menus now use one active-menu owner, auto-focus the first enabled menu item, close on outside click/Escape, and implement oracle-style ArrowUp/ArrowDown/Home/End movement across enabled menu items.
- Workspace locale dictionary extraction now mechanically carries all 130 oracle workspace keys across eight locales; directory-browser extraction carries all 13 oracle browser dialog keys across eight locales.
- Directory browsing was moved out of the inline menu approximation into a separate oracle-shaped modal implementation: 680×500 clamped dialog, exact header/footer padding, breadcrumb bar, Miller-column widths/gap/divider/28px rows, hidden-files toggle, Open/Cancel, and nested New folder dialog geometry/copy. The right column and create flow are implemented, but draft path editing and full quiet two-pane navigation remain incomplete.

## Backend/host limitations visible in evidence

- The Rust host currently has no `directoryPicker/list` endpoint composition (the browser receives 404), so the dialog implementation cannot be proven live end-to-end. `rust-directory-dialog-current.png` therefore still shows the first-run shell rather than the dialog. This is documented as a backend composition limitation; the Rust DOM/CSS implementation itself is present in `browser_app.rs` and `browser_shell.css`.
- `session/modelCatalog`, permission catalog, preset catalog, and prompt execution are also incomplete in the Rust host composition, so catalog rows and real assistant streaming cannot be validated here.
- The CSP bypass required for capture is host artifact packaging debt, not a UI parity requirement.

## Remaining oracle gaps

- Session rows do not yet implement pending-interaction/error/unread status because those require the `sessionStatus/follow` stream and ui-session pending interaction composition, not just `session/list`.
- Context menus, pin/archive/rename actions, search results, and exact unread badge semantics remain absent.
- Directory picker still lacks path-editor scanning/debounce, full parent+child quiet landing behavior, deep right-column descent, exact focus restoration, and loading/truncation states.
- Menus are not portal/collision-positioned and do not yet implement oracle typeahead/submenus/check glyph geometry.
- Responsive width dragging/persistence and ResizeObserver composer custom properties remain incomplete.
