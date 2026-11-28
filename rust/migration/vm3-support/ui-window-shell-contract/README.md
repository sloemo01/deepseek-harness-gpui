# UI window/shell contract

Lane: `ui-window-shell-contract` — window chrome, titlebar, traffic lights, minimize/maximize/fullscreen, vibrancy/compositing, zoom, resizing, persistence, and platform shell behavior.

## Method and evidence discipline

This lane performed **static source extraction only**. It did not compile, launch, screenshot, hit-test, or probe either application on the contended VM.

- TypeScript oracle root: `/Users/devin/repos/deepseek-harness`
- Rust/GPUI target root: `/Users/devin/repos/deepseek-harness-gpui`
- Facts marked **verified** cite exact source text.
- Absence claims are only **scoped exact-marker absences** reproduced by `validate_window_shell.py`; they are not claims about OS/toolkit defaults.
- Items marked **inference** or **unknown** must be runtime-validated before implementation or sign-off.

Artifacts:

- `window-shell-contract.json` — curated 18-row contract/parity matrix with citations.
- `window-shell-matrix.csv` — spreadsheet form of the same rows.
- `validate_window_shell.py` — owned, self-contained literal evidence scanner; syntax-checked with `python3 -m py_compile` and executed once.
- `window-shell-scan.json` — generated scan output, including exact line numbers and scoped-absence results.

Run the scan again without compiling anything:

```sh
python3 validate_window_shell.py --output window-shell-scan.json
```

## Oracle contract extraction

### Main window geometry and control defaults

**Verified:** the Electron primary window is `1280x820`, minimum `520x600` (`apps/desktop/src/main.ts:264-270`). It does not pass `center`, `x`, `y`, `resizable`, `minimizable`, `maximizable`, or `fullscreenable` (`apps/desktop/src/main.ts:264-297`). The installed Electron type documentation says `center` defaults to false and the four window-control capabilities default to true (`apps/desktop/node_modules/electron/electron.d.ts:4228-4231`, `4269-4275`, `4302-4310`, `4317-4325`, `4359-4363`); treat this as dependency-documented inference about inherited defaults.

**Target:** GPUI matches `1280x820` and `520x600` but explicitly centers the initial window (`rust/crates/ui-prelude/src/window.rs:15-25`; constants at `rust/crates/ui-prelude/src/metrics.rs:146-156`). That explicit centering is a configuration difference, not yet a proven user-visible defect because OS placement for the oracle was not runtime-tested.

### macOS chrome, traffic lights, vibrancy, and compositing

**Verified oracle:**

- Main macOS window uses `titleBarStyle: 'hiddenInset'`, traffic lights at `(16,18)`, `vibrancy: 'sidebar'`, `visualEffectState: 'active'`, and transparent `#00000000` (`apps/desktop/src/main.ts:277-287`).
- The renderer makes `html`/`body` transparent on Darwin (`packages/client/web/src/base.css:41-51`), the frame transparent, sidebar translucent, and center opaque (`packages/client/ui-layout/src/client/AppFrame.module.css:85-152`).
- Startup tests pin the native construction and material behavior (`apps/desktop/tests/main-startup.spec.ts:1157-1178`).

**Verified target:**

- GPUI sets transparent titlebar presentation outside Linux, traffic-light position `(16,18)` on macOS, and a blurred window background when `Platform::has_vibrancy()` is true (`rust/crates/ui-prelude/src/window.rs:15-35`; platform flags at `rust/crates/ui-prelude/src/theme.rs:58-86`).
- The root clear color is transparent over macOS vibrancy (`rust/crates/ui-prelude/src/theme.rs:204-211`); the shell paints sidebar tint/wash and an opaque center (`rust/apps/dsh-gpui/src/main.rs:272-297`, `681-690`).
- After opening the window it traverses all AppKit windows/views and changes each `NSVisualEffectView` material to `NSVisualEffectMaterial::Sidebar` (`rust/apps/dsh-gpui/src/main.rs:789-833`).

**Gap:** the oracle covers Electron/AppKit material reattachment while minimized or hidden by removing vibrancy and painting opaque fallback, then restoring the transparent sidebar material (`apps/desktop/src/main.ts:320-341`; test `apps/desktop/tests/main-startup.spec.ts:1289-1318`). The scan found no equivalent target markers (`window-shell-scan.json`, `target.no_vibrancy_reattach_workaround`). First reproduce whether GPUI has the same AppKit failure; if not, record an intentional non-port rather than copying dead Electron-specific logic.

### Fullscreen

**Verified oracle:**

- On macOS/Windows, enter/leave fullscreen and every finished load push `windowFullscreen` to the renderer (`apps/desktop/src/main.ts:302-312`); preload mirrors it as `html[data-fullscreen]` (`apps/desktop/src/preload-platform.ts:19-33`).
- CSS removes chrome top clearance in fullscreen and reduces the collapsed-macOS leading clearance from 160px to 84px (`packages/client/ui-layout/src/client/AppFrame.module.css:117-121`, `179-190`).
- Closing a fullscreen macOS window exits fullscreen before hiding (`apps/desktop/src/main.ts:1322-1330`; test `apps/desktop/tests/main-startup.spec.ts:1841-1856`).
- Update installation preparation also exits macOS fullscreen and times out after five seconds if the transition never completes (`apps/desktop/src/update-window.ts:7-34`).

**Verified target:** the GPUI header reads `window.is_fullscreen()` directly and uses the same 160/84 clearance constants (`rust/apps/dsh-gpui/src/main.rs:525-577`; `rust/crates/ui-prelude/src/window.rs:38-45`; `rust/crates/ui-prelude/src/metrics.rs:151-154`).

**Unknown/gap:** static source does not establish whether GPUI invalidates/renders at the correct fullscreen transition moment. No shell-driven fullscreen exit, close-hide lifecycle, or update timeout exists (`window-shell-scan.json`, `target.no_fullscreen_control`, `target.no_close_hide_interception`, `target.no_update_overlay`).

### Window drag regions

**Verified oracle:** drag geometry is an explicit DOM-order `-webkit-app-region` composition. Marked rows drag; controls, portals, and overlays subtract no-drag geometry. Sidebar top strip/logo row and conversation header are drag rows (`packages/client/web/src/base.css:53-115`; executable model `packages/client/web/src/window-drag/regions.ts:1-15`, `36-64`, `78-92`; row evidence `packages/client/ui-sidebar/src/client/SidebarRoot.tsx:298-299`, `packages/client/ui-conversation/src/client/skeleton/ConversationHeader.tsx:18`). Electron stale-rect recollection is handled by a frame watcher (`packages/client/web/src/window-drag/recall.ts:1-20`, `54-64`, `76-101`).

**Verified target:** `WindowDragRegion` maps a region to `WindowControlArea::Drag`, double-click to `titlebar_double_click()`, and non-Windows single press to `start_window_move()` (`rust/crates/ui-prelude/src/components.rs:73-87`). It is applied to the sidebar strip/logo row, rail, and conversation header (`rust/apps/dsh-gpui/src/main.rs:309-340`, `368-386`, `546-577`).

**Status:** partial static match. Exact hit-test subtraction around controls, overlays, drawer masks, and scrollable content is not inferable from the Electron DOM contract and requires native runtime hit-testing. The Electron stale-rect recall watcher should not be ported literally without evidence of the same GPUI failure mode.

### Windows caption, menu, palette, and tray

**Verified oracle:**

- Main Windows window uses hidden titlebar and native `titleBarOverlay` height 40 (`apps/desktop/src/main.ts:271-276`; constant `apps/desktop/src/windows-layout.ts:1-4`).
- Preload marks `html[data-windows-titlebar]`, sets the height CSS variable, observes language/theme styles, and sends validated colors to `setTitleBarOverlay` (`apps/desktop/src/preload-windows.ts:7-62`; `apps/desktop/src/main.ts:1310-1319`).
- Frame CSS reserves 40px, draws a drag caption band, and gives only the content area a 16px top-left radius (`packages/client/ui-layout/src/client/AppFrame.module.css:26-52`, `105-121`).
- Application/Edit caption buttons are shadow-DOM menubar items, open native popups through IPC, scale popup coordinates by Chromium zoom factor, support ArrowLeft/ArrowRight/ArrowDown, and restore editor focus/selection (`apps/desktop/src/preload-menu.ts:6-113`; `apps/desktop/src/main.ts:1277-1308`).
- Windows has a persistent tray. Close hides to background after a one-time acknowledgement persisted as `background-close-confirmed`; the Host keeps running (`apps/desktop/src/main.ts:1252-1263`; `apps/desktop/src/tray.ts:17-48`; `apps/desktop/src/background-notice.ts:1-56`; test `apps/desktop/tests/main-startup.spec.ts:1773-1795`).

**Verified target:** Windows gets non-Linux transparent titlebar presentation and three custom 46x40 caption controls using native `WindowControlArea::Min/Max/Close` hit areas (`rust/crates/ui-prelude/src/window.rs:20-30`, `47-93`). They are appended to the conversation header on Windows (`rust/apps/dsh-gpui/src/main.rs:575-577`).

**Gaps:** no caption menu, tray/background-close, or close-hide implementation was found (`window-shell-scan.json`, `target.no_windows_caption_menu`, `target.no_tray_implementation`, `target.no_close_hide_interception`). Palette synchronization, the full-width caption drag composition, and the exact 16px content-corner composition are not established in the current shell. Additionally, target single-instance claiming is invoked only under `cfg(unix)` (`rust/apps/dsh-gpui/src/launch.rs:41-57`), while the implementation itself is Unix-specific (`rust/crates/host/src/instance.rs:105-144`), so Windows lacks that part of the oracle shell lifecycle.

### Close, hide, quit, activation, and single instance

**Verified oracle:** close is prevented and converted to hide unless quitting/installer/session-ending; document and Host survive (`apps/desktop/src/main.ts:1331-1358`). Quit separately inspects Host work and confirms with the user when needed (`apps/desktop/src/quit-confirmation.ts:15-21`, `50-95`). Approved quit hides windows, disposes shell resources, closes the Host, then quits (`apps/desktop/src/main.ts:1512-1557`). macOS `window-all-closed` does not quit; other platforms quit (`apps/desktop/src/main.ts:1505-1510`).

**Verified target:** Cmd-Q invokes `Launch::quit`, waits for backend close under a 21-second upper bound, then calls `cx.quit()` (`rust/apps/dsh-gpui/src/main.rs:873-890`; `rust/apps/dsh-gpui/src/launch.rs:22-24`, `113-130`). Deep-link and reopen handling focus or recreate the primary window (`rust/apps/dsh-gpui/src/main.rs:835-847`, `849-915`).

**Status:** backend teardown is present, but user-visible close/hide/quit-confirmation semantics are gaps. Whether GPUI's default close destroys the window or exits the application is **unknown** and must be established before choosing the interception point.

### Resizing and responsive shell layout

**Verified oracle:** frame width measurement uses ResizeObserver+rAF (`packages/client/ui-layout/src/client/AppFrame.tsx:143-168`). Sidebar auto-collapse/drawer behavior, live-resize transition suppression, and pointer-cadence sidebar/right-panel drag handles are in `AppFrame.tsx:170-260`, `336-340` and `AppFrame.module.css:11-24`, `214-255`. Width actions clamp preferences (`packages/client/ui-layout/src/client/stores.ts:103-128`).

**Verified target:** the shell reads viewport width in render, auto-collapses, computes columns, and renders drawer mask/panel (`rust/apps/dsh-gpui/src/main.rs:55-77`, `694-768`). `WorkspaceLayout` contains resize helpers (`rust/crates/ui-prelude/src/workspace_layout.rs:128-180`) but the shell entrypoint does not use that type. No `DragHandle`/`resize_sidebar(`/col-resize/mouse-move integration markers exist in `rust/apps/dsh-gpui/src/main.rs` (`window-shell-scan.json`, `target.no_integrated_panel_resize`).

**Status:** partial for responsive window-resize reaction; gap for user resizing of shell panels and exact oracle layout behavior.

### Zoom / font scaling

**Verified oracle:** the desktop product zoom equivalent is **not** Chromium window zoom. Fixed primary+Equal / primary+Shift+Equal and primary+Minus shortcuts step text, code, and terminal font sizes together by 1px, clamped per role and persisted in one settings mutation; repeat, composition, default-prevented input, and terminal regions are ignored (`packages/client/ui-theme/README.md:36`; implementation `packages/client/ui-theme/src/client/index.ts:283-303`, `557-587`; ranges `packages/client/ui-theme/src/theme-settings.ts:23-61`). Text range/default is 10-22/14, code 10-16/11, terminal 10-20/13.

**Verified target:** typography has content and code sizes with content clamp 10-22 and defaults 14/11 (`rust/crates/ui-prelude/src/theme.rs:294-347`). It has no terminal font-size member there, and the shell keybinding list contains sidebar/new/tab/escape/cmd-q only (`rust/apps/dsh-gpui/src/main.rs:873-880`). The scan found no font-zoom shortcut markers (`window-shell-scan.json`, `target.no_font_zoom_shortcuts`).

**Status:** gap for the user-visible shortcut, terminal role, durable settings mutation, and input filtering.

### Welcome window

**Verified oracle:** sign-in welcome is a separate fixed-size 600x700 content-sized centered window, not resizable/maximizable/fullscreenable. macOS uses hidden titlebar, traffic lights `(21,21)`, menu vibrancy, active visual effects, transparent background; Windows uses hidden titlebar, transparent 42px caption overlay and acrylic; Linux uses opaque white/default chrome (`apps/desktop/src/welcome-window.ts:16-48`). It denies window opening/navigation and shows only after load (`apps/desktop/src/welcome-window.ts:116-130`).

**Verified target:** current shell construction opens the main window (`rust/apps/dsh-gpui/src/main.rs:824-833`). A settings-account implementation unit has onboarding/welcome as an in-window overlay with macOS drag coverage (`rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs:55-60`, `264-294`), but that is not evidence of parity with the oracle's separate fixed-size window.

**Status:** divergence or gap; source does not say whether the architecture change is intentional.

### Persistence

**Verified:** neither scanned tree contains exact durable window-geometry markers (`window-shell-scan.json`, `oracle.no_window_geometry_persistence`, `target.no_window_geometry_persistence`). Therefore this extraction does **not** establish a requirement to persist main-window position/size.

**Verified oracle:** layout preferences are transient; closing sidebar forgets drag width while right-panel width survives close only in memory (`packages/client/ui-layout/src/client/stores.ts:12-15`, `69-76`). Font sizes are durable settings (`packages/client/ui-theme/src/client/index.ts:320-342`). Windows background-close acknowledgement is durable (`apps/desktop/src/background-notice.ts:8-15`, `41-52`).

**Target:** `HarnessShell` layout state is in-memory (`rust/apps/dsh-gpui/src/main.rs:41-77`). Typography has setters but no settings-backend mutation evidence in the shell (`rust/crates/ui-prelude/src/theme.rs:294-347`). Windows background acknowledgement is absent with the tray lifecycle.

## Highest-risk implementation/validation list

1. **Close/hide/quit lifecycle:** target lacks close-to-background, quit confirmation, and Windows tray; default GPUI close behavior is unknown.
2. **Windows shell:** caption menus, palette sync, tray, and Windows single-instance support are missing; only caption control hit areas exist.
3. **macOS vibrancy edge cases:** basic material intent exists, but minimized/hidden behavior and inactive visual-effect parity are unimplemented/unvalidated.
4. **Fullscreen lifecycle:** layout constants match, but render invalidation and shell-driven exit/update flows are unvalidated/missing.
5. **Zoom equivalent:** fixed durable font-size shortcuts are absent despite matching foundational text/code sizes.
6. **Welcome architecture:** target currently shows only in-window onboarding evidence, not the oracle's separate fixed-size welcome window.
7. **Drag hit testing:** row-level drag intent matches, but control/overlay subtraction requires native runtime validation.

## Validation limits

`validate_window_shell.py` is a literal source-marker scanner. A missing token can mean a different spelling or a missing feature; a present token does not prove runtime behavior. Use it to prevent citation drift, then perform manual runtime validation on a non-contended machine for compositing, native controls, drag hit-testing, fullscreen transitions, activation, and close/quit behavior.
