# Master Implementation Plan: Zero-Unsupported 100% Oracle Parity & Decisive Performance Domination

**Role:** Authoritative architecture plan and execution sequence for `claude/inspiring-dirac-t3bb9n`.
**Owner Directive (Absolute):** **Zero unsupported mechanisms, ever.** The red "Unsupported in the native app" diagnostic (commit `804ebd24a`) is **transitional only** and must be deleted once Stage 2 closes every mechanism. Every escape hatch in the 29,657-repo ecosystem (`webserver/index-inject`, `document.body.append`, `querySelector`, `MutationObserver`, selector-targeting CSS, canvas/WebGL/video/iframe, `localStorage`/IndexedDB, WebSockets, custom `webServer` routes) must render identically to the Oracle web client inside `dsh-native` — while **dominating** `opencode-rune` on startup and memory **with plugins loaded**.
**Immutable constraints:** Never edit `packages/client` (oracle reference); no daemon; no cached/stale first-paint content; no force-push; every perf claim backed by canonical benchmark evidence (negative results recorded).

---

## 0. Domination Targets (Must Decisively Beat `opencode-rune` WITH Plugins Loaded)

| Metric | `opencode-rune` bar | Current `claude/inspiring-dirac-t3bb9n` | Domination Target (0 vs 50 plugins) | Margin vs `opencode-rune` |
|---|---:|---:|---:|---|
| `input.ready` warm | 477 ms | ~158 ms | **<= 150 ms** | **3.2x faster** |
| `input.ready` cold | 557 ms | ~613–1264 ms | **<= 280 ms** | **2.0x faster** |
| `shell.live` warm / cold | — | ~228 ms / ~3.1–3.5 s | **<= 180 ms / <= 320 ms** | — |
| `content.live` warm | 502 ms | ~260–295 ms | **<= 220 ms** | **2.3x faster** |
| `content.live` cold | 605 ms | ~3.1–3.5 s | **<= 380 ms** | **1.6x faster** |
| 0-vs-50 plugin startup delta | — | O(N) Node | **<= 3% delta (strict O(1))** | Constant at any plugin count |
| Native GPUI shell idle RAM | — | 78–87 MiB | **<= 45 MiB** | — |
| Rust Host parent idle RAM | — | ~75 MiB | **<= 30 MiB** | — |
| WebKit embed total RAM (Tier 2 active) | — | 368 MiB (+ 6.6 MiB hidden) | **< 120 MiB** (hard cap **< 150 MiB**; **0 MiB** when 0 Tier 2 slots) | — |
| Node worker RAM (idle / active) | — | 200–350 MiB | **0 MiB idle** (lazy + teardown) / **<= 110 MiB active** (`--max-semi-space-size=4`) | — |
| **Total app + Host + Embed RSS (with plugins)** | **300–430 MiB** | **~500–800+ MiB** | **<= 195 MiB idle (Tier 2 on) / <= 75 MiB (Tier 0/1 only) / <= 260 MiB active turn** | **1.6x–4x leaner** |
| Market UI parity (29,657 repos) | N/A | Whale + composer-expand only | **100% Oracle-identical, 0 unsupported mechanisms** | Complete |

### Per-Launch-Mark Time Budget (Cold Launch, 50 Plugins Installed)
| Phase | Budget | Owner |
|---|---:|---|
| Process spawn + dyld + GPUI Metal window + `plugin-tier-index.json` read (`<1 ms`) + Tier 0 theme apply | **<= 120 ms** | `dsh-native` (`bootstrap.rs`) |
| `input.ready` (native composer focused, slot rects pre-reserved from `last_measured_rects`) | **<= 280 ms** | `dsh-gpui-web` (`app/shell.rs`, `composer.rs`) |
| `shell.live` (Rust Host SQLite `session/list` fast path, zero Node) | **<= 320 ms** | `dsh-host` (`startup_surface.rs`) |
| `content.live` (Rust Host first-page `session/events` durable read, zero Node) | **<= 380 ms** | `dsh-host` + `dsh-gpui-web` (`chat.rs`) |
| Tier 1 JSC eval (40 plugins / 120 clean slots on background `JSContext` thread) | **<= 15 ms** (parallel, lands Frame 1–2) | `dsh-client-plugin-tree` |
| Tier 2 shared `OVERLAY_VIEW` bring-up (post-Frame-1, persistent `WKWebsiteDataStore` bytecode cache) | **<= 180 ms** after Frame 1 (non-blocking, fades in with 0 layout shift) | `plugin_bridge_native.rs` + `webkit.rs` |
| Lazy Node Cordis wake-up (first turn or first plugin HTTP route hit; V8 snapshot + `NODE_COMPILE_CACHE`) | **<= 150 ms** on demand (never on launch path) | `node_worker.rs` + `host/webserver` |

---

## 1. Zero-Unsupported Endgame Matrix (Every Escape Hatch -> Oracle-Identical Support)

Every mechanism found in the 29,657-repo scan (`29,454` ok, `99.96%` of stars) has an exact bridge mechanism and an Oracle visual/functional parity verification test. Once Stage 2 passes Gate 2, **delete the "Unsupported in native app" badge and warning in `plugins_page.rs` / `plugin_mechanisms.rs`** (keeping only genuine OS mismatches such as Win32-only native binaries).

| Escape Hatch Family | 29.6K Scan Prevalence | Exact Bridge Mechanism | Oracle-Identical Verification |
|---|---:|---|---|
| **`webserver/index-inject` & `tapIndex`** (boot HTML/script/style injection; e.g. `dsh-whale-widget-bowl`, `dsh-boot-animation`) | Structured + raw HTML hooks | Host (`desktop_plugin_overlay.rs` + `host/webserver`) applies all `index-inject` and `tapIndex` transforms directly onto the single shared `OVERLAY_VIEW` HTML response (`/gpui/plugin-runtime.html`). **No separate `index_overlay_native.rs` WebView.** | `dsh-whale-widget-bowl` + `dsh-boot-animation` render pixel-for-pixel vs Oracle, with interactive hit-testing and composer awareness. |
| **`document.body` / `document.head` append** (floating quotes, Chinese glyph clusters, bottom-edge vegetation, mascots, modals) | **13,707 repos (46.5%)** | Single window-sized transparent `OVERLAY_VIEW` (`opaque = false`, `drawsBackground = false`) pinned 1:1 to GPUI window bounds. All `document.body` plugin nodes are `visibility:visible; pointer-events:auto`. | Screenshot diff against Oracle confirms floating text, glyph clusters, bottom-edge grass, and mascots render at identical viewport coordinates. |
| **`querySelector` / `querySelectorAll` / `getElementById` / `getBoundingClientRect` patching** (e.g. `dsh-status-rotator`, `dsh-better-sidebar`) | **9,767 repos (33.2%)** | **3-State Per-Region DOM-Twin Takeover** (see §2 below): Geometry-synced shadow DOM twins for additive overlays; automatic per-region live DOM-twin takeover when a plugin destructively mutates/restyles host chrome. | `dsh-status-rotator` renders rotating text on composer bar; `dsh-better-sidebar` renders folder-grouped sidebar identically to Oracle. |
| **`MutationObserver` host watchers** | **4,140 repos (14.1%)** | Runs natively inside `OVERLAY_VIEW` against the live geometry-synced `#dsh-plugin-host` DOM tree; GPUI pushes session/route/layout state changes into `#dsh-plugin-host` so observers fire identically to Oracle. | `dsh-status-rotator`, `dsh-answer-highlighter`, and `dsh-sidebar-fold` fire on session switch and new messages identically to Oracle. |
| **Selector-targeting & global `<style>` CSS** (`both`: 5,931 + `selector-targeting`: 7,729 + `token-only`: 1,745) | **13,660 repos (46.4% selector) + 1,745 token-only** | 1) `:root` CSS vars (`--dsh-*`, `--bg-*`, `--fg-*`, `--font-*`) mirrored live to GPUI `Theme` (Tier 0 / `plugin_theme_native.rs`). 2) Plugin-scoped `<style>` runs in `OVERLAY_VIEW`. 3) Arbitrary host-chrome selectors targeting a shell region trigger **State 2 Per-Region Live Takeover** (§2) for that region so every CSS rule (`:hover`, `backdrop-filter`, `::before`, `box-shadow`, `transform`) renders 100% faithfully. | `dsh-claude-style`, `dsh-liang-skin`, `dsh-theme-holo`, and `dsh-codex-ui` match Oracle screenshots without missing selectors or broken glass/blur. |
| **`<canvas>`, WebGL (`webwallgl`, Three, Pixi, Live2D), `<video>`, `<audio>`** | **1,834 canvas / 524 WebGL / 524 video / 1,157 audio** | Foreground widgets render in `OVERLAY_VIEW`. Full-window wallpaper/backdrop plugins (`layer: "underlay"`) render in `UNDERLAY_VIEW` positioned **behind** GPUI's `CAMetalLayer` (GPUI root alpha `< 1.0`). | `dsh-wallpaper-engine` (WebGL + video) renders behind translucent native GPUI chrome at 60+ fps; `dsh-live2d-pets` animates in foreground with click-through outside sprite bounds. |
| **`<iframe>`, `ShadowDOM`, `window.getSelection()`** | **553 iframe / 171 shadowDOM / 1,034 selection** | Full WebKit support inside `OVERLAY_VIEW`. For plugins reading `window.getSelection()` on native GPUI chat text, GPUI pushes active text selection snapshots (`text`, `bounds`) to `gpui-bridge.ts` into a hidden synced selection mirror so `window.getSelection().toString()` works even on native chat. | `dsh-genui`, `dsh-game-studio`, `answer-me-with-html`, and selection-toolbar plugins (`dsh-annotation`) work identically to Oracle. |
| **`localStorage` / `sessionStorage` / `IndexedDB` / `WebSocket`** | **6,804 localStorage / 273 IndexedDB / 493 WebSocket** | Persistent `WKWebsiteDataStore.default()` locked to the deterministic desktop origin (`http://127.0.0.1:<stable-port>` or `dsh-app://` custom scheme) so plugin storage persists across restarts; same-origin WebSockets route through `host/webserver`. | Plugin settings/state survive app restart; WebSocket-backed plugins (`dsh-im`, `dsh-remote`) stay connected. |
| **Custom `webServer` HTTP routes** (`/api/*`, `/wallpaper-engine/*`, `/dsh-whale/*`, etc.) | **13,788 repos** | Rust `host/webserver` registers `route_prefixes` from `plugin-tier-index.json`, serves static plugin media directly from disk when declared, and lazily spawns + proxies to Node on first dynamic route hit. | `/wallpaper-engine/media`, `/dsh-whale/*`, `/dsh-purge/*` succeed on first request without blocking Frame 1. |
| **`[contenteditable="true"]` / `[data-lexical-editor]` composer hacks** (e.g. `dsh_vim`, prompt enhancers) | **7/56 UI survey repos** | Two-way text/selection sync on `[data-composer-input]` for simple read/write plugins, or **State 2 Per-Region Live Takeover** of the `composer` region when a plugin attaches keydown/selection-rewriting handlers to `[contenteditable]`. | `dsh_vim` modal editing and prompt-enhancer plugins manipulate composer text identically to Oracle. |

---

## 2. Resolving the Core Tension Honestly: Native GPUI Shell vs Host-DOM Patching

**The hard truth:** A native GPUI sidebar or composer has no HTML DOM. If a plugin runs `document.querySelector('[data-slot="sidebar"]')` and **reorders session rows, wraps nodes in folders (`dsh-better-sidebar`), collapses/hides built-in elements (`dsh-sidebar-fold`), or applies arbitrary CSS (`backdrop-filter`, `::after`, `grid-template-columns`, `:hover` transitions) to `[data-composer-card]` (`dsh-codex-ui`)**, a fake ghost DOM or CSS-to-GPUI translator **cannot** faithfully replicate that on GPUI elements. Trying to emulate CSS + DOM mutations in Rust is a guaranteed parity failure.

**The airtight resolution: 3-State Per-Region Surface Ownership Takeover.**

Every GPUI shell region (`sidebar`, `rightbar`, `header`, `conversation`, `composer`) has a **1:1 geometry-synced DOM twin** inside the single shared `OVERLAY_VIEW` (`#dsh-plugin-host`, `position: fixed; inset: 0`). Each region operates independently in one of three states:

| Region State | Trigger Condition | What Renders the Region | What `OVERLAY_VIEW` Does for This Region | Performance Cost |
|---|---|---|---|---|
| **State 0 — Pure Native** *(default)* | No enabled plugin touches this region (or only Tier 0/1 slots) | **100% Native GPUI** (120 fps, native text/scroll) | DOM twin stays `.dsh-native-host-ghost` (`opacity: 0; inert; pointer-events: none`) — or **0 WebViews** if all regions are State 0 | **0 ms, 0 MiB WebKit** |
| **State 1 — Native + Additive Overlay** *(e.g. `dsh-status-rotator`, `dsh-whale-widget-bowl`, floating text/glyphs, grass, mascots, clean slot buttons)* | Plugin appends new child/sibling nodes or reads `getBoundingClientRect()` on region anchors, without destructively mutating/restyling built-in host chrome | **Native GPUI** renders the region chrome; **plugin-added nodes** composite on top at exact synced pixel coordinates | Built-in chrome in `#dsh-plugin-host` stays `opacity: 0; pointer-events: none`; **plugin-added nodes & `document.body` overlays** are `visibility: visible; pointer-events: auto` with exact `hitTest:` rects | Native 120 fps chrome + shared WebView |
| **State 2 — Per-Region Live DOM-Twin Takeover** *(e.g. `dsh-better-sidebar`, `dsh-codex-ui`, `dsh-sidebar-fold`, `dsh_vim`, `dsh-answer-highlighter`)* | Install-time classifier (`mutated_regions`) OR runtime `MutationObserver` / `CSSStyleSheet` inspector detects destructive mutation, child reordering/removal, `[contenteditable]` hijack, or non-token selector CSS targeting built-in chrome of **this specific region** | **ONLY this mutated region** hands paint + input to its genuine Oracle DOM twin inside `OVERLAY_VIEW` (GPUI keeps reserving its exact layout bounds and suppresses its own paint for that region). **All untouched regions remain 100% native GPUI!** | Region's DOM twin flips from `.dsh-native-host-ghost` (`opacity: 0; pointer-events: none`) to **live (`opacity: 1; pointer-events: auto`)**; its bounding rect is added to `hitTest:` | **100% Oracle-identical** for the mutated region; untouched regions stay 120 fps native GPUI |

### Why This Resolves the Tension Completely
- **Zero hand-waving, zero unsupported plugins:** Even the most invasive sidebar/composer/chat DOM-rewriting plugin renders through the genuine Oracle DOM twin of that region — **100% identical to Oracle by construction**.
- **Surgical blast radius:** Installing `dsh-better-sidebar` promotes **only** `sidebar` to State 2; `conversation` and `composer` stay 100% native GPUI.
- **Zero-cost default:** Installing only backend plugins (24.7%) or Tier 0/1 plugins keeps every region in State 0 with **0 WebViews**.
- **Single source of truth:** Because both GPUI and `OVERLAY_VIEW` talk to the same Rust Host session state (`setSession(id)` + live events), a State 2 sidebar selecting a session immediately updates the State 0 native GPUI conversation and composer with zero stale state.

---

## 3. Architecture Rulings (Superseding Older Memos)

1. **`MARKET-LEGACY-DOM-COMPAT.md` is SUPERSEDED:** Opt-in Web Mode (`DSH_NATIVE_WEB_CLIENT=1`) and "Unsupported in native app" badges for DOM/index-inject plugins are **deleted** once Stage 2 passes Gate 2. `web_client_native.rs` remains strictly as an internal diagnostic/oracle diff tool behind an env flag.
2. **Collapse all 4 WebView paths into ONE `OVERLAY_VIEW` (+ optional `UNDERLAY_VIEW`):** Delete per-slot `SURFACE_PAGE` WebViews (`SURFACES`) and merge `index_overlay_native.rs` directly into `OVERLAY_VIEW` (`/gpui/plugin-runtime.html`).
3. **Per-slot routing execution order overrides `DSH-STARTUP-ARCHITECTURE-VERDICT-v2`:** Execute **Tier 2 Parity + 3-State Takeover FIRST**, **Lazy Node SECOND**, **Aggressive Memory Diet THIRD**, and **Tier 0/1 JSC Fast-Path Promotion FOURTH** (71.2% star-weighted Bucket D vs 6.35% star-weighted Bucket C).
4. **Node never blocks Frame 1:** `dsh.client.immediately: true` runs client-side post-Frame-1 (or in JSC); Node spawns strictly on first plugin HTTP route hit or first agent turn/tool call, with idle teardown.

---

## 4. Master Implementation Sequence & Verification Gates

### Stage 0 — Fix Install & Packaging Blockers (`MARKET-PLUGIN-REALITY-TEST.md` #1–#6)
- Allow `dsh plugin --profile desktop add ...`; unify/fallback provider config between `desktop` and `web`; materialize fresh-home profile template on first boot; pin `DSH_NPM_CLOSURE_VERSION` in `build-dsh-app.sh`; fix `PACKAGING.md` (`-p dsh`); remove `CARGO_MANIFEST_DIR` fallback; handle `pnpm` git-dep prepare flags.
- **Gate 0:** Clean-VM packaged `DSH.app` installs all 10 top-matrix plugins via CLI and completes a real model turn.

### Stage 1 — Install-Time Per-Slot & Per-Region Classifier (`plugin-tier-index.json`) *(in progress: `tier_index/` landed)*
- Extend `rust/crates/host/plugin-inventory/src/tier_index/{mod.rs, scan.rs}` to emit:
  - `slot_tiers: { "<slot>": "tier0" | "tier1_jsc" | "tier2_web" }`
  - `mutated_regions: ["sidebar" | "rightbar" | "header" | "conversation" | "composer"]` (State 2 takeover hint)
  - `layer: "none" | "overlay" | "underlay" | "underlay+overlay"`
  - `has_index_inject: bool`, `route_prefixes: [...]`, `tier0_tokens`, `last_measured_rects`
- `bootstrap.rs` reads `~/.dsh/profiles/<profile>/plugin-tier-index.json` synchronously in `< 1 ms` before Frame 1.
- **Gate 1:** Build `< 50 ms`/plugin; launch read `< 1 ms`; unit tests classify `dsh-wallpaper-engine` (`underlay+overlay`), `dsh-whale-widget-bowl` (`has_index_inject: true`), `dsh-status-rotator` (State 1 additive), `dsh-better-sidebar` (`mutated_regions: ["sidebar"]` State 2), `dsh-composer-expand` (Tier 1/State 1), pure backend (Tier A, 0 WebViews).

### Stage 2 — Single Shared `OVERLAY_VIEW` + `UNDERLAY_VIEW` + 3-State Per-Region Bridge (Zero-Unsupported Parity)
1. **`rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs`**: Persistent `WKWebsiteDataStore.default()` on a stable origin; `WKScriptMessageHandler` (`dshBridge`) push channel (kills 250 ms polling); `opaque = false`, `drawsBackground = false`, live `hitTest:` passthrough rect list, `LayerOrder::{Overlay, Underlay}`.
2. **`rust/apps/dsh/src/desktop_plugin_overlay.rs` & `rust/crates/host/webserver/src/lib.rs`**: Apply all `webserver/index-inject` + `tapIndex` transforms onto `/gpui/plugin-runtime.html` directly (retiring standalone `index_overlay_native.rs` WebView).
3. **`apps/web/src/gpui-bridge.ts` & `apps/web/src/gpui-bridge-surfaces.ts`**:
   - Move `#dsh-plugin-host` to `position: fixed; inset: 0` with `.dsh-native-host-ghost` (`opacity: 0; inert; pointer-events: none` on untouched built-in chrome; never `visibility: hidden` so SVG `url(#id)` clipPaths stay intact).
   - Implement `syncLayoutRects(rects)` and 3-State per-region takeover (`setRegionState(region, 0|1|2)` + runtime `MutationObserver`/`CSSStyleSheet` auto-escalation to State 2).
   - Push interactive hit-test rects, `:root` CSS-token diffs, and State-2 region takeover notifications over `dshBridge`.
   - Delete `?standaloneSurface=1` per-slot WebView mode.
4. **`rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs` + `app/{shell.rs, sidebar_view.rs, composer.rs, chat.rs, panels.rs}`**:
   - Replace `SURFACES` multi-WebView map with single `OVERLAY_VIEW` (+ optional `UNDERLAY_VIEW`); spawn post-Frame-1 without stealing focus; fade in 80 ms.
   - Emit diffed region bounds; suppress GPUI paint only for State-2 taken-over regions; apply mirrored `:root` tokens to `Theme`; delete "Unsupported in native app" badge for all supported mechanisms (`plugins_page.rs`).
- **Gate 2 (Zero-Unsupported Parity Gate):** 10/10 top-matrix plugins (whale bowl, Holo, status rotator, wallpaper engine, better-sidebar, composer-expand, floating text/glyphs, bottom-edge vegetation, live2d/canvas mascot, settings section) match Oracle pixel-for-pixel; zero "Unsupported" badges on any macOS plugin; 0 WebViews spawned when 0 Tier 2 plugins enabled.

### Stage 3 — Cold-Start Domination (3.1–3.5 s True Cold -> <= 280–380 ms) & Lazy Node

#### Measured True Cold-Start Breakdown (`tools/plugin-count-baseline.md`, page-cache purged)
| Span | Measured Cold (VM) | Root Cause Burning the Time |
|---|---:|---|
| `0 -> 280 ms` (`process.start`) | ~280 ms | Cold disk fault + dyld load of `dsh-native` (43–74 MB) + eagerly linked macOS frameworks (`WebKit`, `AVFoundation`, media/PDF decoders) |
| `280 -> 980 ms` (`input.ready` / `frame.first.presented`) | **+700 ms** | Cold GPUI Metal shader compilation (`MTLDevice.newLibraryWithSource`) + CoreText font loading + AppKit window init + spawning sibling `dsh` binary (a second ~45 MB cold Mach-O disk fault + dyld + control-socket handshake) |
| `980 -> 1,300 ms` (`focus.ready`) | **+320 ms** | First-responder focus + 100 ms bootstrap polling loop (`bootstrap.rs`) |
| `1,300 -> 3,300 ms` (`shell.live` / `content.live`) | **+2,000 ms** | **Cold `node` (~110 MB binary) + V8 parse + ~500 cold `node_modules` `stat`/`open` reads + 174 Cordis rows** still gating full Host readiness |

#### The 5 Cold-Start Domination Levers (Owner-Approved — Execute in Order)
1. **Lever 1 — Take Node 100% Off Cold `shell.live` & `content.live` (-1,800 to -2,200 ms):**
   - `rust/crates/host/src/desktop_runtime.rs`, `rust/apps/dsh/src/desktop.rs`, `rust/apps/dsh/src/startup_surface.rs`: Complete `input.ready`, `shell.live`, and `content.live` purely from Rust SQLite/disk (`session/list`, first-page `session/events`, `workspaces`, `presets`, `plugin-tier-index`, static web assets) with **zero Node spawn** before `content.live`.
   - `rust/crates/host/webserver/src/lib.rs`: Serve static plugin assets & `plugins-boot.json` directly from Rust; lazy-spawn Node strictly on first dynamic plugin `route_prefix` hit or first agent turn/tool call.
   - `rust/crates/cordis/src/js_bridge/{mod.rs, node_worker.rs}` + `js_bridge_diet.rs`: When Node *does* wake, bundle Cordis core into **1 single JS file** (eliminating ~500 cold `stat`/`open` syscalls), drop the 69 `dsh-client-*` rows, fix O(n^2) loader-entry re-serialization, skip double-import inspection via manifest `inject`, enable deterministic persistent `NODE_COMPILE_CACHE` + V8 startup snapshot (`node --build-snapshot`), and enforce 5-min idle teardown to `0 MiB`.
2. **Lever 2 — In-Process Rust Host Plane Inside `dsh-native` (-250 to -450 ms cold AND -40 to -60 MiB RAM):**
   - `rust/apps/dsh-gpui-web/src/bin/dsh-native.rs` + `rust/apps/dsh/src/desktop.rs`: Run the Rust Host HTTP/SQLite plane on a Tokio runtime thread **inside `dsh-native`** instead of spawning a separate 45 MB sibling `dsh` child binary.
   - Preserves every architectural invariant: **zero daemon** (dies with `dsh-native`), **still speaks loopback HTTP + private cookie auth** (same wire protocol), and **Node remains a separate lazy child process** woken only on demand. Eliminates an entire 45 MB cold Mach-O disk fault, double dyld, double Tokio/SQLite init, and fork/exec + control-socket handshake on every cold launch. (Keep `--host-child` fallback flag for external/CLI debugging.)
3. **Lever 3 — Pre-Compiled `.metallib` + Lazy-`dlopen` Heavy Frameworks (-200 to -350 ms on `input.ready`):**
   - **Pre-compiled GPUI Metal shaders:** Compile GPUI's `.metal` shaders at build time via `xcrun metal` + `xcrun metallib` into a shipped `.metallib` (embedded via `include_bytes!` or app bundle `Resources/`) and load via `newLibraryWithData` instead of runtime `MTLDevice.newLibraryWithSource`.
   - **Lazy-`dlopen` `WebKit` & media frameworks:** Remove eager link-time dependency on `WebKit.framework` (and non-first-frame media/AV frameworks) in `rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs`; `dlopen("/System/Library/Frameworks/WebKit.framework/WebKit", RTLD_LAZY)` **only after `frame.first.presented`** and **only when `plugin-tier-index` reports a Tier 2 plugin** (`0 ms` dyld cost in State 0, and off critical path in State 1/2).
   - **Binary & font diet:** Ship stripped fat-LTO `dist` profile (`<= 43 MB`) and lazy-load non-default fonts after Frame 1.
4. **Lever 4 — Kill Bootstrap Polling & Defer Non-First-Frame UI Init (-150 to -250 ms on `focus.ready`):**
   - `rust/apps/dsh-gpui-web/src/bootstrap.rs`: Replace the 100 ms bootstrap polling loop with an event-driven channel/notification from the in-process Host plane, and defer non-visible settings/sidebar-browser/tray/inspector subsystem setup until after `frame.first.presented`.
5. **Lever 5 — Post-Frame-1 `OVERLAY_VIEW` + Rust-Served `plugins-boot.json` (Constant O(1) Cold Start at 0 vs 500 Plugins):**
   - `rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs`: Spawn the single shared `OVERLAY_VIEW` immediately at `frame.first.presented` (never before, never stealing first-responder focus) with `WKWebsiteDataStore.default()`, and serve `plugins-boot.json` + client JS directly from Rust `host/webserver` so overlays never wait on Node and never delay `input.ready` or `content.live`.

- **Gate 3 (Canonical Cold-Start Acceptance):** Cold `input.ready <= 280 ms` (Mac) / `<= 450 ms` (VM), cold `shell.live <= 320 ms` (Mac), cold `content.live <= 380 ms` (Mac) / `<= 650 ms` (VM); 0-vs-50 (and 0-vs-500 installed) plugin delta `<= 3%`; zero `node` process spawned before `content.live`; zero `WebKit.framework` loaded in `vmmap` when 0 Tier 2 plugins enabled; warm Node wake-up `<= 150 ms`.

### Stage 4 — Aggressive Memory Diet (Domination on RAM: Embed `< 120 MiB`, Total `< 260 MiB`)
- **WebKit embed diet (`368 MiB -> < 120 MiB`, hard cap `< 150 MiB`):**
  1. Single `OVERLAY_VIEW` + shared `WKProcessPool` eliminates N+2 WebContent processes.
  2. **Conditional Oracle Tree Mounting (decisive RAM lever):** When `mutated_regions` is empty (State 0/1 only — no destructive host-chrome takeover), boot `gpui-bridge.ts` in **Slim Anchor Mode** (lightweight `[data-slot=*]` / `[data-composer-*]` DOM skeleton + Cordis `slots` registry + `index-inject` — **do NOT mount Oracle's full React conversation/Lexical/Monaco/PDF tree**). Only hydrate a region's full Oracle React subtree if that specific region enters State 2! This alone cuts WebContent JS heap by 60–75%.
  3. Disable `backForwardList`, navigation gestures, and unnecessary WebKit caches; suspend RAF/timers when window is occluded/minimized.
- **Native GPUI shell diet (`78–87 MiB -> <= 45 MiB`):** Audit glyph/image caches, session buffers, idle allocations.
- **Host parent & Node diet:** Trim Rust Host parent (`~75 MiB -> <= 30 MiB`); pass `--max-semi-space-size=4` to Node worker (cuts 128 MiB V8 `new_space` bloat -> `<= 110 MiB` active, `0 MiB` idle).
- **Gate 4 (`footprint`/`vmmap` evidence):** Native shell `<= 45 MiB`, Host parent `<= 30 MiB`, WebKit total `< 120 MiB` (`< 150 MiB` hard cap), total app + Host + Embed `<= 195 MiB` idle / `<= 260 MiB` active turn.

### Stage 5 — Per-Slot Tier 0 Native Hoist & Tier 1 JSC->GPUI Fast Path (`dsh-client-plugin-tree`)
- **Tier 0:** Hoist static `:root` CSS tokens, fonts, icons, static wallpapers into `plugin-tier-index.json` -> GPUI `Theme` on Frame 1 (`0 ms` JS, `0 MiB` WebKit).
- **Tier 1 (`dsh-client-plugin-tree`):** Wire background `JSContext` thread into `dsh-gpui-web` to evaluate `slot_tiers[slot] == "tier1_jsc"` slots (~10–15 ms for 40 plugins / 120 slots, ~9 MiB RAM) for Frame 1–2 native 120 fps rendering.
  - **Coverage target:** Promote all **6,047 Bucket C** clean slot plugins (20.5% of entire market) PLUS clean individual slots inside mixed Bucket D plugins (e.g., a plugin's `settings.section` or `conversation.input.right` button runs in JSC while only its canvas widget stays in Tier 2).
  - **Automatic per-slot bailout:** Any runtime missing-DOM/browser error inside a Tier 1 slot downgrades **only that slot** to `tier2_web` in `plugin-tier-index.json` and mounts it in `OVERLAY_VIEW` with zero user-visible failure.
- **Gate 5:** Bucket C cohort renders Frame 1–2 in JSC (`<= 15 ms`, `<= 10 MiB`, **0 WebViews**); forced DOM error triggers seamless per-slot Tier 2 fallback.

---

## 5. Riskiest Assumptions & Falsification Checks

| # | Risk | Mitigation / Early Falsification Check |
|---|---|---|
| **R1** | `hitTest:` rect list lags behind animated popovers/dropdowns | Push rects via `MutationObserver` (subtree + `style`/`class`) + `ResizeObserver` + `pointermove` fallback; E2E test click-through on GPUI chat/composer AND click-capture on popovers + mascots. |
| **R2** | State 2 takeover of a region (e.g. `sidebar`) drifts out of sync with GPUI session/draft state | Both GPUI and `OVERLAY_VIEW` subscribe to the same Rust Host `$events` bus and `setSession(id)`; verify switching sessions in a State 2 `dsh-better-sidebar` updates GPUI's native `conversation` in `< 16 ms`. |
| **R3** | Slim Anchor Mode vs Full Oracle Tree under State 2 (WebKit `< 120 MiB` budget) | Measure `footprint` of Slim Anchor Mode vs 1-region State 2 immediately after Stage 2; if WebKit GPU+WebContent exceeds 150 MiB, lazy-split Monaco/PDF/Mermaid/Lexical chunks out of `plugin-runtime.html`. |
| **R4** | `dsh-wallpaper-engine` `/wallpaper-engine/*` HTTP routes drag cold `content.live` | Serve static wallpaper media from Rust `host/webserver` directly from disk; keep Node spawn strictly async post-Frame-1. |
| **R5** | Persistent `WKWebsiteDataStore.default()` serves stale JS after `dsh plugin update` | Keep `?rev=<plugin_rev>` cache-busting query param on every module URL in `WebBootGraph`. |

---

## 6. Lane Ownership Summary
- **Lane A (Parity & 3-State Bridge):** Stage 2 (`webkit.rs`, `gpui-bridge.ts`, `plugin_bridge_native.rs`, `desktop_plugin_overlay.rs`, region bounds + State 2 takeover, delete transitional "Unsupported" badge).
- **Lane B (Constant Startup, Cold-Start Domination & Lazy Node):** Stage 1 (`tier_index` `mutated_regions`/`slot_tiers`) + Stage 3 (all 5 cold-start levers: Node 100% off cold `shell.live`/`content.live`, in-process Rust Host plane inside `dsh-native`, pre-compiled `.metallib` + lazy-`dlopen` `WebKit`, kill 100 ms `bootstrap.rs` poll, post-Frame-1 `OVERLAY_VIEW` + Rust-served `plugins-boot.json`, single-file Cordis core bundle + `NODE_COMPILE_CACHE` + V8 snapshot + idle teardown).
- **Lane C (Install/Packaging & Memory Diet):** Stage 0 (CLI/profile/packaging) + Stage 4 (Slim Anchor Mode, `< 120 MiB` WebKit diet, `<= 45 MiB` GPUI shell, `<= 30 MiB` Host parent, `--max-semi-space-size=4`).
- **Lane D (Compatibility Matrix & Domination Benchmarks):** Top-10 Oracle pixel-parity matrix + canonical 0-vs-50 startup & `footprint` memory gates against `opencode-rune`.
- **Phase 2:** Stage 5 (Tier 0 hoist + Tier 1 `dsh-client-plugin-tree` per-slot JSC promotion with auto-bailout).
