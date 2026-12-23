# NEON Concrete Wiring Blueprint: 100% DSH Market Plugin Parity at Native Speed

This document specifies the exact crate, file, schema, and data-flow wiring to achieve **100% rendering parity with the Oracle web client** across all 29,657 plugins indexed on `dsh-plugin.org`, while keeping `dsh-native` frame-1 startup native-fast and O(1) with respect to installed plugin count.

Grounded in the full 29,657-repo code-level scan (`MARKET-SCAN-REPORT.md` and `market-scan-aggregate.json`: **29,454** cloned & inspected, **99.96%** of all 587,862 catalog stars, **203** dead/private).

---

## 1. Root-Cause Analysis: Why Current `dsh-native` Renders Almost Nothing

In `apps/web/src/gpui-bridge.ts` and `rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs`:

1. `plugin-runtime.html` (`apps/web/src/gpui-bridge.ts`) **already boots the complete Oracle web client** (`mountClient(ctx, host)`), but mounts `#dsh-plugin-host` offscreen:
   ```css
   position: fixed; left: -10000px; top: 0; width: 1280px; height: 800px;
   overflow: hidden; visibility: hidden; opacity: 0;
   ```
2. `plugin_bridge_native.rs` keeps that `RUNTIME` `WKWebView` hidden unless a `settings.section` is opened, and spawns **separate** `SURFACE_PAGE` (`?standaloneSurface=1`) `WKWebView`s for only the mapped slots in `MAPPED_SLOTS`.
3. Consequently, every plugin that:
   - appends floating overlays, Chinese glyph clusters, bottom-edge vegetation, animated mascots, or rotating status text to `document.body`/`document.head` (**13,707 / 29,454 repos**),
   - injects global or host-targeting `<style>` tags (**13,660 / 29,454 repos**),
   - uses `MutationObserver` (**4,140 repos**) or `querySelector` (**9,767 repos**) against host anchors (`[data-composer-card]`, `[data-conversation-scroll]`, `[data-slot="sidebar"]`, `[data-shell-overlay]`), or
   - registers any of the **107 unhosted slots**
   is executing inside a hidden offscreen WebView that is never composited over the GPUI window.

---

## 2. Architecture Verdict: Full-Client Embed vs Per-Slot WebViews vs Shared Window-Sized Transparent Overlay (+ Optional Underlay)

| Option | Parity | Frame-1 Speed & Idle Memory | Verdict |
|---|---|---|---|
| **Full-client embed replacing GPUI** | 100% | Regresses to WebKit/Electron startup, scrolling, text selection, and RAM | **Rejected** — defeats the purpose of GPUI |
| **Per-slot `SURFACE_PAGE` `WKWebView`s** | Broken for `document.body` portals, cross-slot DOM, and global CSS | O(N) WebContent processes & memory blowup | **Rejected** — remove `SURFACES` multi-WebView map |
| **Reconciler-first (`dsh-client-plugin-tree`)** | Covers only **6.35% star-weighted** (Bucket C: 6,047 repos / 20.5% raw) | Fastest for Bucket C, 0% coverage for Bucket D (**71.2% star-weighted**) | **Deferred to Phase 2 optimization** |
| **Native GPUI shell + ONE window-sized transparent shared `WKWebView` overlay (+ optional underlay)** | **100% by construction** | Native GPUI Frame 1 (~150–250 ms), 0 WebViews when no Tier 2 plugin enabled, 1 WebContent process regardless of slot count | **Selected** |

### Why One Shared Window-Sized Transparent `WKWebView` Guarantees 100% Parity
- All **29,657** plugins run inside a single Cordis/React runtime in one `WKWebView` pinned 1:1 to the GPUI window bounds (`opaque = false`, `drawsBackground = false`).
- Every `document.body.append` overlay, floating text, Chinese glyph cluster, bottom-edge decoration, mascot, canvas/WebGL/Live2D widget, custom modal, and all **130 slots** render at their exact viewport coordinates with zero per-plugin hand-built bridges.
- `dsh-client-plugin-tree` (JSC) remains a clean Phase 2 promoter for Bucket C (6,047 clean slot React plugins) once 100% parity is live.

---

## 3. Bridging Native GPUI Shell Surfaces with Host-DOM Hacks

Native GPUI shell surfaces (`sidebar`, `rightbar`, `header`, `conversation`, `composer`, `shell.bottom`) stay **native GPUI**. They do **not** move into the WebView.

From the 29.6K scan, host-DOM hacks target a small, stable set of anchors:
- `#root`, `#app`, `[data-dsh-frame]`
- `[data-slot="sidebar"]`, `[data-sidebar-right-panel]`, `[data-shell-overlay]`
- `[data-composer-card]`, `[data-composer-seat]`, `[data-composer-input]`, `[data-slot="conversation.composer.dock"]`, `[data-slot="conversation.composer.bar"]`
- `[data-conversation-scroll]`, `[data-conversation-session]`, `[data-conversation-tabs]`, `[data-chat-flow]`, `[data-chat-anchor-key]`
- `style[data-plugin-css=...]` and `:root` CSS variables

### 3.1 GPUI -> WebView: Geometry-Synced Shadow Skeleton
1. In `apps/web/src/gpui-bridge.ts`, move `#dsh-plugin-host` from `left:-10000px; visibility:hidden` to:
   ```css
   position: fixed; inset: 0; width: 100vw; height: 100vh;
   pointer-events: none; background: transparent; overflow: hidden;
   ```
2. Add a `.dsh-native-host-ghost` stylesheet that hides **only** Oracle's own built-in chrome visuals (`color: transparent; background: transparent; border-color: transparent; box-shadow: none`) while keeping **all third-party slot children and `document.body` plugin nodes `visibility: visible; pointer-events: auto`**.
3. On GPUI layout changes (diffed; zero work when idle), `shell.rs`, `sidebar_view.rs`, `composer.rs`, `chat.rs`, and `panels.rs` emit the live `Bounds<Pixels>` of the ~12 canonical shell regions + reserved slot rects into `plugin_bridge_native::sync_layout_rects(...)`.
4. `gpui-bridge.ts` applies those exact pixel rects to the matching `[data-slot=...]`, `[data-composer-card]`, `[data-conversation-scroll]`, `[data-sidebar-right-panel]` nodes inside `#dsh-plugin-host`.
   - Result: any plugin calling `document.querySelector('[data-slot="conversation.composer.bar"]')` or `getBoundingClientRect()` (e.g., `dsh-status-rotator`) measures the **exact live pixel rect** of GPUI's native composer, and any DOM element it injects lands at the exact pixel coordinate over GPUI.

### 3.2 WebView -> GPUI: Push Hit-Test Regions + `:root` CSS-Token Mirror
- **Hit-test passthrough (`webkit.rs` + `plugin_bridge_native.rs`):**
  - Replace the 250 ms `evaluateJavaScript` polling loop with a push `WKScriptMessageHandler` (`window.webkit.messageHandlers.dshBridge.postMessage(...)`).
  - A `ResizeObserver` + `MutationObserver` in `gpui-bridge.ts` computes the union of visible interactive (`pointer-events: auto`) plugin bounding rects and pushes them to native whenever they change.
  - Override macOS `WKWebView` `hitTest:` to accept events **only** inside those active plugin rects; all other clicks, hovers, drags, and wheel scrolls fall straight through to GPUI with 0 ms latency.
- **CSS-Token Mirror (`plugin_theme.js` / `plugin_theme_native.rs` + `gpui-bridge.ts` -> `dsh-ui-prelude` `Theme`):**
  - Observe `:root` computed CSS variables (`--dsh-*`, `--bg-*`, `--fg-*`, `--accent-*`, `--font-*`, `--radius-*`) and `<style>` mutations in `document.head`, pushing diffs over `WKScriptMessageHandler` into GPUI's `Theme` so native chrome immediately reflects plugin themes (`dsh-claude-style`, `dsh-liang-skin`, `dsh-wallpaper-engine` `theme-follow.js`).

### 3.3 Underlay Scheme (Wallpapers, WebGL, Video Backdrops)
- Only when the install-time index reports `summary.has_any_tier2_underlay == true` (e.g. `dsh-wallpaper-engine`, `webwallgl`, `<video>` backdrop):
  - Mount a second transparent `WKWebView` (`UNDERLAY_VIEW`) **behind** GPUI's `CAMetalLayer` in the window's `NSView` hierarchy (non-interactive, `hitTest:` always returns `nil`).
  - Set GPUI's root window background alpha `< 1.0` (driven by the plugin's glass-opacity CSS variable) so the WebGL/video wallpaper composites cleanly behind GPUI's native sidebar, chat, and composer.
  - When no underlay plugin is enabled, **0 underlay WebViews are created**.

---

## 4. Exact Bootstrap Sequence (Native Frame 1 + Zero Layout Shift)

```
t = 0 ms (bootstrap.rs: run_native_bootstrapped + dsh/src/desktop.rs)
  ├─ Open GPUI window immediately (Hero::new_before_host)
  ├─ Synchronously read ~/.dsh/profiles/<profile>/plugin-tier-index.json (<1 ms)
  │    ├─ Apply Tier 0 tokens/fonts to dsh-ui-prelude Theme
  │    └─ Pre-reserve slot width/height from last_measured_rects (prevents layout shift)
  └─ Rust Host starts SQLite/session fast path (NO Node worker yet unless boot_node_eagerly)

t = Frame 1 (~150–250 ms: shell.live / content.live)
  ├─ GPUI paints native sidebar + conversation + composer; composer gets focus
  └─ WKWebView never steals first-responder focus at launch

t = Frame 1 + 1 tick (post-first-paint hook in app/shell.rs)
  ├─ If !has_any_tier2_overlay && !has_any_tier2_underlay -> DONE (0 WebViews, 0 MiB WebKit)
  └─ Else:
       ├─ Create single shared OVERLAY_VIEW (+ optional UNDERLAY_VIEW) with
       │  WKWebsiteDataStore.default() (persistent HTTP + JS bytecode cache)
       ├─ Load /gpui/plugin-runtime.html
       ├─ Push current GPUI layout rects + active session ID via WKScriptMessageHandler
       └─ gpui-bridge.ts boots plugins, aligns #dsh-plugin-host, pushes hit-test rects +
          :root CSS tokens, and fades overlay opacity 0 -> 1 (80 ms, zero layout shift)

On demand (Lazy Node Wake-Up in host/webserver + host/desktop_runtime)
  └─ First HTTP request matching summary.eager_route_prefixes / plugin route_prefixes
     (e.g. /wallpaper-engine/*, /api/*, /dsh-whale/*) OR first agent turn/tool/model call
     spawns Node Cordis worker (with NODE_COMPILE_CACHE + stable worker path) and proxies.
```

---

## 5. Install-Time Classifier: Schema, Location & Consumers

- **Producer:** `rust/crates/host/plugin-inventory/src/lib.rs` (invoked on `dsh plugin add/remove/enable/disable`, and lazily rebuilt on Host boot if `cordis.patch.yml` mtime > index mtime).
- **Location:** `~/.dsh/profiles/<profile>/plugin-tier-index.json` (written atomically via temp file + rename).
- **Schema (v1):**

```json
{
  "schema_version": 1,
  "generated_at": "2026-12-07T08:00:00Z",
  "cordis_lock_hash": "sha256:...",
  "plugins": {
    "elysia395/dsh-wallpaper-engine": {
      "enabled": true,
      "tier": "tier2_web",
      "bucket": "D",
      "layer": "underlay+overlay",
      "client_immediately": true,
      "needs_node_at_boot": true,
      "slots": ["shell.overlay", "settings.section"],
      "route_prefixes": ["/wallpaper-engine"],
      "dom_anchors": ["[data-sidebar-right-panel]", "[data-shell-overlay]"],
      "tier0_tokens": {
        "css_vars": {},
        "fonts": []
      },
      "last_measured_rects": {
        "conversation.input.right": [28, 28]
      }
    }
  },
  "summary": {
    "has_any_tier2_overlay": true,
    "has_any_tier2_underlay": true,
    "boot_node_eagerly": true,
    "eager_route_prefixes": ["/wallpaper-engine"]
  }
}
```

### Tier Consumption at Launch
1. **Tier 0 (`rust/apps/dsh-gpui-web/src/app.rs` + `rust/crates/ui-prelude/src/theme.rs`):** Reads `tier0_tokens` synchronously before Frame 1.
2. **Tier 1 (`rust/crates/client/plugin-tree`, Phase 2):** Evaluates `tier == "tier1_jsc"` (Bucket C) on the background JSC thread before Frame 1.
3. **Tier 2 (`rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs`):** Reads `summary.has_any_tier2_overlay`, `summary.has_any_tier2_underlay`, and `last_measured_rects` to reserve Frame-1 slot rects and decide whether to mount 0, 1, or 2 shared `WKWebView`s post-Frame-1.
4. **Host / Node (`rust/crates/host/src/desktop_runtime.rs` + `rust/crates/host/webserver/src/lib.rs`):** Reads `summary.boot_node_eagerly` and per-plugin `route_prefixes` to keep Node off startup when false and lazy-wake Node on first matching HTTP route or agent turn.

---

## 6. Per-Crate & Per-File Change Map (Build Order)

1. **`rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs`**
   - Switch from `nonPersistentDataStore` to persistent `WKWebsiteDataStore.default()`.
   - Add `WKScriptMessageHandler` push channel (`dshBridge`) to replace 250 ms polling.
   - Add `opaque = false` / `drawsBackground = false`, live hit-test passthrough rect list in `hitTest:`, and `LayerOrder::{Overlay, Underlay}` z-order placement.
2. **`apps/web/src/gpui-bridge.ts` & `apps/web/src/gpui-bridge-surfaces.ts`**
   - Move `#dsh-plugin-host` from `left:-10000px` to `position:fixed; inset:0` with `.dsh-native-host-ghost` hiding only built-in Oracle chrome while leaving all plugin slot children and `document.body` nodes visible.
   - Add `syncLayoutRects(rects)` applying GPUI bounds to canonical `[data-*]` anchors.
   - Add `ResizeObserver`/`MutationObserver` pushing interactive hit-test rects and `:root` CSS-token diffs to `window.webkit.messageHandlers.dshBridge`.
   - Remove standalone `?standaloneSurface=1` per-slot WebView path.
3. **`rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs` (unifying with `index_overlay_native.rs` & `plugin_theme_native.rs`)**
   - Replace `SURFACES: HashMap<String, SurfaceEntry>` multi-WebView map with a single `OVERLAY_VIEW` (+ optional `UNDERLAY_VIEW`).
   - Expose `sync_layout_rects(...)`, consume pushed hit-test rects + `:root` CSS tokens, and persist `last_measured_rects` back to `plugin-tier-index.json` on change.
   - This also removes the `HANDLERS` leak on surface expiration and the clipped-surface `last_painted` visibility bug.
4. **`rust/apps/dsh-gpui-web/src/app/{shell.rs, sidebar_view.rs, composer.rs, chat.rs, panels.rs}`**
   - Emit canonical shell region bounds (`sidebar`, `rightbar`, `header`, `conversation.scroll`, `composer.card`, `composer.input`, `composer.bar`, `shell.bottom`) on layout change into `plugin_bridge_native::sync_layout_rects`.
   - Trigger shared `WKWebView` creation on the post-first-paint tick (never before Frame 1).
5. **`rust/crates/host/plugin-inventory/src/lib.rs` + `rust/crates/host/src/desktop_runtime.rs` + `rust/crates/host/webserver/src/lib.rs` + `rust/crates/cordis/src/js_bridge/node_worker.rs`**
   - Generate `~/.dsh/profiles/<profile>/plugin-tier-index.json` at install/enable/disable time.
   - Gate eager Node boot on `summary.boot_node_eagerly`.
   - Register plugin `route_prefixes` in the Rust HTTP router to lazy-wake Node on first matching request (using `NODE_COMPILE_CACHE` + stable worker path).
