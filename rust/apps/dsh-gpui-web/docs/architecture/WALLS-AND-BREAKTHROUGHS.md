# Engineering Walls & Breakthroughs: State-of-the-Art Architecture at 500 Plugins

**Role:** Brutally honest engineering wall inventory and compounding breakthrough roadmap for `claude/inspiring-dirac-t3bb9n`.
**Target Bar:** Class-leading startup (`input.ready <= 150 ms` warm / `<= 280 ms` cold; `content.live <= 220 ms` warm / `<= 380 ms` cold), class-leading memory (`<= 195 MiB` idle Tier 2 / `<= 75 MiB` Tier 0+1 / `< 120 MiB` WebKit), 120 fps compositing, **0 unsupported mechanisms**, and **500 plugins installed & loaded** without collapsing startup, RAM, or frame rate.
**Constraints:** Never edit `packages/client`; no daemon; no stale/cached content; no force-push; every claim verified by canonical benchmark evidence.

---

## Wall 1 — WebKit Memory (`368 MiB` Embed Cost -> `< 120 MiB` Target)

### What It Is & Why It Is Hard
On macOS, a single `WKWebView` spawns **three** XPC helper processes (`com.apple.WebKit.WebContent`, `com.apple.WebKit.GPU`, `com.apple.WebKit.Networking`) that share Mach/IOSurface backing stores. Today's measured **368 MiB + 6.6 MiB hidden runtime** is not one number — it breaks down into five distinct pools:

| Memory Pool | Estimated Today (368 MiB) | Why It Happens |
|---|---:|---|
| 1. **Multiple WebContent processes** (`RUNTIME` + per-slot `SURFACE_PAGE` + `index_overlay` + `web_client`) | ~140–180 MiB | Each `WKWebView` with a separate page/process duplicates JSC VM, WebCore, React, and Cordis |
| 2. **Full Oracle React tree + heavy bundles inside `#dsh-plugin-host`** (Lexical, Markdown/Shiki, Monaco/PDF/Mermaid chunks, full session DOM) | ~90–130 MiB | `mountClient(ctx, host)` boots the entire Oracle web app even when GPUI is drawing the UI |
| 3. **Compositing IOSurfaces / Metal backing stores** (full-window Retina `2x` RGBA16/RGBA8 layers + `backdrop-filter` / `will-change` tiles) | ~35–55 MiB | Full-window `2560x1600 @2x` transparent backing store + GPU process tile cache (~16–32 MiB per full-screen layer) |
| 4. **WebCore decoded image / font / HTTP memory cache + BackForwardList** | ~25–45 MiB | Default WebKit desktop cache model (`DocumentBrowser`) retains decoded bitmaps, glyphs, and page snapshots |
| 5. **JSC JIT executable memory + GC headroom** (DFG/FTL JIT code + nursery/old-space slack) | ~30–50 MiB | WebKit JSC lazily grows heap and never shrinks aggressively without memory pressure signals |

### Breakthrough Levers & Estimated Savings

| Lever | Mechanism | Est. Saving | Confidence |
|---|---|---:|---|
| **L1.1 — Single `OVERLAY_VIEW` + shared `WKProcessPool`** | Delete all `SURFACE_PAGE` WebViews and `index_overlay_native.rs`; run 1 WebContent process total | **-120 to -160 MiB** | **High (95%)** |
| **L1.2 — Slim Anchor Mode (State 0/1)** | When `mutated_regions == []`, do **not** call full `mountClient(ctx, host)`. Mount a `< 50`-node DOM skeleton of the ~15 canonical `[data-slot=*]` / `[data-composer-*]` anchors + Cordis `slots` registry + `index-inject`. Hydrate a region's Oracle React subtree **only** if that specific region enters State 2 | **-80 to -110 MiB** | **High (85%)** |
| **L1.3 — Explicit WebKit cache & feature diet** | Disable `backForwardList` (`0` pages), disable `allowsBackForwardNavigationGestures`, disable `mediaTypesRequiringUserActionForPlayback` preloading, set `suppressesIncrementalRendering = false`, strip unused Oracle font faces inside `gpui-bridge.ts` (GPUI renders text, not WebKit, in State 0/1) | **-20 to -35 MiB** | **High (85%)** |
| **L1.4 — Tight IOSurface / layer discipline** | Never put `will-change: transform` or `backdrop-filter` on full-viewport wrappers; clip non-fullscreen plugins to their actual bounds so CoreAnimation allocates small tiles instead of a 32 MiB full-screen surface | **-15 to -30 MiB** | **Medium-High (75%)** |
| **L1.5 — Periodic idle GC / memory-pressure trim** | On window hide/occlusion or after 30 s idle, clear detached image caches and trigger WebKit's low-memory handler (`_setMemoryFootprintLimit` / `window.gc` / releasing offscreen canvas buffers) | **-15 to -25 MiB** | **Medium (65%)** |
| **L1.6 — Zero-WebKit fast path** | When all enabled plugins are Tier 0/1 or Bucket A, spawn **0 `WKWebView`s** | **-368 MiB (to 0 MiB)** | **High (99%)** |

**Honest floor:** A single macOS `WKWebView` process trio (WebContent + GPU + Networking) has an **irreducible OS floor of ~65–85 MiB** on macOS 15+ even on `about:blank` + React/Cordis. Therefore:
- **State 0 (Tier 0/1/A only):** **0 MiB WebKit** (beating every web/Electron app by >300 MiB).
- **State 1 (Slim Anchor Mode + 1 `OVERLAY_VIEW`):** **~95–125 MiB** realistic achievable floor (**High confidence**).
- **State 2 (full Oracle React region hydrated + WebGL wallpaper underlay):** **~145–210 MiB** realistic floor; getting **< 120 MiB** with WebGL + State 2 simultaneously is **unlikely** without WebKit's GPU process alone taking ~45–60 MiB for GL textures.

---

## Wall 2 — State 2 Speed (DOM-Twin Region vs Native GPUI)

### What It Is & Why It Is Hard
When a plugin destructively rewrites/restyles a shell region (e.g., `dsh-better-sidebar` restructuring session rows into folders, `dsh-codex-ui` restyling composer/chat, `dsh_vim` driving `[contenteditable="true"]`), State 2 hands that specific region's paint + input to its genuine Oracle DOM twin inside `OVERLAY_VIEW`.
**Brutal honesty:** A State 2 DOM-twin region **cannot exceed WebKit's native engine speed** for that specific region — it IS WebKit rendering HTML/CSS/JS. Its theoretical ceiling is **matching the fastest possible Safari/WebKit web app** (60–120 Hz ProMotion scroll, ~8–16 ms keystroke-to-paint latency, CoreText subpixel/grayscale text), **not** beating GPUI Metal text/layout inside that mutated region.

### Where the Extra Overhead Comes From (and How to Eliminate It)
1. **Focus / responder handoff cost (~1–4 ms per focus switch):** Switching `NSWindow.makeFirstResponder` between GPUI's `NSView` and `WKWebView` when clicking from a State 0 native composer into a State 2 sidebar.
2. **State sync latency (GPUI <-> WebView):** If a State 2 sidebar clicks a session, waiting for HTTP round-trips or 250 ms polling adds 50–250 ms of sluggishness.
3. **Scroll/resize tearing:** If GPUI resizes the sidebar split-pane and sends new bounds asynchronously, the State 2 DOM twin lags by 1–2 frames (`8–16 ms`) during live drag-resize.

### Breakthroughs (Zero Stale Content)
- **Zero-hop IPC (`WKScriptMessageHandler` + direct Rust Host `$events` push):** Clicking a session in a State 2 sidebar posts `{ type: "selectSession", id }` synchronously via `dshBridge` (< 0.3 ms) directly into GPUI's `Hero` state, triggering GPUI's native SQLite read immediately — **faster than Oracle web** because the conversation region is still native GPUI!
- **Atomic `CATransaction` resize sync:** Update `OVERLAY_VIEW`'s `NSView` frame and CSS custom properties inside the same `CATransaction` / `CVDisplayLink` tick as GPUI's Metal present, eliminating 1–2 frame drag-resize lag.
- **Keep State 2 surgical (per-region, never whole-window):** If `dsh-better-sidebar` takes over `sidebar`, **only** `sidebar` is State 2; `conversation` (longest scroll list, highest FPS demand) and `composer` (lowest keystroke latency demand) stay **100% native GPUI**.
- **Pre-hydration without stale content:** Do **not** cache rendered HTML frames. Instead, keep the State 2 region's React component tree mounted and subscribed to the live Rust Host event stream so switching sessions renders fresh data in 1 React commit (~2–5 ms) with zero remount cost.

**Honest confidence:** **High (90%)** that State 2 matches or beats Oracle web (and keeps untouched regions at GPUI 120 fps); **0% confidence** that a State 2 WebKit region itself can beat native GPUI Metal inside that same region — that's why shrinking State 2's blast radius to per-region (and promoting clean plugins to Tier 1 JSC) is essential.

---

## Wall 3 — State 1 Compositing (Transparent Overlay @ 120 fps)

### What It Is & Why It Is Hard
On a 120 Hz ProMotion Mac, total frame budget is **8.33 ms**. Every time GPUI scrolls the chat or resizes the window while `OVERLAY_VIEW` sits on top:
1. **GPU overdraw / alpha blending:** A full-window transparent `WKWebView` forces WindowServer/CoreAnimation to composite WebKit's IOSurface over GPUI's `CAMetalLayer` every frame GPUI redraws (~0.3–1.2 ms GPU time on Apple Silicon; ~2–5 ms on software/VM GPU).
2. **Per-frame `syncLayoutRects` bridge thrashing:** Calling `evaluateJavaScript` during a 120 Hz scroll or resize will drop frames instantly (each `evaluateJavaScript` round-trip crosses XPC -> WebContent -> main thread, ~0.5–3 ms).
3. **`hitTest:` staleness / event latency:** Checking pointer coordinates against a stale rect list causes missed clicks on popovers or accidental dead zones over GPUI's scroll view.

### Breakthroughs
- **Decouple scroll from WebKit entirely:** Only send `syncLayoutRects` when **shell region bounds change** (window resize, sidebar toggle, rightbar toggle, composer height change) — **never** on chat scroll! During 120 fps chat scroll, `OVERLAY_VIEW` receives **0 IPC messages** and composites a static cached CoreAnimation IOSurface at `< 0.5 ms` GPU cost.
- **Dirty-rect / zero-paint idle guarantee:** When no plugin animation is running, `OVERLAY_VIEW` draws **0 frames/sec** (CoreAnimation reuses the existing IOSurface while GPUI scrolls at 120 fps underneath).
- **Sub-millisecond native `hitTest:`:** Store the pushed interactive plugin rects in a flat Rust/ObjC `Vec<CGRect>` (typically 2–20 rects). `WKWebView.hitTest:` does a pure in-process CGRect point-in-rect loop (**< 50 nanoseconds**, zero XPC, zero JS) and returns `nil` immediately for all points outside plugin elements, letting GPUI receive mouse/wheel/trackpad events natively at full 120 Hz.
- **Coalesce resize sync to 1 message per display tick (`CVDisplayLink`):** Never flood XPC with multiple rect updates per frame.

**Where 120 fps STILL breaks (honest callout):**
- If a plugin runs a heavy **60 fps `<canvas>` / WebGL / CSS `backdrop-filter: blur(20px)` animation** over the full viewport (e.g., `dsh-wallpaper-engine` live video/shader + snow particles), GPU fill-rate on low-end Macs or VMs will cap at **60 fps** (or lower on software-rendered VMs). Mitigation: automatically throttle/pause `UNDERLAY_VIEW` and non-focused animations during active GPUI scroll/typing (optional smoothness governor) and when window is occluded.

**Honest confidence:** **High (90%)** for 120 fps native scrolling under static/lightweight State 1 overlays on Apple Silicon; **Medium (60%)** under continuous full-screen WebGL/blur animations.

---

## Wall 4 — Startup (`<= 280 ms` Cold `input.ready` + Perceptually Instant Overlays Without Daemon/Stale Cache)

### What It Is & Why It Is Hard
- **Hard physics:** Cold `WKWebView` XPC process launch (`WebContent` + `GPU` + `Networking`) takes **~180–350 ms on physical Apple Silicon** and **~800–1,200 ms on this VM**.
- If `input.ready` or `content.live` waits for `WKWebView` or Node, hitting `<= 280 ms` cold `input.ready` and `<= 380 ms` cold `content.live` is **physically impossible**.
- Conversely, if we wait until *after* `content.live` (380 ms) to even *start* `WKWebView`, overlays don't appear until `380 + 350 = 730 ms` (or `1.5 s` on VM) — a visible pop-in!

### Breakthrough: Parallel Non-Blocking Prewarm + Zero-Shift Frame-1 Reservation (No Daemon, No Stale Cache)
1. **Strict critical-path separation:**
   - **Main thread (`t = 0 ms`):** Open GPUI Metal window, read `~/.dsh/profiles/<profile>/plugin-tier-index.json` (`< 1 ms`), apply **Tier 0** theme tokens/fonts/static wallpaper directly in Rust, pre-reserve exact `last_measured_rects` for visible slots, focus native composer -> **`input.ready <= 280 ms`**.
   - **Tokio background thread (`t = 0 ms`):** Rust Host opens SQLite directly (`session/list` + first-page `session/events`, zero Node) -> **`shell.live <= 320 ms`**, **`content.live <= 380 ms`**.
2. **How to make overlays appear without perceptible delay (no daemon, no stale cache):**
   - **At `t = frame.first.presented` (immediately after Frame 1 paints, ~120–160 ms — NOT waiting for `content.live`!):** If `plugin-tier-index.json` has `has_any_tier2_* == true`, spawn `OVERLAY_VIEW` off-critical-path on a lower-priority dispatch block **without stealing first-responder focus**, using **`WKWebsiteDataStore.default()`** (persistent disk JS bytecode + HTTP cache, busted by `?rev=`).
   - **Local bundle serving from Rust (`host/webserver`) without waiting for Node:** Serve `/gpui/plugin-runtime.html` and all `dsh.client` JS/CSS bundles straight from the Rust static asset server (reading pre-built `plugins-boot.json` / disk paths directly from `plugin-tier-index.json`)! Today, `gpui-bridge.ts` blocks on `fetch('plugins-boot.json')` which waits on Node! Serving `plugins-boot.json` + plugin client JS from Rust cuts **~800–2,000 ms** off overlay time-to-visible!
   - **Result:** On physical Apple Silicon, `OVERLAY_VIEW` starts at `t ≈ 140 ms`, hits disk bytecode cache + Rust local asset server, and fades in at **`t ≈ 320–420 ms`** — right alongside `content.live` with **zero layout shift** and **zero blocking of `input.ready`**.
3. **Why this is NOT a daemon and NOT stale cache:**
   - Zero background processes survive app quit.
   - Zero cached HTML/pixels/session rows — every frame is freshly executed from live SQLite + live plugin JS. Only WebKit's standard V8/JSC bytecode compilation cache (`WKWebsiteDataStore.default()`) and `NODE_COMPILE_CACHE` persist across runs.

**Honest confidence:** **High (90%)** on physical Apple Silicon (`input.ready <= 250 ms`, `content.live <= 350 ms`, overlays live by ~400 ms); on this VM, OS/AppKit + virtualized GPU adds ~100–200 ms to cold process spawn and ~600–800 ms to WebKit XPC bring-up (must report VM vs physical Mac numbers separately).

---

## Wall 5 — The 500-Plugin Wall (Honest Physics Verdict & Required Architecture)

### The Brutal, Honest Math: Can 500 Plugins Simultaneously Mount Live in One `WKWebView` + Node?
**NO. That is physically impossible on any browser engine or JS runtime.** Here is the exact math if you naively mount all 500 installed plugins eagerly at launch:

| Resource | Naive Eager 500 Plugins | Why It Collapses |
|---|---:|---|
| **WebKit JS parse + eval** (assuming ~370 of 500 have `dsh.client`, 74% scan rate, avg 80 KB JS each = ~30 MB JS) | **~1.5–4.0 s CPU** + **250–450 MiB JS heap** | Single-threaded WebContent main thread freezes; exceeds `< 150 MiB` budget by 3x |
| **Overlay DOM size** (370 UI plugins × avg 40 DOM nodes = ~15,000 live DOM nodes + 230 `<style>` tags + 70 `MutationObserver`s) | **15,000+ DOM nodes, 70 observers firing O(N×M)** | Every DOM mutation triggers 70 observers -> style recalc + layout thrash drops FPS to `< 20 fps` |
| **State 2 escalation frequency** | With 500 random plugins, **~100% probability** every region (`sidebar`, `composer`, `conversation`, `rightbar`) has at least one State 2 mutator -> entire app falls back to WebKit | Defeats native GPUI completely |
| **Node Cordis boot** (500 plugins × ~30–100 ms `import()` + `apply(ctx)`) | **15–50 seconds** + **600–1,200 MiB V8 heap** | Complete startup & memory collapse |
| **Classification / `plugin-tier-index.json` size** | 500 plugins × ~1.5 KB JSON = **~750 KB** | **NOT a bottleneck** (`serde_json` parses 750 KB in **~1.5–3 ms**, or **< 0.2 ms** in `rkyv`/bincode!) |

### The Architecture That ACTUALLY Makes 500 Installed Plugins Hold Startup, Memory & 120 fps

At 500 plugins, **installed != mounted != running**. Only plugins whose surface or capability is **currently visible or invoked** may execute:

1. **Binary / Zero-Copy Index (`plugin-tier-index.rkyv` or compact JSON, `< 0.5 ms` at 500 plugins):**
   - Pre-indexed by `(surface_visibility, slot_id, route_prefix, command_id, tool_name, model_provider)` at install time. Launch reads ONLY the `~5–15` plugins relevant to the **currently visible opening screen** (O(visible), strictly O(1) vs 500 installed).
2. **Strict Visibility-Gated Lazy Mounting (The 500-Plugin Breakthrough):**
   - **Non-visible slots (`settings.section`, `plugins.bundle.config`, `sidebar.right.pane.tab` when closed, `conversation.chat.node` for offscreen messages, command palette plugins):** **ZERO JS imported, ZERO DOM mounted** until the user actually opens Settings, switches to that right-pane tab, or scrolls that surface into view!
   - From our 29.6K scan, the #1 slot by far is `settings.section` (**6,382 repos**), followed by `plugins.bundle.config` (**1,563**), `sidebar.right.pane.tab` (**1,533**), `plugins.row.config` (**715**), `settings.*` (**2,692+**). Over **65% of all UI plugins only render inside closed drawers/tabs/settings** — at 500 installed plugins, typically only **5–20 plugins** actually own pixels on the opening screen!
3. **Offscreen Suspension & Unmount LRU (Memory Ceiling Enforcement):**
   - When a user closes Settings or switches away from a right-sidebar plugin tab, **unmount its React subtree and release its canvas/WebGL contexts** after a short grace period (e.g. 15 s LRU cap of max `K = 8` active non-pinned Tier 2 plugin surfaces).
   - Freeze `requestAnimationFrame` / `setInterval` timers for hidden/offscreen plugin containers (per-plugin `AbortController` + scoped timer wrapper in `gpui-bridge.ts`).
4. **Per-Plugin MutationObserver & Style Isolation:**
   - Coalesce DOM observation into **one** shared `MutationObserver` multiplexer in `gpui-bridge.ts` instead of 70 independent observers.
   - Scope plugin stylesheets and warn/conflict-resolve when >1 plugin tries to destructively take over the **same** State 2 region (two plugins both rewriting `[data-slot="sidebar"]` conflict in Oracle too; give users explicit per-region priority ordering in the Plugins UI).
5. **Lazy On-Demand Node Plugin Activation (Per-Capability, Not All-500-at-Once):**
   - When Node wakes for a tool call, model provider, or `/wallpaper-engine/*` HTTP route, activate **ONLY the owning plugin (and its Cordis `inject` closure)** from `plugin-tier-index` — **never** `apply()` all 500 Node plugins on first turn!
6. **Honest Memory Ceiling at 500 Plugins Installed:**
   - **Startup (`input.ready` / `content.live`):** **Identical to 0 plugins (`<= 280 ms` / `<= 380 ms`)** — **High confidence (90%)** with binary index + visibility-gated mounting + lazy per-capability Node activation.
   - **Memory with 500 installed, ~10–15 visible on opening screen:** **<= 220–260 MiB total** (`<= 45 MiB` GPUI + `<= 30 MiB` Host + `<= 140 MiB` WebKit + `0 MiB` Node idle) — **High confidence (80%)**.
   - **Memory with 500 plugins ALL simultaneously painting on the opening screen at once (pathological stress test — e.g. 500 simultaneous `shell.overlay` mascots/WebGL widgets):** **Physically impossible under 300 MiB** (500 active JS closures + 500 canvas/DOM subtrees will exceed 400–600 MiB in any engine, including Chrome/Oracle). Honest cap: enforce a configurable active-overlay budget + LRU suspension for offscreen/occluded overlays.

---

## Wall 6 — Expanding the JSC Tier (`dsh-client-plugin-tree`) to Shrink WebKit Population

### What It Is & Why It Matters
Today's scan shows **Bucket C (6,047 repos, 20.5% raw / 6.35% star-weighted)** is immediately JSC-eligible, while **Bucket D (16,065 repos, 54.5% raw / 71.2% star-weighted)** falls back to WebKit. Every plugin we pull out of Bucket D into Tier 0/1 shrinks WebKit usage — and for users whose stack becomes 100% Tier 0/1, WebKit RSS drops to **0 MiB**.

### Which Bucket C AND Bucket D Patterns Can Be Absorbed into Tier 0 / Tier 1 JSC

| Current Bucket & Pattern | Scan Count | How to Absorb into Tier 0 / Tier 1 (No WebKit) | Est. Market Pull-In | Confidence |
|---|---:|---|---|---|
| **Bucket B + Token CSS** (`:root` vars, fonts, colors, static wallpaper) | 67 pure + 1,745 token-only | Install-time CSS AST extractor -> Tier 0 GPUI `Theme` + native `gpui::img` wallpaper | **+1,800 repos** (partial/full) | **High (95%)** |
| **Bucket C Clean React Slots** (`conversation.input.*`, `sidebar.footer.action`, `settings.section`, `shell.overlay` badges) | **6,047 repos (20.5%)** | React-to-GPUI reconciler in `dsh-client-plugin-tree` supporting `div/span/button/input/img/svg/a` + flexbox/grid/tailwind CSS subset + `localStorage` shim (backed by Rust SQLite) | **+5,000–6,000 repos** | **High (85%)** |
| **Bucket D "Fake D" — Self-Scoped `<style>` / `body.append` Floating Text / Badges** (many D plugins only call `document.createElement('style')` to style *their own* component or append a plain text/badge overlay to `document.body`!) | **~4,000–6,000 of Bucket D** | 1) Compile self-scoped plugin `<style>` rules (class selectors matching only the plugin's own JSX) into GPUI style props at install time. 2) Provide a native GPUI `FloatingOverlay` primitive in JSC that intercepts simple `document.body.append(div)` (text/badge/icon/fixed-position, no canvas/WebGL/host-DOM query) and renders it natively in GPUI! | **+3,000–5,000 repos** | **Medium (65%)** |
| **Bucket D Simple `querySelector` Anchor Injection** (e.g., `dsh-status-rotator` injecting a text span into `[data-slot="conversation.composer.bar"]`) | **~1,000–2,000 of Bucket D** | Map known read-only/append-only `[data-slot="..."]` targets in the JSC shim directly to the corresponding native GPUI slot! | **+1,000 repos** | **Medium (60%)** |
| **True Irreducible Bucket D** (`webwallgl`, Three/Pixi/Live2D, `<canvas>`, `<video>`, `<iframe>`, Monaco/CodeMirror, arbitrary CSS selectors `:hover`/`::before`/`backdrop-filter`, destructive State 2 DOM rewrites) | **~6,000–8,000 repos** (incl. top-starred heavyweights) | **Stay in Tier 2 `OVERLAY_VIEW` / `UNDERLAY_VIEW`.** Never try to reimplement WebGL/HTML5/CSS3 in Rust. | Stays Tier 2 | **High (99%)** |

**Net potential:** Expanding Tier 0 + Tier 1 with self-scoped CSS compilation + `localStorage` shim + simple `body.append` / `[data-slot]` interception can pull **~40–55% of all UI plugins** (including many popular "Fake D" plugins) completely off WebKit into 120 fps native GPUI/JSC (~9 MiB total), while Tier 2 guarantees 100% compatibility for the irreducible WebGL/DOM/editor tail.

---

## Wall 7 — Node Backend (Wake Cost, Active Memory, Idle Teardown)

### Measured Today (`HOST-MEMORY-DISSECTION.md`)
- Bare Node worker: **~193 MiB**; full cohort: **~301–350 MiB** (of which **128 MiB** is V8 `new_space` semi-space allocation alone; live heap is only **55–69 MiB**).
- Cold Cordis boot: **~822 ms to 3.1 s** (174 legacy rows including 69 `dsh-client-*` web rows, serial `import()`, O(n^2) loader-entry re-serialization, random temp worker path killing compile cache).

### Breakthroughs & Targets
1. **Never on launch path:** Rust Host serves `session/list`, `session/events`, static frontend, `plugins-boot.json`, and plugin static assets with **0 Node process**.
2. **Wake-up `<= 150 ms`:**
   - Drop 69 `dsh-client-*` web rows from Node boot.
   - Fix O(n^2) serialization in `activate_with_bridge_provider` + skip double-import `inspect_plugin` via manifest `inject`.
   - Stable worker path + persistent `NODE_COMPILE_CACHE` + **V8 userland startup snapshot** (`node --build-snapshot`) for Cordis core (~40–80 ms ready).
   - **Per-capability lazy plugin activation:** Only `import()`/`apply()` the specific plugin(s) needed for the triggered turn, tool, model, or HTTP route prefix (mandatory for 500-plugin scaling).
3. **Active RSS `<= 110 MiB`:** Pass `--max-semi-space-size=4` (cuts 128 MiB V8 `new_space` -> ~8 MiB, saving ~115 MiB immediately) + `--max-old-space-size=256`.
4. **Idle Teardown to `0 MiB`:** Track active leases (in-flight turns, open plugin WebSockets, active `schedule` timers, pending HTTP requests). After 5 min with 0 active leases, cleanly shut down the Node worker (`0 MiB` idle RSS); next demand respawns in `<= 150 ms`.

**Honest confidence:** **High (90%)** on `<= 150 ms` warm wake-up, `<= 110 MiB` active RSS, and `0 MiB` idle teardown.

---

## Wall 8 — The Unknowns (What We Have NOT Measured Yet That Could Sink Us)

Brutal honesty on the 7 unmeasured risks that must be benchmarked early before committing to downstream work:

1. **Exact `footprint` breakdown of 1 Slim-Anchor `WKWebView` on macOS 15+:** We measured 368 MiB for the current multi-WebView/full-Oracle embed, NOT yet 1 single `OVERLAY_VIEW` in Slim Anchor Mode. If Apple's `WebKit.GPU` + `WebContent` baseline for a transparent full-window Metal-backed `WKWebView` is > 130 MiB even on an empty page, `< 120 MiB` is physically unachievable and our real floor is `~140–160 MiB`. **Measure immediately after Stage 2.**
2. **`WKWebView` `hitTest:` edge cases with macOS trackpad gestures, IME (Chinese/Japanese input), and drag-and-drop:** Overriding `hitTest:` on `WKWebView` can break `NSTextInputClient` IME candidate windows inside State 2 composers or drag-and-drop file drops onto GPUI if not tested explicitly with macOS Pinyin IME and Finder file drops.
3. **Dynamic / obfuscated plugin code evading install-time static classification:** A plugin that constructs `document['query' + 'Selector']` or loads remote JS at runtime will be misclassified at install time. **Mitigation:** Runtime auto-escalation in `gpui-bridge.ts` (`MutationObserver` + `CSSStyleSheet` + Tier 1 error bailout) MUST be authoritative and write back the upgraded classification to `plugin-tier-index.json` on first run.
4. **Multi-plugin State 2 collisions at 500 plugins:** Two popular plugins both mutating `[data-slot="sidebar"]` (e.g., `dsh-better-sidebar` + `dsh-sidebar-fold`) or both injecting full-screen wallpapers. Even Oracle has race conditions here, so we need deterministic load order + conflict surfacing without crashing `OVERLAY_VIEW`.
5. **Serving `plugins-boot.json` & plugin client bundles purely from Rust (without Node):** Some plugins dynamically generate client routes or config via `cordis.patch.yml` / server `apply(ctx)` hooks. We haven't measured what % of the 29.6K repos require dynamic Node-generated client config vs static `package.json` `dsh.client` bundles (scan showed `0` used `!!js` in `cordis.patch.yml`, which is very encouraging, but dynamic `webServer` bootstrap endpoints still exist).
6. **VM vs Physical Apple Silicon skew:** All current cold startup numbers (`158 ms` warm, `3.1 s` cold, `~1 s` WebKit bring-up) are from a virtualized macOS VM with virtualized GPU and slower XPC spawn. We have NOT yet verified our numbers on a physical M-series Mac (where `input.ready` and WebKit bring-up will be much faster, but 120 Hz ProMotion compositing pressure is 2x higher).
7. **Node `node --build-snapshot` compatibility with ESM + Cordis + native `.node` addons:** V8 startup snapshots have strict restrictions on ESM module graphs and native addons (`node-addon-system`, `better-sqlite3`). If `node --build-snapshot` fails on Cordis's ESM graph, our fallback is `NODE_COMPILE_CACHE` + bundled single-file Cordis core (`esbuild`/`tsdown`), which still hits `~120–180 ms` wake-up.

---

## Compounding Execution Order (Maximum Leverage per Stage)

Execute strictly in this order — each stage unlocks and compounds the next:

1. **First — Stage 0 + Stage 1 (Install fixes + Binary/Per-Slot/Per-Region `plugin-tier-index`):** Unblocks real-plugin testing and gives every downstream stage O(1) visibility-gated metadata for 500 plugins.
2. **Second — Stage 2 (Single Shared `OVERLAY_VIEW` + `UNDERLAY_VIEW` + 3-State Per-Region Bridge + `index-inject` unification + delete "Unsupported" badge):** Immediately hits **100% Oracle parity** AND simultaneously deletes N+2 extra WebViews (cutting WebKit RSS by ~120–160 MiB on day one!).
3. **Third — Stage 3 (Node off critical path + Rust-served `plugins-boot.json` + lazy per-capability Node wake-up + `NODE_COMPILE_CACHE`/snapshot + idle teardown):** Cuts cold `content.live` from **3.1–3.5 s -> <= 380 ms**, makes **0 vs 500 plugins O(1)**, and drops idle Node RSS to **0 MiB**.
4. **Fourth — Stage 4 (Slim Anchor Mode + WebKit `< 120 MiB` diet + GPUI `<= 45 MiB` + Host `<= 30 MiB` + `--max-semi-space-size=4` + Offscreen LRU Suspension):** Locks in **1.6x–4x memory domination** over `opencode-rune` and enforces the 500-plugin memory ceiling.
5. **Fifth — Stage 5 (Tier 0 Native Hoist + Tier 1 `dsh-client-plugin-tree` JSC Reconciler + "Fake D" absorption + auto-bailout):** Pulls **40–55% of UI plugins** completely off WebKit into Frame-1 120 fps native GPUI/JSC (`0 MiB` WebKit for clean stacks).
6. **Continuous — Verification Gates & Unknown Falsification:** Immediately after Stage 2, run `footprint`/`vmmap` on Slim Anchor Mode (Unknown #1) and test Pinyin IME + trackpad scroll + file drop through `hitTest:` (Unknown #2); after Stage 3, run canonical 0-vs-50-vs-500 cold/warm benchmarks against `opencode-rune`.
