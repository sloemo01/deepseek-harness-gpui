# Master Implementation Plan: 100% Market Parity at Constant Native Startup

**Role:** Authoritative architecture plan and execution sequence for `claude/inspiring-dirac-t3bb9n`.
**Supersedes where conflicting:** `MARKET-LEGACY-DOM-COMPAT.md`, `DSH-STARTUP-ARCHITECTURE-VERDICT-v2-IMPOSSIBLE-TO-POSSIBLE.md`, and ad-hoc per-mechanism WebViews.
**Immutable constraints:** Never edit `packages/client` (oracle reference); no daemon; no cached/stale first-paint content; no force-push; every perf claim backed by canonical benchmark evidence (negative results recorded).

---

## 0. Target Bars (Must Beat `opencode-rune` WITH Plugins Loaded)

| Metric | `opencode-rune` bar | Current `claude/inspiring-dirac-t3bb9n` | Master Plan Target (0 vs 50 plugins) |
|---|---:|---:|---:|
| `input.ready` (warm / cold) | 477 ms / 557 ms | ~158 ms / ~613–1264 ms | **<= 200 ms warm / <= 450 ms cold** |
| `content.live` (warm / cold) | 502 ms / 605 ms | ~260–295 ms / ~3.1–3.5 s | **<= 300 ms warm / <= 500 ms cold** |
| 0-vs-50 plugin delta | — | Inconclusive / O(N) Node | **<= 5% delta (O(1) constant)** |
| Native shell idle RAM | — | 78–87 MiB | **<= 45–55 MiB** |
| Total WebKit embed RAM (Tier 2 active) | — | 368 MiB (+ 6.6 MiB hidden) | **< 150 MiB** (0 MiB when 0 Tier 2 slots) |
| Total app + Host RAM (with plugins) | ~300–430 MiB | ~500–800+ MiB | **< 260 MiB idle / < 300 MiB active** |
| Market UI parity (29,657 repos) | N/A | Whale + composer-expand only | **100% of macOS-compatible plugins** |

---

## 1. Architecture Rulings (Resolving Conflicts Across Prior Memos)

### Ruling 1 — `MARKET-LEGACY-DOM-COMPAT.md` (Option 1 Opt-In Web Mode & Option 2 "Unsupported" Badges) is SUPERSEDED
- **Conflict:** `MARKET-LEGACY-DOM-COMPAT.md` proposed keeping native sessions incompatible with DOM-patching/index-inject plugins, displaying an "Unsupported in native app" badge, and routing users to an opt-in full Web client mode (`DSH_NATIVE_WEB_CLIENT=1`).
- **Decision:** **Rejected as the compatibility model.** Native GPUI must render 100% of market plugins inside the native window via the **single shared window-sized transparent `WKWebView` overlay (+ optional underlay)** (`NEON-WIRING-BLUEPRINT.md`). Keep `web_client_native.rs` only as an internal diagnostic/oracle comparison harness behind an env flag, never as a user fallback. Restrict "Unsupported in native app" badges strictly to non-macOS OS dependencies (e.g., Win32 `dsh-pin-window`).

### Ruling 2 — Consolidate ALL WebView Mechanisms into ONE Shared `OVERLAY_VIEW` (+ Optional `UNDERLAY_VIEW`)
- **Conflict:** Branch head `804ebd24a` accumulated four separate WebView paths (`plugin_bridge_native.rs` hidden `RUNTIME` + per-slot `SURFACE_PAGE` WebViews + `index_overlay_native.rs` + `web_client_native.rs`), causing **368 MiB WebKit RSS** and breaking cross-plugin DOM state.
- **Decision:** Delete per-slot `SURFACE_PAGE` WebViews and merge `index_overlay_native.rs` (`webserver/index-inject`) directly into the single shared `OVERLAY_VIEW` document (`plugin-runtime.html`). Only spawn a second `UNDERLAY_VIEW` (non-interactive, behind GPUI `CAMetalLayer`) when an enabled plugin declares `layer: "underlay"` (wallpaper/WebGL/video backdrop).

### Ruling 3 — Per-Slot Routing Order: Tier 2 Parity FIRST, Lazy Node SECOND, Memory Diet THIRD, Tier 0/1 JSC Promotion FOURTH
- **Conflict:** `DSH-STARTUP-ARCHITECTURE-VERDICT-v2` framed in-process JSC (`dsh-client-plugin-tree`) as the primary compatibility layer.
- **Decision:** The 29,657-repo scan (`MARKET-SCAN-REPORT.md`: 29,454 ok, 99.96% stars) proves Bucket D (raw DOM/CSS/canvas/WebGL) is **54.5% raw / 71.2% star-weighted**, while Bucket C (clean JSC-ready slots) is **20.5% raw / 6.35% star-weighted** and Bucket B (pure token themes) is **0.23% raw / 1.76% star-weighted**. Per-slot 3-tier routing (Tier 0 GPUI statics, Tier 1 JSC->GPUI, Tier 2 shared `WKWebView`) is the locked target, **executed in Parity -> Constant Startup -> Memory -> JSC Promotion order** so 100% compatibility lands before reconciler complexity.

### Ruling 4 — Node Never on Critical Path (Even for `immediately: true` Plugins Unless They Serve Boot-Blocking Routes)
- **Decision:** `dsh.client.immediately: true` (25.9% of repos) means the **client** bundle runs on window open (inside Tier 2 `OVERLAY_VIEW` after Frame 1, or Tier 1 JSC), NOT that Node must block `shell.live`/`content.live`. Node spawns strictly on first real demand (first agent turn, tool/provider call, or first HTTP request matching a plugin `route_prefix` in `plugin-tier-index.json`), with idle teardown after inactivity.

---

## 2. Master Implementation Sequence & Verification Gates

### Stage 0 — Fix Install & Packaging Blockers (`MARKET-PLUGIN-REALITY-TEST.md` #1–#6)
**Scope:**
- `rust/apps/dsh/src/desktop.rs` & CLI plugin command: allow `dsh plugin --profile desktop add ...` (remove stale "managed exclusively by the Electron application" refusal); unify/fallback provider config between `desktop` and `web` profiles; materialize fresh-home profile template on first boot with explicit error surface.
- `rust/apps/dsh-gpui-web/tools/build-dsh-app.sh` & `PACKAGING.md`: pin `DSH_NPM_CLOSURE_VERSION` to the exact repo release version; fix `PACKAGING.md` `-p dsh` command; remove compile-time `CARGO_MANIFEST_DIR` fallback in bare `dsh`.
- Handle `pnpm` git-dep prepare flags cleanly for market plugins (`dsh-spotlight`, `dsh-zh-ui`).

**Gate 0:** Clean-VM packaged `DSH.app` installs all 10 top-matrix market plugins via CLI without manual edits and completes a real model turn.

---

### Stage 1 — Install-Time Per-Slot Classifier & Index (`plugin-tier-index.json`)
**Scope:**
- `rust/crates/host/plugin-inventory/src/lib.rs`: On `dsh plugin add/remove/enable/disable` (and lazily if `cordis.patch.yml` mtime > index mtime), run the static 4-signal classifier **per slot** (not only per plugin) and atomically write `~/.dsh/profiles/<profile>/plugin-tier-index.json` (schema in `NEON-WIRING-BLUEPRINT.md` §5, extended with `slot_tiers: { "<slot_id>": "tier0" | "tier1_jsc" | "tier2_web" }`).
- Persist `last_measured_rects` per slot so Frame 1 reserves exact geometry with zero layout shift.
- `rust/apps/dsh-gpui-web/src/bootstrap.rs` & `app.rs`: Synchronously read `plugin-tier-index.json` (<1 ms) before Frame 1.

**Gate 1:** Index build < 50 ms per plugin install; launch read < 1 ms; unit tests verify classification of `dsh-wallpaper-engine` (D, `underlay+overlay`, route `/wallpaper-engine`), `dsh-status-rotator` (D, `overlay`), `dsh-composer-expand` (C/D per-slot), `dsh-whale-widget-bowl` (D, `index-inject` -> `overlay`), and pure backend plugins (A, `has_any_tier2_* = false`).

---

### Stage 2 — Single Shared Window-Sized Transparent `WKWebView` Overlay + Underlay + Shadow-Geometry Bridge (100% Parity Backbone)
**Scope:**
1. **`rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs`**:
   - Switch `nonPersistentDataStore` -> persistent `WKWebsiteDataStore.default()` (or profile-scoped persistent store) for HTTP + JS bytecode caching.
   - Add `WKScriptMessageHandler` (`dshBridge`) push channel (eliminates 250 ms polling).
   - Add `opaque = false`, `drawsBackground = false`, live `hitTest:` passthrough against pushed interactive rect list, and `LayerOrder::{Overlay, Underlay}` z-order support.
2. **`apps/web/src/gpui-bridge.ts` & `apps/web/src/gpui-bridge-surfaces.ts`**:
   - Move `#dsh-plugin-host` from `left:-10000px` to `position:fixed; inset:0; pointer-events:none; background:transparent` with `.dsh-native-host-ghost` hiding only built-in Oracle chrome while leaving all third-party slot children, `document.body` overlays, and `webserver/index-inject` nodes `visibility:visible; pointer-events:auto`.
   - Implement `syncLayoutRects(rects)` mapping GPUI bounds onto the canonical host DOM anchors (`[data-slot="sidebar"]`, `[data-composer-card]`, `[data-composer-input]`, `[data-slot="conversation.composer.bar"]`, `[data-conversation-scroll]`, `[data-sidebar-right-panel]`, `[data-shell-overlay]`, `[data-dsh-frame]`).
   - Push interactive bounding rects (`ResizeObserver` + `MutationObserver`) and `:root` CSS-variable diffs (`plugin_theme.js`) over `dshBridge`.
   - Remove standalone `?standaloneSurface=1` per-slot WebView mode.
3. **`rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs`** (absorbing `index_overlay_native.rs` and integrating `plugin_theme_native.rs`):
   - Replace `SURFACES` multi-WebView map with a single `OVERLAY_VIEW` (+ optional `UNDERLAY_VIEW` only when `summary.has_any_tier2_underlay == true`).
   - Spawn post-Frame-1 (never before `frame.first.presented`), never steal first-responder focus, fade in `opacity 0 -> 1` (80 ms).
   - Fixes the `HANDLERS` leak and clipped-surface `last_painted` visibility bug by construction.
4. **`rust/apps/dsh-gpui-web/src/app/{shell.rs, sidebar_view.rs, composer.rs, chat.rs, panels.rs}`**:
   - Emit diffed region bounds to `plugin_bridge_native::sync_layout_rects` on layout changes; apply mirrored `:root` CSS tokens to `dsh-ui-prelude::Theme`; set root window alpha `< 1.0` when `UNDERLAY_VIEW` is active.

**Gate 2 (Parity Gate):**
- Top-10 market compatibility matrix (whale bowl, Holo theme, status rotator, wallpaper engine, better-sidebar, composer-expand, floating text/Chinese glyph overlays, bottom-edge vegetation, live2d/canvas mascot, settings section) renders **10/10** in native `DSH.app` with visual parity against Oracle web client.
- Zero clicks/scrolls swallowed over native GPUI chat/composer/sidebar; zero layout shift on overlay fade-in; zero `WKWebView` processes spawned when `has_any_tier2_overlay == false && has_any_tier2_underlay == false`.

---

### Stage 3 — Node Off Critical Path + Fast Wake-Up + Idle Teardown (Constant Startup & Cold-Start Beat)
**Scope:**
- **`rust/crates/host/src/desktop_runtime.rs` & `rust/apps/dsh/src/startup_surface.rs`**: Never spawn the Node Cordis worker before `shell.live`/`content.live`. Serve `session/list`, `session/events`, and static frontend/plugin assets purely from Rust.
- **`rust/crates/host/webserver/src/lib.rs`**: Register plugin `route_prefixes` from `plugin-tier-index.json`. First HTTP request to a plugin route or first agent turn/tool/provider call spawns Node and holds/proxies the request transparently.
- **`rust/crates/cordis/src/js_bridge/{mod.rs, node_worker.rs}` & `rust/apps/cli/src/js_bridge_diet.rs`**:
  - Drop the 69 `dsh-client-*` web rows from native Host boot.
  - Fix O(n^2) loader-entry re-serialization in `activate_with_bridge_provider` and skip double-import inspection using manifest `inject` metadata.
  - Use a deterministic worker path + persistent `NODE_COMPILE_CACHE` + V8 userland startup snapshot (`node --build-snapshot`) for Cordis core.
  - Add configurable idle teardown timer (e.g., 5 min with no active turns/streams/timers/open WebSockets) so idle Node RSS returns to 0 MiB.

**Gate 3 (Constant Startup & Cold Beat Gate — canonical frozen store):**
- Cold `input.ready <= 450 ms`, cold `content.live <= 500 ms` (beating `opencode-rune` 557 ms / 605 ms).
- 0-plugin vs 50-plugin launch delta **<= 5%** on `input.ready`, `shell.live`, and `content.live`.
- First-turn Node wake-up **<= 250 ms** warm compile cache.

---

### Stage 4 — Memory Diet (Embed `< 150 MiB`, Native Shell `<= 55 MiB`, Host Parent `<= 35 MiB`)
**Scope:**
- **WebKit embed diet (`368 MiB -> < 150 MiB`):**
  1. Stage 2 consolidation already eliminates extra WebContent processes (from N+2 down to 1).
  2. Strip Oracle's unneeded heavy runtime modules from `plugin-runtime.html` when running in shadow-ghost mode (e.g., do not mount Monaco/PDF/terminal/markdown-heavy viewers inside hidden `#dsh-plugin-host`; stub/lazy-load them only if a plugin explicitly imports them).
  3. Share a single `WKProcessPool`, cap WebKit memory cache / back-forward list (`backForwardList` disabled, `allowsBackForwardNavigationGestures = false`), pause RAF/timers in hidden tabs or occluded windows.
  4. Verify with `footprint` / `vmmap` (record exact WebContent + GPU + Networking + GPUI + Host RSS).
- **Native shell diet (`78–87 MiB -> ~45–55 MiB`):** Audit retained image/glyph caches, session event buffers, and idle allocations in `dsh-gpui-web`.
- **Rust Host parent & Node worker diet (`HOST-MEMORY-DISSECTION.md`):** Test `--max-semi-space-size=4` / `8` on Node worker (cuts 128 MiB V8 `new_space` bloat), trim Rust Host parent retained buffers (~75 MiB -> ~35 MiB).

**Gate 4 (Memory Gate):**
- Native shell idle <= 55 MiB (target 45 MiB).
- WebKit total (WebContent + Networking + GPU delta) **< 150 MiB** with top-10 Tier 2 plugins active.
- Total app + Host + Embed RSS **< 300 MiB** (beating `opencode-rune` ~300–430 MiB WITH plugins loaded).

---

### Stage 5 — Per-Slot Tier 0 Native Hoist & Tier 1 JSC->GPUI Reconciler (`dsh-client-plugin-tree`)
**Scope:**
- **Tier 0 (`rust/apps/dsh-gpui-web/src/app.rs` + `dsh-ui-prelude`):** Hoist static `:root` CSS vars, fonts, icons, and static wallpaper images into `plugin-tier-index.json` for Frame-1 native GPUI rendering with 0 JS and 0 WebKit.
- **Tier 1 (`rust/crates/client/plugin-tree` wired into `dsh-gpui-web`):**
  - Evaluate `slot_tiers[slot] == "tier1_jsc"` slots (Bucket C clean React slots: `conversation.input.*`, `sidebar.footer.action`, `sidebar.brand.name`, `conversation.session.header.*`, `settings.section`) on a background `JSContext` thread before Frame 1 (~10–15 ms for 40 plugins / 120 slots, ~9 MiB RAM).
  - Automatic per-slot bailout: if a Tier 1 slot throws a missing-DOM/browser-API error at runtime, downgrade **only that slot** in `plugin-tier-index.json` to `tier2_web` and mount it in `OVERLAY_VIEW` seamlessly.
- **Payoff:** Users whose installed plugins are Tier 0 + Tier 1 only (e.g., `dsh-composer-expand` + token theme + backend tools) pay **0 MiB WebKit and 0 ms WebView bring-up** while still getting Frame-1 custom UI.

**Gate 5:** Bucket C benchmark cohort renders on Frame 1–2 via JSC at 120 fps, <= 15 ms eval, <= 10 MiB RSS, with 0 WebKit processes; forced DOM error in a Tier 1 slot auto-falls back to Tier 2 `OVERLAY_VIEW` without losing the slot.

---

## 3. Riskiest Assumptions & Concrete Mitigations

| # | Risky Assumption | Failure Mode | Mitigation / Early Falsification Check |
|---|---|---|---|
| **R1** | `hitTest:` passthrough rect list stays in sync with animated/hover/dropdown plugin DOM | Missed clicks on dynamically opened plugin popovers, or stuck dead zones blocking GPUI chat scrolling | Observe `MutationObserver` (subtree + attributes `style`/`class`) + `ResizeObserver` + `pointermove` fallback; add an automated E2E test verifying click-through on GPUI composer/chat AND click-capture on floating plugin popover + whale mascot. |
| **R2** | Hiding Oracle chrome in `#dsh-plugin-host` via `.dsh-native-host-ghost` (`opacity:0`/`color:transparent`) won't break plugin `getComputedStyle` or SVG `url(#id)` | Plugins reading host `backgroundColor` see `transparent`, or SVG `clipPath` breaks (already hit in `19aa01b48`) | Never use `visibility:hidden` (keep `opacity:0; inert` for hidden Oracle nodes, as proven in `19aa01b48`); preserve `:root` CSS custom properties untouched so `getComputedStyle(document.documentElement)` returns real theme values. |
| **R3** | WebKit embed memory can drop from 368 MiB to `< 150 MiB` while running `mountClient(ctx, host)` | Full Oracle React tree + WebKit GPU/WebContent baseline stays > 200 MiB even with 1 WebView | Measure 1-WebView baseline immediately after Stage 2 (before Stage 4). If `mountClient` itself accounts for > 120 MiB, replace full `mountClient` in `gpui-bridge.ts` with a **lightweight DOM anchor skeleton + `slots` registry** (no duplicate Oracle conversation/message list/Lexical editor in WebKit), keeping 100% of plugin APIs while cutting JS heap by >60%. |
| **R4** | `dsh-wallpaper-engine` and similar `immediately: true` plugins with `/wallpaper-engine/*` HTTP routes won't block cold startup | Eager Node boot drags cold `content.live` back to > 1 s | Serve static plugin media/assets from Rust (`host/webserver`) directly from the plugin's disk dir when possible, and keep Node spawn strictly async after Frame 1 (`content.live` never waits on `/wallpaper-engine/*`). |
| **R5** | Plugins querying `[contenteditable="true"]` / `[data-lexical-editor]` (found in 7/56 UI survey repos, e.g., vim/prompt-enhancer plugins) | Plugin reads/writes text in the shadow composer DOM instead of GPUI's native composer | Bridge shadow `[data-composer-input]` value/selection changes <-> GPUI `composer.rs` text buffer over `dshBridge` (two-way text sync on `input`/mutation), rather than moving the composer into WebKit. |
| **R6** | `WKWebsiteDataStore.default()` bytecode cache invalidation on plugin updates | Stale JS runs after `dsh plugin update` | Include `?rev=<plugin_rev>` (already in `WebBootGraph` entries) on every module/bundle URL so updates bust cache cleanly while unchanged launches hit disk bytecode cache. |

---

## 4. Lane Ownership Summary (No Overlap)
- **Lane A (Parity Backbone):** Stage 2 (`webkit.rs`, `gpui-bridge.ts`, `plugin_bridge_native.rs`, GPUI region rect emission).
- **Lane B (Constant Startup & Lazy Node):** Stage 1 (`plugin-tier-index.json`) + Stage 3 (Rust-only startup, lazy Node wake-up, compile cache / snapshot, idle teardown).
- **Lane C (Install/Packaging & Memory Diet):** Stage 0 (CLI/profile/packaging fixes) + Stage 4 (WebKit `< 150 MiB` diet, native shell & Host parent RSS cuts, canonical benchmarks).
- **Lane D (Compatibility Matrix & Verification):** Top-10 real-plugin E2E matrix + canonical 0-vs-50 startup & memory gates after each stage.
- **Phase 2 (Post-Stage-4):** Stage 5 (Tier 0 static hoist + Tier 1 `dsh-client-plugin-tree` JSC per-slot promotion).
