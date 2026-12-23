# Forensic Plugin Dossier & Oracle Runtime Contract

Line-by-line forensic code audit of the top 11 market plugins (`elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `nwflower/dsh-claude-style`, `meteornox/deepseek-balance-whale-widget`, `vlln/whale-girl`, `michengai/dsh-codex-ui`, `kingofsoysauce/dsh-liang-skin`, `dshplugin/dsh-plugin-hub`, `roland0511/dsh-marktext`, `omdsh-dev/dsh-genui`, and `tasihi89/dsh-talk-map`) paired with the exact Oracle runtime contract extracted from `packages/host/webserver`, `packages/client/web`, `packages/client/ui-theme`, `packages/client/ui-primitives`, `packages/client/ui-shortcuts`, and `packages/client/ui-renderer`. Every failure mechanism below is verified directly against the plugin's actual source and our current native GPUI + `OVERLAY_VIEW` code.

---

## Part 1: Per-Plugin Forensic Dossiers (Top 11 Market Plugins)

### 1. `elysia395/dsh-wallpaper-engine` (8,930 stars | 386 files, 162,320 LOC)

- **Manifest & Boot:** `dsh-plugin-wallpaper-engine` (`has_client: true`, `client_immediately: true`, 9 `cordis.patch.yml` rows, heavy deps: `webwallgl`, `x11`).
- **Slots Mounted / Targeted:** `conversation.chat.node`, `conversation.view`, `main.conversation`, `main.content`, `plugins.bundle.config`, `settings.general.item`, `settings.section`, `sidebar.right.pane.tab`, `conversation.input.model`, `conversation.session.header.corner`, `tool.call.toolview`.
- **Services Invoked:** `ctx.slots`, `ctx.theme`, `ctx.webServer.register` (11 HTTP/asset routes), `ctx.wallpaperEngineHost`.
- **CSS & Tokens Written (217 vars):** Injects both `<style data-plugin-css=...>` and `<link rel="stylesheet">`. Writes `--ds-ease-in-out`, `--ds-transition-duration-slow`, `--dsh-content-font-size`, `--dsh-dockkit-dock-layer`, `--dsh-ssh-terminal-font`, `--dsl-code-block-*`, and `--dsw-*` translucency overrides.
- **DOM & Events:** `createElement` (1,630), `querySelector` (796), `localStorage` (305), `appendChild` (209), `getBoundingClientRect` (203), `requestAnimationFrame` (154), `MutationObserver` (64), `ResizeObserver` (39), `createPortal` (23), WebGL/video canvas + `dragover`/`drop`/`pointer*`/`wheel`/`visibilitychange`. Targets `[data-sidebar-right-panel][data-sidebar-right-open]`, `[data-slot="conversation.view"]`, `.we-rope`, `button[data-we-qp-entry]`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **No `UNDERLAY_VIEW`:** Video/WebGL animated wallpapers cannot render *behind* GPUI's `CAMetalLayer`; `plugin_theme_native.rs:64-95` only decodes static same-origin `/path` PNG/JPEG/WebP <= 8 MiB.
  2. **`<link>` & Non-Color Tokens Dropped:** `plugin_theme.js:28` skips `<link rel="stylesheet">` and `plugin_theme_native.rs` drops all motion, font, code-block, and translucency tokens.
  3. **Unhosted Slots & Missing Live Geometry:** `settings.general.item`, `conversation.chat.node`, `main.conversation`, and `tool.call.toolview` are unhosted; `querySelector('[data-sidebar-right-panel][data-sidebar-right-open]')` and `getBoundingClientRect()` read hidden Oracle DOM rects, not GPUI's real window geometry.

### 2. `omdsh-dev/dsh-better-sidebar` (5,433 stars | 812 files, 256,451 LOC)

- **Slots Mounted / Targeted:** `sidebar.right.pane.tab`, `sidebar.right.tab.guide`, `settings.section`, `settings.section.icon`, `shell.overlay`, `conversation.session.header.utilities`, `conversation.input.left`, `conversation.input.model`, `conversation.input.permission`, `conversation.composer.bar`, `conversation.content`, `main.conversation`.
- **Services Invoked:** `ctx.connection`, `ctx.locale`, `ctx.modules`, `ctx.remote`, `ctx.remote.session`, `ctx.sessions` (`list`, `get`), `ctx.slots`, `ctx.tools`, `ctx.webServer`, `ctx.sidebarRight`, `ctx.betterSidebar`.
- **CSS & Tokens Written (38 vars):** `<style>` + `<link>` writing `--ds-sidebar-*` layout, accent, gutter, radius, and icon size tokens.
- **DOM & Events:** `querySelector` (2,080), `createElement` (1,210), `getBoundingClientRect` (135), `localStorage` (105), `IntersectionObserver` (92), `WebSocket` (65), `ResizeObserver` (52), `requestAnimationFrame` (49), `createPortal` (18), `dragstart`/`drop`/`contextmenu`/`keydown`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Slim Runtime Strips First-Party Tiles (`004434454`):** Omitting first-party leaves from `apps/web/src/gpui-bridge.ts:372-496` removes Better Sidebar's `New terminal` and `Browser` tiles.
  2. **Dead State-2 Tile Clicks (`90934c8b0`):** Clicking Better Sidebar's `Files` tile calls `ctx.sidebarRight` inside hidden Oracle React state, which has zero WebKit->GPUI command bridge to open GPUI's native Files panel.
  3. **Unhosted Sub-Slots:** `settings.section.icon`, `conversation.composer.bar`, `conversation.content`, `main.conversation` are unhosted.

### 3. `nwflower/dsh-claude-style` (789 stars | 1,108 files, 155,713 LOC)

- **Manifest & Boot:** `dsh-claude-style` (`cordis.patch.yml` inserts `ui-skin-claude-style`); host serves appearance overlays & brand presets (`packages/host/src/appearance-overlays.ts`, `brand.ts`).
- **Slots Mounted / Targeted:** Targets **50+** Oracle surfaces including `sidebar.brand.mark`, `conversation.hero.brand.mark`, `conversation.composer`, `conversation.composer.bar`, `conversation.chat.flow`, `conversation.chat.node`, `conversation.input.*`, `conversation.session.*`, `sidebar.panellist`, `sidebar.session.row.leading`, `sidebar.workspaces`, `sidebar.settings`, `settings.section`, `settings.launcher`, `shell.overlay`, `tool.call.toolview`, `workspace.picker`.
- **Services Invoked:** `ctx.slots`, `ctx.configForms`, `ctx.compaction`, `ctx.logger`, Host HTTP appearance/brand endpoints.
- **CSS & Tokens Written (183 vars):** Injects `<style>` writing `--ds-font-family-code`, `--dsh-ban-*`, `--dsw-*` warm terracotta/cream palette, typography, radii, and composer/sidebar layout vars.
- **DOM & Events:** `querySelector` (1,779), `createElement` (1,502), `getBoundingClientRect` (569), `appendChild` (465), `requestAnimationFrame` (125), `ResizeObserver` (31), `MutationObserver` (26), `pointer*`/`keydown`/`contextmenu`/`webglcontextlost`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Hardcoded Native Branding:** `sidebar.brand.mark` and `conversation.hero.brand.mark` are unhosted; GPUI hardcodes `HomeWhale` (`home_whale.rs`) and the running whale (`chat.rs:4460`).
  2. **Broken Token Cascade & Non-Color Drop:** `plugin_theme.js:28-61` does not diff cascaded `var()` values across all `TOKEN_NAMES` when base/alias vars are redefined, and `plugin_theme_native.rs` drops all 381 non-color CSS vars (fonts, radii, shadows, composer layout).
  3. **Composer Mascot Unanchored:** Targets unhosted `conversation.composer`/`.bar` + `getBoundingClientRect()` with no GPUI->`OVERLAY_VIEW` anchor-rect sync.

### 4. `meteornox/deepseek-balance-whale-widget` (7,554 stars | 7 files, 1,330 LOC)

- **Manifest & Boot:** `dsh-whale-widget` (`main: lib/index.js`, `cordis.patch.yml` inserts Host plugin into Web profile).
- **Slots Mounted:** **ZERO** Cordis slots (`slots: []`).
- **Services Invoked:** Pure `ctx.webServer.register` (5 routes) + `createElement`/`appendChild` widget injection into the Web DOM (`body.append`), plus custom sound effects and draggable/snapping floating bubble in the bottom-right corner.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Slotless `body.append` Blind Spot:** Because the plugin registers zero Cordis slots, `apps/web/src/gpui-bridge-surfaces.ts` never discovers a seat for it unless `OVERLAY_VIEW` exposes a live `body`-level floating layer with pointer hit-testing.
  2. **Drag Across GPUI Occlusion Holes:** `rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs:101-120` checks `in_hole` before `capture_active`, dropping widget drags when crossing GPUI occlusion regions (dock/sidebar).

### 5. `vlln/whale-girl` (422 stars | 55 files, 6,734 LOC)

- **Manifest & Boot:** `whale-girl` (`main: ./lib/index.mjs`, `./client: ./lib/client.js`, client half loaded by `__ModuleLoader__`).
- **Slots Mounted:** `settings.plugin.item` (settings config UI) + floating desktop-pet stage `[data-whale-girl] .pet-stage / .pet-sprite / .pet-hitarea`.
- **Services Invoked:** `ctx.configForms`, `ctx.locale`, `ctx.settingsScope`, `ctx.slots`.
- **DOM & Events:** `<canvas>` 2D (`getContext('2d')`, `requestAnimationFrame`), `WebSocket` (5), `EventSource` (1), `MutationObserver` (2), `querySelector` (14, including `[aria-labelledby="deepseek-onboarding-title"]`), `pointerdown`/`pointermove`/`pointerup`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **`settings.plugin.item` Unhosted:** Settings configuration panel is absent in GPUI (`settings.plugin.item` is not in `MAPPED_SLOTS`; 713 repos / 24,673 stars depend on it).
  2. **Floating Hitbox & Drag Drop:** Dragging `.pet-hitarea` across GPUI occlusion holes drops pointer capture (`webkit.rs:101-120`), and onboarding/window-anchor queries (`[aria-labelledby="deepseek-onboarding-title"]`) see only hidden Oracle DOM.

### 6. `michengai/dsh-codex-ui` (323 stars | 178 files, 49,011 LOC)

- **Manifest & Boot:** `@michengai/dsh-codex-ui` — 5 modular `cordis.patch.yml` plugins (`session-title`, `settings-skin`, `composer`, `sidebar`, `theme`).
- **Slots Mounted / Targeted:** Full-shell skin targeting composer (`[data-composer-input=true]`, `[data-composer-card]`, `[data-composer-dock]`, `[data-slot="conversation.input.attachments"]`), sidebar, settings, and desktop titlebar menu.
- **Services Invoked:** `ctx.sessions`, `ctx.slots`, `ctx.theme`, `ctx.shortcuts`.
- **CSS & Tokens Written (60 vars):** `--dcu-*`, `--dsh-chat-content-width`, `--dsh-chat-user-width`, `--dsh-composer-card-max-width`, `--dsh-composer-height`, `--dsh-composer-side-clearance`, `--dsh-conversation-viewport-height`, plus physical glass/blur styling.
- **DOM & Events:** `querySelector` (715), `createElement` (416), `appendChild` (176), `localStorage` (93), `insertBefore` (76), `getBoundingClientRect` (71), `MutationObserver` (33), `ResizeObserver` (11), `IntersectionObserver` (8), `keydown`/`compositionstart`/`dragstart`/`drop`/`contextmenu`/`selectionchange`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Composer & Layout Vars Ignored:** Native GPUI hardcodes composer/chat widths and heights; none of the 60 `--dsh-composer-*` / `--dsh-chat-*` vars apply.
  2. **DOM-Query Composer History Recall Broken:** Queries `[data-composer-input=true]` and intercepts `keydown` for instant history recall — GPUI's native composer does not expose its input DOM or forward `keydown` to `OVERLAY_VIEW`.

### 7. `kingofsoysauce/dsh-liang-skin` (426 stars | 29 files, 6,074 LOC)

- **Slots Mounted:** `conversation.input.right`, `plugins.bundle.config`, `settings.general.item`, `settings.section`.
- **Services Invoked:** `ctx.locale`, `ctx.modelDirectories.directoryFor`, `ctx.sessions.subagentAddress`, `ctx.slots`, `ctx.webServer.register`.
- **CSS & Tokens Written (79 vars):** `--dsw-alias-bg-*`, `--dsw-alias-border-*`, `--dsh-desktop-frame-height`, `[data-liang-skin="on"]`, `[data-liang-stage="0"]`.
- **DOM & Events:** HTML5 `<canvas>` particle & xianxia portrait overlay (`HTMLCanvasElement`, `getContext('2d')`, `requestAnimationFrame` 16, `webglcontextlost`), queries `[data-composer-card="true"]`, `[data-chat-running]`, `[data-ds-dark-theme]`, `[data-input-mirror="true"]`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **`settings.general.item` Unhosted:** Plugin settings controls in General Settings never mount.
  2. **State-Attribute Mirroring Missing:** GPUI does not mirror live `[data-chat-running]` or `[data-composer-card="true"]` rects into `OVERLAY_VIEW`, so reactive canvas particle/portrait states never animate with native chat execution.

### 8. `dshplugin/dsh-plugin-hub` (587 stars | 140 files, 32,904 LOC)

- **Slots Mounted:** `settings.section` (plugin marketplace browser).
- **Services Invoked:** `ctx.locale`, `ctx.slots`, `ctx.loader.entries` (3 calls to inspect installed plugins).
- **DOM & Events:** `<style data-plugin-css=...>`, `localStorage` (10), `WebSocket` (3), `IntersectionObserver` (2), `click`/`keydown`/`mousedown`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Partial Support — `settings.section` Hosted, `ctx.loader` / Settings Sync Incomplete:** Renders inside GPUI's `settings.section` WebKit seat, but `ctx.loader.entries` reflects the slim/hidden WebKit module table rather than the full native GPUI plugin roster when slim activation (`004434454`) omits entries.

### 9. `roland0511/dsh-marktext` (500 stars | 25 files, 8,003 LOC)

- **Manifest & Boot:** `dsh-marktext` (`cordis.patch.yml` inserts `dsh-marktext`, bundles Muya WYSIWYG Markdown editor).
- **Slots Mounted:** `sidebar.right.pane.tab`.
- **DOM & Events:** `<link>` + `<style>`, `<canvas>` 2D (17), `getBoundingClientRect` (55), `insertBefore` (20), `MutationObserver` (4), `keydown`/`selectionchange`/`beforeunload`.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **No `documentPreviews` Bridge:** Opening a `.md` file from GPUI's native Files panel opens GPUI's native Markdown viewer instead of routing to `dsh-marktext`'s `sidebar.right.pane.tab` editor, because GPUI does not consult `ctx.documentPreviews` or `ctx.sidebarRightTabs` for file-open dispatch.

### 10. `omdsh-dev/dsh-genui` (1,110 stars | 425 files, 91,458 LOC)

- **Slots Mounted:** `tool.call.toolview`, `conversation.input.dock`.
- **Services Invoked:** `ctx.agentDefaultModel`, `ctx.agentLoop`, `ctx.llm`, `ctx.sessions`, `ctx.slots`, `ctx.systemPrompt.assemble` (6), `ctx.waterfall` (7), `ctx.tool`, `ctx.command`.
- **CSS & Tokens Written (101 vars):** `<style>` + `<link>` writing `--dsh-content-font-size`, `--dsl-callout-wash`, `--dsl-card-wash`, `--dsl-g-*`.
- **DOM & Events:** `querySelector` (1,281), `appendChild` (217), `localStorage` (77), `getBoundingClientRect` (77), `MutationObserver` (15), `ResizeObserver` (15), `WebSocket` (6), `securitypolicyviolation` listener.
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **`tool.call.toolview` Unhosted (CRITICAL):** GenUI's entire interactive generative-UI payload renders inside `tool.call.toolview` inside the transcript — GPUI renders a generic native tool card and never mounts `tool.call.toolview`.

### 11. `tasihi89/dsh-talk-map` (105 stars | 35 files, 21,202 LOC)

- **Slots Mounted:** `shell.overlay`, `sidebar.footer.action`.
- **Services Invoked:** `ctx.connection`, `ctx.sessions`, `ctx.slots`, `ctx.workspaces`, `ctx.webServer`, `ctx.compaction`, `ctx.storage`, `ctx.agentDefaultModel`.
- **DOM & Events:** ReactFlow interactive graph inside `shell.overlay` (`EventSource` 5, `ResizeObserver` 5, `MutationObserver` 4, `wheel`/`pointer*`/`touch*`/`contextmenu`/`keydown`).
- **Exact Failure Mechanisms in Native GPUI Today:**
  1. **Host Projection + Drag/Navigation Gaps:** `ctx.compaction` is unbound in native Host (`MARKET-TOP10-MATRIX.md:271-287`), dragging graph nodes across GPUI occlusion holes hits `webkit.rs:101-120`, and clicking a node to jump to a session/message calls `ctx.uiSession` / `ctx.uiConversation` with no WebKit->GPUI navigation bridge.

---

## Part 2: The Oracle Runtime Contract (File:Line Guarantees vs Native GPUI)

Plugins do not only depend on individual slots — they depend on **seven runtime guarantees** that Oracle's Host and Web client enforce by construction. Replicating surfaces without replicating these guarantees still breaks plugins.

| # | Contract Domain | Oracle Guarantee (`file:line` Evidence) | Native GPUI + `OVERLAY_VIEW` Today | Required Fix |
|---|---|---|---|---|
| 1 | **Boot & Injection Execution Order** | `packages/host/webserver/src/index.ts:868` runs `renderIndexInjections` (`packages/host/webserver/src/injections.ts:47-75`: `global` -> `script`/`script-src` -> `script-preload` -> `style` -> `html` in table order) **first**, then `tapIndex` transforms (`index.ts:599, 868`), then resolves `globalThis.__DSH_BOOT_READY__`. `packages/client/web/src/boot.ts:59-90` awaits `__DSH_BOOT_READY__.promise`, constructs `window.__ModuleLoader__.create({ boot: __DSH_BOOT__ })`, prefetches the `immediately` tier (`boot.ts:83-87`), runs `bootClient` (`boot-client.ts:50-61`: `ctx.plugin(Loader)` -> `loader.create` per row -> `loader.await()` -> activation audit), and **only then** mounts the UI renderer (`mountClient`). | **VIOLATED:** `dsh-native` paints GPUI Frame 1 immediately (good for startup), then defers WebKit/Node activation behind `BOOTSTRAP_READY` / `desktop/activate`; `004434454` slim activation omits first-party leaves so `loader.entries` and slot rosters diverge from Oracle's full manifest. | Preserve instant GPUI Frame 1, **but** once `OVERLAY_VIEW` boots, run the exact `__DSH_BOOT_READY__` -> `renderIndexInjections` -> `tapIndex` -> full manifest `bootClient` sequence (never stripping composed leaves that plugins depend on). |
| 2 | **CSP, Origin & Browser Primitives** | Oracle serves plugins from the same `http://127.0.0.1:<port>` origin with no restrictive CSP blocking inline `<style>`, `<script>`, `blob:`, `data:`, `WebSocket`, `EventSource`, `localStorage`, `indexedDB`, `<canvas>`, WebGL, `<video>`, or `<audio>` (`packages/host/webserver/src/index.ts`). | **PARTIAL:** `OVERLAY_VIEW` loads `/gpui/plugin-runtime.html` on the same Host origin (fixed in `85b58826e`), so `localStorage`/WS/WebGL/Audio work inside `WKWebView`, **but** `plugin_theme_native.rs:64-95` rejects `data:`/`blob:`/gradient wallpapers and external font/image URLs. | Keep same-origin `WKWebView` permissive parity; extend native Tier-0 wallpaper/font loader to accept `data:`/`blob:`/CSS gradients or hand off to `UNDERLAY_VIEW`. |
| 3 | **Theme & CSS Cascade Order** | `packages/client/ui-theme/src/client/styles.ts:1-42` compiles base `--dsw-*` stylesheets into module resources and sets `--dsh-hairline-width` on `document.documentElement`; `ui-theme/src/client/index.ts:72-81` sets `body[data-ds-dark-theme]` from theme semantics and applies alias overrides as inline vars on the root. Plugin `<style data-plugin-css=...>` and `<link rel="stylesheet">` tags appended later in `<head>` cascade **after** base tokens and inherit full CSS `var()` resolution. | **VIOLATED:** `plugin_theme.js:26-31` skips `<link>` and `adoptedStyleSheets`, samples only tokens explicitly matched on rule selectors (breaking `var()` cascade re-evaluation), and `plugin_theme_native.rs` applies only 238 color tokens while discarding all 381 typography, radius, shadow, Shiki, terminal, motion, and layout vars. | Replace rule-walking in `plugin_theme.js` with full computed-style diff across all `TOKEN_NAMES` + `<link>`/`adoptedStyleSheets` support + non-color token forwarding (fonts, radii, shadows, Shiki, terminal, motion). |
| 4 | **Z-Index & Stacking Layers** | Oracle defines explicit stacking layers: base app -> right-sidebar dock (`--dsh-dockkit-dock-layer: 10` / `40`) -> floating dock (`--dsh-dockkit-float-layer: 60`) (`SidebarRight.module.css`) -> portaled `shell.overlay` / `Modal` (`[role="dialog"][aria-modal="true"]`) -> menu popups (`[data-menu-popup], [role="menu"]`). | **VIOLATED:** Native has only 2 layers (GPUI `CAMetalLayer` below, `OVERLAY_VIEW` above) — **no** `UNDERLAY_VIEW` below GPUI for animated/WebGL wallpapers, and `gpui-bridge.ts:526` hides `[role="dialog"][aria-modal="true"]` with `display: none !important`. | Add `UNDERLAY_VIEW` behind GPUI for Tier-2 wallpapers; stop blanket-hiding plugin modals in `gpui-bridge.ts:526` and honor modal stacking over GPUI. |
| 5 | **Focus & Modal Ownership** | `packages/client/ui-primitives/src/useModalLayer.ts:11-95` maintains a per-document modal stack (`layers` WeakMap): only the foreground modal owns `Escape` and `Tab` focus trapping (`keydown` at lines 73-95), `isBehindModal` yields background controls (lines 31-35), and focus restores to the invoking control on close (`focusWithoutRing`, lines 58-61). | **VIOLATED:** GPUI and `WKWebView` have independent first-responder/focus trees; opening a plugin modal in `OVERLAY_VIEW` does not trap `Escape`/`Tab` from GPUI, and closing it does not restore GPUI composer focus. | Bridge `useModalLayer` push/pop over `dshBridge` so GPUI yields `Escape`/`Tab` while a plugin modal is open and restores previous GPUI focus on pop. |
| 6 | **Keyboard & Shortcut Ownership** | `packages/client/ui-shortcuts/src/client/index.ts:37-57` routes global and scoped (`page`, `editable`, `terminal`, `settings`, `shortcuts`) shortcuts through `ctx.shortcuts.register` / `registerFixed` with IME composition guards (`observeComposition`). | **VIOLATED:** Zero bridge from `ctx.shortcuts` or `inputTriggers` to GPUI; `OVERLAY_VIEW` only receives `keydown` when `WKWebView` is AppKit first responder. | Mirror `ctx.shortcuts` registrations to GPUI's keymap dispatcher and dispatch matching chords back to `OVERLAY_VIEW`. |
| 7 | **Imperative Client Service Contract** | 16 client services (`layout`, `sidebarRight`, `sidebarRightTabs`, `uiConversation`, `uiSession`, `uiWorkspace`, `contextMenus`, `shortcuts`, `theme`, `locale`, `documentPreviews`, `actionCards`, `fileDrag`, `inputTriggers`, `pluginNavigation`, `accountUi`) guarantee that imperative calls mutate the live visible shell immediately. | **VIOLATED (`0/16` bridged):** Calls mutate hidden Oracle React state inside `OVERLAY_VIEW` that GPUI never observes, causing State-2 interactions (Better Sidebar tiles, MarkText file-open, Talk Map session-jump) to silently no-op. | Bridge the top 6 imperative services (`sidebarRight`, `layout`, `uiSession`, `uiConversation`, `contextMenus`, `documentPreviews`) as GPUI host commands over `dshBridge`. |
