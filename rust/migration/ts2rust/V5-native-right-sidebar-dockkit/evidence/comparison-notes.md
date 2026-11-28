# V5 native right-sidebar/dockkit comparison evidence

Oracle sources inspected read-only under `/Users/devin/repos/deepseek-harness/packages`:

- `client/ui-dockkit/src/components/dockkit.module.css`
- `client/ui-dockkit/src/components/TabMenu.tsx`
- `client/ui-sidebar-right/src/client/shell/SidebarRight.tsx`
- `client/ui-sidebar-terminal/src/client/TerminalGuide.tsx` and `TerminalGuide.module.css`
- `client/ui-sidebar-files/src/client/definition.tsx`
- `client/ui-sidebar-browser/src/client/definition.tsx`

## Reproduced pre-change mismatch

The native shell at baseline commit `ac284e436625400ce8b23bb55aabce2c98c4cc41` composed three independent tracks in `rust/apps/dsh-gpui/src/main.rs` instead of the oracle's single `ui-sidebar-right` dockkit surface:

1. generic `right_sidebar` (`main.rs` root composition, baseline around 13079-13220),
2. terminal-only `terminal_sidebar(width,height,...)`, and
3. separate fixed-width `workspace_panel(files_width,...)`.

The terminal surface contained only terminal guide/terminal bodies; it had no browser or files tab kinds. The files panel had its own 42px header and close control. There was no right-dock tab context menu, no split/fullscreen/collapse controls in terminal chrome, no More tools popover, and no drag/drop/drop-scrim surface. This mismatch was reproduced statically before editing by comparing those root composition branches with the oracle README contract: one dockkit tree per session, bodies registered by kind, and fullscreen/collapse riding in the top-right pane strip.

## Oracle geometry and copy mechanically transcribed

From `dockkit.module.css`:

- strip: height 28px inside a 38px visual row (`height: 28px; padding: 10px 6px 0 10px`), 4px tab gap;
- tab chip: min-width 80px, max-width 170px, height 28px, horizontal padding 10px;
- tab close target: 20x20px, logically 4px from top/right in the oracle;
- strip controls: 28x28px buttons, 6px padding, 15px icons;
- tab menu: minimum width 96px, 4px padding, 0.5px `border-l2`, elevated/fixed layer, z-index 70 in the DOM oracle;
- terminal guide card: full-width flex row, 14px gap, minimum height 56px, `14px 20px` padding, 0.5px `border-l3`, guide-entry radius, layer-1 fill;
- guide text: title 14px / 1.4 line-height; description 11px / 1.4 line-height in tertiary color;
- shell trigger: 20x20px target, 14px icon.

The Rust implementation in `rust/apps/dsh-gpui/src/main.rs` now uses these values directly around the tab strip and guide cards: `h(px(28.0))`, `px(px(10.0))`, `min_w(px(80.0))`, `max_w(px(170.0))`, 28x28 controls with 15px icons, `min_h(px(56.0))`, `px(px(20.0))`, `py(px(14.0))`, `gap(px(14.0))`, 0.5px borders, 14/19.6px title, and 11/15.4px description.

Exact official SVG bytes were copied from the oracle artwork into `GUIDE_FILES_ARTWORK_SVG` and `GUIDE_BROWSER_ARTWORK_SVG` instead of redrawn as approximations. Guide copy was mechanically transcribed from the oracle definitions:

- `Workspace files` / `Browse files in this session's workspace` (order 10)
- `New terminal` / `Run commands in the Session workspace` (order 20)
- `Browser` / `Browse web pages` (order 30)

Context-menu labels and visibility use the existing Rust transcription of oracle locale copy:

- `menu.close` = Close
- `menu.closeOthers` = Close Other Tabs
- `menu.closeRight` = Close Tabs to the Right, only rendered when right-side tabs exist

## Native changes visible in state/DOM-equivalent ids

`terminal_sidebar` now dispatches bodies by tab kind rather than assuming terminal content:

- `files` tabs render the exact native `FilesNavigatorView` plus `DocumentPreview` body in one right-dock surface;
- `browser` tabs instantiate the bounded strict `BrowserController`/`BrowserTabView` carrier seam with tab-key state retention;
- terminal tabs retain the existing terminal host, retry, ctrl/meta paste and input mapping, scrollback virtualization, shell-discovery loading/error/empty states, and bounded shell menus.

Workspace references and the files action now open/reveal a `files` dock tab instead of compositing a separate workspace panel. The root composition no longer reserves or renders the separate `files_width` track.

The strip now includes oracle-positioned trailing controls:

- `terminal-new-tab` opens the Start/guide tab rather than immediately creating a terminal;
- `terminal-split-pane` invokes the existing split-tree controller operation;
- `terminal-toggle-fullscreen` invokes the shared fullscreen state;
- `terminal-sidebar-collapse` remains the collapse control.

Secondary-clicking a tab opens `right-dock-tab-menu`; rows are `right-tab-menu-close`, `right-tab-menu-close-others`, and conditionally `right-tab-menu-close-right`. Menu geometry is the oracle-derived 96px minimum, 4px padding, 0.5px layer-2 border, elevated layer-2 fill, placed beneath the 38px strip inside the dock surface.

## Remaining exact-parity limitations disclosed

This lane does not claim full drag/drop, floating, portal, or simultaneous split-pane visual parity. The underlying `ui-sidebar-right` model already contains split/floating state transitions and `ui-dockkit` contains the complete ported tree/geometry planner, but the GPUI root shell still renders the primary pane body as the active visible body. Consequently:

- drag/reorder, drop hit zones, drag insertion markers, 72% alpha + 6px blur dock scrims, dashed drop hint cards, and portal-end positioning are not yet visually implemented;
- floating panes are represented in model state but not rendered as fixed/resizable floating surfaces in the app shell;
- split operations update the model but the app does not yet render simultaneous primary+secondary content with the oracle 20-80% ratio constraints;
- tab strip horizontal mask gradients are not yet implemented; the current implementation uses hidden overflow rather than the oracle 24px alpha-mask edges;
- the More tools root-action popover and unpinned guide-entry lifecycle are only partially represented by state (`right_more_menu_open`, `right_unpinned_guide_entries`) and are not yet a complete portal popover;
- browser rendering uses the existing strict `MemoryBrowserFrame` carrier seam rather than a production WebView. CSP/wasm isolation and application-origin validation are not weakened.

These limitations are intentionally documented rather than silently represented as exact parity.

## Preservation notes

- Settings object mutation and describe contracts were not edited.
- Remote/settings failure Ready-vs-disconnected semantics were not edited.
- Transcript elapsed behavior was not edited.
- Terminal bounded-memory guards (`MAX_TERMINAL_SHELLS = 64`, shell text byte caps, bounded scrollback/presentations) were not weakened.
- Browser URL parsing remains strict HTTP(S), rejects credentials/application-origin URLs, and retains the 16 KiB bound.
