# DeepSeek Harness GPUI Rewrite

English | [中文](README.zh.md)

> **Work in progress:** this repository is an experimental native Rust rewrite of [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness). It is **not yet a complete or drop-in replacement**. Expect incomplete features, breaking changes, unstable behavior, and rapid iteration while implementation, integration, and parity validation continue. There is no signed or packaged release yet.

## What this is

DeepSeek Harness is an open-source agent harness built on an everything-is-a-plugin architecture (Cordis). It ships as an Electron-style TypeScript/React application — the "oracle" — where the entire UI is a web app and every feature, down to the chat composer, is a plugin.

This repository is a ground-up rewrite of that product in **native Rust**, driven by a simple observation: the oracle's architecture makes it permanently slow and heavy. Every pixel is DOM. Every plugin executes in one shared web runtime at full cost, always. Startup scales with plugin count. Memory is hundreds of megabytes before you type a word. The rewrite's thesis is that you can keep the entire product — every feature, every plugin, every pixel of behavior — while running most of it at native speed, and you can prove it with measurements rather than claims.

The end goal is a native application that is **indistinguishable from the oracle in capability and behavior, and decisively better in every measurable dimension**: startup time, input latency, memory footprint, idle CPU, and scaling with plugins.

## The product plan

- **Native Rust backend** for sessions, agents, tools, workflows, subagents, skills, persistence, terminals, workspace files, models, providers, settings, accounts, permissions, and plugin orchestration. The backend owns the agent loop, the session event log, and the wire protocol that all clients share.
- **Native GPUI desktop application** targeting pixel-for-pixel and behavior-for-behavior parity with the original desktop UI: icons, fonts, themes, locales, keyboard/mouse behavior, Settings, More, General, model/provider settings, agent presets, built-in plugins, branching, transcript usage popovers, workspace surfaces, terminals, browser panes.
- **Rust browser web UI** compiled to WebAssembly and served by a Rust Axum backend — the same wire protocol, the same sessions, the same agent loop, in a browser tab.
- **No Electron shell in the shipped product.** The original TypeScript tree is present only temporarily as the migration oracle.

## The plugin problem, measured

The hardest part of this rewrite is not the shell — it is plugins. DeepSeek Harness's everything-is-a-plugin architecture means the product *is* its plugin surface, and the third-party market is large and wild. Rather than guess what plugins need, the entire market was downloaded and analyzed: **29,657 catalog repositories, 29,454 fully inspected (99.96% of total stars), 203 dead or private**. Every repo was classified by what its code actually does. This is what the market really looks like:

| Bucket | What the plugin does | Share of repos | Share of stars |
|---|---|---|---|
| A — pure backend | Tools, models, agents, channels — no UI | 24.7% | 20.7% |
| B — token themes | CSS variable overrides only | 0.2% | 1.8% |
| C — clean slot UI | React components in declared slots | 20.5% | 6.4% |
| D — raw DOM / host hacks | querySelector, index-inject, MutationObserver, canvas, WebGL, iframe, direct body manipulation | **54.5%** | **71.2%** |

The detail matters because it destroys naive plans. Selector-targeting CSS appears in **46.4% of all repos**. 13,707 plugins append directly to `document.body`/`head`. 9,767 use `querySelector`. 7,174 read `getBoundingClientRect`. 4,140 run a `MutationObserver`. 6,804 use `localStorage`. 1,834 use canvas, 524 use WebGL, 553 inject iframes. The most popular plugin slots in the market are `settings.section` (6,382 plugins), `shell.overlay`, `sidebar.panellist`, `sidebar.footer.action`, `conversation.input.dock`, and `conversation.view`.

Conclusion the architecture is built on: **the DOM is not an edge case — it is the market.** Any design that only supports clean React slots abandons the majority of what users actually install. The full data is in [MARKET-SCAN-REPORT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-SCAN-REPORT.md).

## The plugin architecture: three render tiers, three ownership states

### Install-time classification

Every plugin is dissected **once, at install time**, by a static classifier that reads its source and decides which mechanisms it uses: which slots it mounts into, whether it injects into the document root, whether it uses raw DOM APIs, whether its CSS is token-only or selector-targeting, whether it uses canvas/WebGL/iframe, whether it can run without a real DOM at all. The verdict is written into a zero-copy binary index (`plugin-tier-index`) that the launcher memory-maps and reads in **under 0.5ms** — so at startup nothing is scanned, parsed, or analyzed, no matter how many plugins are installed. The classifier also detects **"Fake D"** plugins: ones that look DOM-heavy at a glance but actually only use patterns that can be served natively, pulling them off the web runtime entirely.

### Three render tiers

1. **Native hoisting (tier 0).** Static content — themes, wallpapers, fonts, icons, token-only skins — never executes as code at runtime at all. It is extracted at install time into flat data the native GPUI renderer reads directly. A wallpaper or theme applies in frame 1 of startup, before any plugin runtime exists, at zero cost.

2. **JSC-native slots (tier 1).** Clean React slot plugins execute in JavaScriptCore — a real JS engine, not a browser — with their component output rasterized into native GPUI surfaces. No DOM, no WebKit process, no compositor. With a small set of shims (self-scoped `<style>` compilation, a `localStorage` shim, simple append interception), the audit projects roughly **40–55% of UI-visible plugins** can be served this way — true native rendering at true native speed.

3. **Embedded oracle bridge (tier 2).** Plugins that genuinely need a DOM get a real one: the genuine oracle client code executes inside **one shared, window-sized, transparent WebKit overlay** composited pixel-aligned over the native shell. This is the critical design decision: it is not a reimplementation or an approximation of plugin behavior — it is the oracle's own code running, so behavior is oracle-identical by construction. Injection scripts, MutationObservers, selector CSS, canvas, WebGL — everything the market does works because it runs in the same environment the market was written for.

### Three-state per-region ownership

The shell is not all-or-nothing. Each region — sidebar, composer, header, conversation view — independently picks one of three ownership states, decided per plugin configuration:

- **State 0 — untouched:** pure native GPUI. No web runtime exists at all. 120fps native scrolling, native text rendering, native input. This is the common case and the speed no web app can ever match.
- **State 1 — additive overlays:** the region stays native, and plugin content (mascots, floating status text, glyph decorations, injected widgets) composites on top at synced geometry. Cost is memory for the shared overlay, not speed — compositing one mostly-transparent layer is nearly free on the GPU.
- **State 2 — destructive mutation:** a plugin that rewrites the region's DOM (sidebar rewrites, deep UI overhauls) causes *only that region* to hand its pixels to the live oracle DOM inside the overlay. That region degrades to web-grade — which is exactly the quality the oracle delivers everywhere, always, for every user — while everything else stays native. You never go below oracle. If a plugin literally rewrites everything, the worst case is the whole app at oracle quality: full correctness, zero native advantage, never worse than what users have today.

### Installed ≠ mounted ≠ running

The 500-plugin scaling bar is met by strict laziness. Eagerly mounting 500 plugins is physically impossible (tens of megabytes of JS, tens of thousands of DOM nodes, 15–50 seconds of boot, 600–1200MB of RAM). Instead: plugin UI behind closed panels does not exist until opened; offscreen plugin surfaces are unmounted on an LRU and their animation frames suspended; backend plugins' Node side loads per-capability on first use. The result: **500 installed plugins with ~10–15 visible at once cost the same as 15 installed** — constant startup, bounded memory.

## Performance engineering

Every performance claim in this project is measured in the packaged application, not asserted. An independent cold-start baseline is committed to the repo, and measurements are verified externally rather than self-reported by the implementer. The targets, measured against opencode-rune (the closest comparable product) and the oracle:

| Metric | Target | opencode-rune | Status |
|---|---|---|---|
| Cold start to input-ready | ≤ 280ms | 557ms | 272ms measured on the current build |
| Warm start to input-ready | ≤ 150ms | 477ms | in verification |
| Idle memory (total) | ≤ 195MiB | 300–430MiB | diet mid-implementation |
| Active memory (with overlays) | ≤ 260MiB | — | single-WebContent consolidation landed |
| Startup scaling with plugins | constant | — | tier index reads in <0.5ms |

The cold-start budget decomposes honestly: ~280ms of dynamic linking and binary fault-in that is largely fixed cost, then Metal shader compilation, font loading, and runtime bring-up. The five levers being implemented: the Node.js plugin host is 100% off the cold path (nothing waits for it; it warms in the background); the host plane moves in-process into the main binary instead of a second 45MB executable cold-faulting in parallel; WebKit is lazy-dlopened after frame 1 with pre-compiled shader libraries; a 100ms bootstrap polling loop is replaced with event-driven wakeup; and the plugin overlay spawns strictly after the first presented frame, with geometry reserved from frame 1 so nothing reflows — content simply appears in place.

## Memory engineering

The hard product target is a base/light-use native application below **150 MiB RSS** with no uncontrolled growth:

- bounded host history and request residency;
- bounded persistence, cold search, indexing, and rebuild work;
- bounded transcript, terminal, catalog, scrollback, media, and diagnostic memory;
- byte-based stream backpressure with cancellation propagation;
- supervised process-tree ownership, cleanup, shutdown, and interrupted-session recovery;
- no production polling loops, no idle CPU burn;
- WebKit memory under a hard cap, including **Slim Anchor Mode**: when no plugin region is in State 2, the full oracle React client does not mount at all — the overlay serves only what plugins actually injected, cutting the dominant share of the web runtime cost.

The WASM engine demonstrates the discipline in miniature: the browser client boots at ~14MiB of linear memory with **zero bytes of growth across 300 repaints**, under a 4MiB glyph-atlas cap exercising real LRU eviction (5,138 tiles) without leaking. Memory efficiency is proven in artifacts, not asserted in prose.

## Correctness engineering: the zero-bug mandate

An exhaustive audit — every one of the 136 source files in the native app, host, and web bridge, 83,696 lines — produced the committed [ZERO-BUG-MANDATE-AUDIT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md): 28 concrete defects with file, line, severity, and fix direction, being executed in severity order. The audit caught real classes of bugs: a multibyte string panic reachable through CJK/emoji mention edits, UI-thread-blocking synchronous storage writes, an infinite animation-frame loop when surfaces mount before the host connects, unbounded caches growing forever across long sessions, and geometry-measurement defects collapsing plugin surfaces. Fixing them is not optional polish — it is the mandate.

## How the engineering differs from the oracle

These are deliberate architectural departures — places where the rewrite is not a copy but a correction.

**No daemon, ever.** Every launch is self-contained. There is no persistent background service, no auto-respawn, no hidden process keeping state warm. When the user quits, everything is gone. opencode-rune's warm-start numbers are daemon-assisted; this project's are not.

**No cached or staged content.** First paint is genuine fresh execution — no stale frames, no skeleton screens pretending to be content, no fake input readiness. If a plugin's UI takes 300ms to execute, its geometry is reserved from frame 1 and the real content appears in place; nothing counterfeit is ever shown.

**The pre-Host composer.** In the oracle, the input box exists only after the entire JavaScript backend has booted, the plugin runtime has hydrated, and the UI has mounted — seconds of dead time. Here the composer is native and accepts keystrokes at ~278ms warm / 272ms cold measured, before the backend is even up; input buffers and fires the moment the session goes live. Typing is never blocked by infrastructure.

**Session-open click-to-content in 23.5ms.** opencode-rune measures 552ms for the same action. Session transcripts are projected incrementally by the Rust backend and rendered as native rows; there is no re-hydration of a web app per session switch.

**Streaming that doesn't tax the UI thread.** In the oracle, every streamed token passes through the shared web runtime. Here, streaming deltas append into bounded native row projections; the renderer holds 60–120fps during long generations, and scrollback memory is windowed rather than cumulative.

**Trash semantics done right.** Delete-forever strips pin/sidebar metadata only after the session log deletion is confirmed — the oracle's ordering can orphan metadata on failure. Permanent deletion is atomic with respect to its metadata, per an explicit correctness spec.

**Bounded everything.** Transcript rows, terminal scrollback, catalog caches, media, diagnostics, host history, request residency — every growth point in the app has an explicit bound, because the oracle's unbounded growth is precisely the operational pain that motivated this rewrite. The oracle leaks ~5.5MB per turn in long soaks and white-screens; this project treats leaks as defects with an owner and a verdict process.

**Event-driven, not polled.** The bridge, the bootstrap, and the plugin lifecycle are event-driven. There are no production polling loops burning idle CPU — a poll loop found in the audit is treated as a bug to delete, not a mechanism to keep.

**Negative results are recorded permanently.** When an optimization idea is measured and found worthless, the measurement is committed so the idea is never re-proposed. Example: multi-call Mach-O preloading (~8–16ms ceiling) and order-file/F_RDADVISE (~16ms ceiling) are recorded dead ends — the team does not re-litigate them.

## Engineering notebook

Concrete artifacts of the measurement-first culture, each verified in the packaged application:

- **Memory cuts with commit-level evidence**: V8 young-generation cap in the host worker cut backend RSS 457→356MB at zero boot cost; GPU backdrop eviction with region copy, compact glyph instances, compact element-state keys, demand-sized monochrome atlas, and scene primitive indexing cut shell memory from 70+MB to ~45MB; backdrop blur passes fused and downsampled.
- **The JSC spike that set the architecture**: 40 representative plugins across 120 slots evaluated in embedded JavaScriptCore in **7.5ms total using 9MB** — the measurement that proved tier-1 native plugin rendering was physically plausible before a line of it was built.
- **First frame at the hardware floor**: ~160ms warm, at the measured AppKit window floor for the machine; the honest impossibles are written down — purge-cold below ~220ms is impossible because the OS/dyld floor is measured at 220ms on a 70KB empty binary before any application code executes.
- **The extraction pipeline**: `rust/tools/extract-ui-spec.mjs` dumps every visible element of the live oracle — exact computed styles, sub-pixel geometry, SVG icon geometry/fills/strokes, pseudo-elements, 1,051 CSS design-token variables, 57 keyframe animations, interaction-state probes, motion timings — into machine-readable specs, and `rust/tools/diff-ui-specs.py` numerically diffs oracle-vs-clone element-by-element. Visual parity is a number, not an opinion.
- **Canonical benchmark harnesses**: `tools/launch-bench.py` and `tools/warm-gate.py` produce the timing marks every speed claim cites, with `shell.live` as a first-class gate; a plugin-cohort benchmark measures the plugins-loaded tax with real plugins, not synthetic ones.
- **Correctness archaeology**: the audit trail includes a multibyte preview-text slice panic that killed the whole app on em-dash/CJK/emoji boundaries, emoji clipping caused by Apple Color Emoji's nonlinear side bearings (fixed by measuring exact raster size), a legacy `US/Pacific` timezone alias that blocked sending entirely, and permission-preset flips that discarded user selection — each root-caused, fixed, and given a regression test.
- **The gates the project holds itself to**: input.ready 200ms warm / 450ms purge-cold p90; shell.live/content.live 300/650ms; first tier-2 plugin pixel 500/1000ms; send-live 600/1200ms; host tree 45MB idle with no JS plane, 120MB with it; 50 plugins versus 0 must measure within noise on every mark.

## What works today

Verified in the packaged native application with real model turns against the live provider:

- **End-to-end chat** — session creation, workspaces, streaming turns, tool calls with oracle-shaped disclosure rows, markdown transcripts, usage accounting with cache-hit display, permissions enforcement (the Workspace Write pill genuinely blocks writes in Read Only), interactive ask-question flows, automatic session titles, branching.
- **Real market plugins rendering in the native app** — multiple independent overlay plugins (mascots, floating status text, Chinese-glyph toolbar decorations, injected widgets) composite simultaneously through the shared overlay while a model turn completes underneath them. Plugins that previously rendered nothing now render.
- **Plugin infrastructure** — install-time classification, the zero-copy tier index, an event-driven teardown-safe bridge lifecycle, persistent plugin storage (`localStorage`/IndexedDB survive restarts through a deterministic origin), single-process WebContent consolidation.
- **Terminal execution** — real shell processes with a live prompt in the native app.
- **The WASM browser engine** — vendored GPUI compiling to `wasm32-unknown-unknown`, the application rendering through GPUI itself in the browser, keyless end-to-end composer turns with IME composition, paste, and streamed transcripts.
- **UX depth beyond the oracle in places** — steering submissions (send-while-streaming appears immediately), inline compaction summaries in chat, the tab-affordance chip in composer ghost text, oracle-spacing parity passes across settings/permissions/dialogs/scrollbars.
- **Measurement tooling** — oracle UI extraction (`rust/tools/extract-ui-spec.mjs` dumps every element's computed styles, sub-pixel geometry, SVG icon geometry, 1,051 design tokens, 57 keyframe animations from the live oracle) and numerical diffing (`rust/tools/diff-ui-specs.py`) so visual parity is machine-verified element-by-element rather than eyeballed.

## What is not done yet

Honest gaps, in rough priority order:

- **Exact visual parity** — surfaces converge but are not yet pixel-identical across every state; the extraction/diff tooling measures the remaining deltas.
- **The zero-bug mandate** — 28 audited defects in severity-ordered execution.
- **Destructive-plugin State 2 support** — additive overlay plugins render; deep shell rewrites are partially supported and under active construction.
- **Cold-start and memory endgame** — baselines are measured; the optimization levers are mid-implementation.
- **Top-10 market plugin verification** — the compatibility matrix is defined; per-plugin screenshot verification is in progress.
- **Settings/presets/accounts/workflows parity**, real-time multi-client sync, packaging, signing, and final budget proofs.

## Documentation

The architecture documentation lives in [rust/apps/dsh-gpui-web/docs/architecture/](https://github.com/sloemo01/deepseek-harness-gpui/tree/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/):

- [MASTER-PLAN.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MASTER-PLAN.md) — the master implementation plan and architecture rulings
- [MARKET-SCAN-REPORT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-SCAN-REPORT.md) — the complete 29,657-repo market analysis
- [WALLS-AND-BREAKTHROUGHS.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/WALLS-AND-BREAKTHROUGHS.md) — the eight performance walls and how each breaks
- [NEON-WIRING-BLUEPRINT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/NEON-WIRING-BLUEPRINT.md) — the shared-overlay wiring blueprint
- [ZERO-BUG-MANDATE-AUDIT.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/ZERO-BUG-MANDATE-AUDIT.md) — the exhaustive defect audit
- [MARKET-TOP10-MATRIX.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/MARKET-TOP10-MATRIX.md) — the top-10 plugin compatibility matrix
- [COLD-START-BEFORE-BASELINE.md](https://github.com/sloemo01/deepseek-harness-gpui/blob/claude/inspiring-dirac-t3bb9n/rust/apps/dsh-gpui-web/docs/architecture/COLD-START-BEFORE-BASELINE.md) — the independent speed baseline

Use the upstream [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) repository for the current supported product.

## Original project

DeepSeek Harness (`dsh`) is an open-source agent harness developed by [DeepSeek AI](https://deepseek.com), built on an everything-is-a-plugin architecture and powered by [Cordis](https://github.com/cordiverse/cordis). This repository preserves the original project license and attribution while experimenting with a native Rust implementation.

## License

[MIT](LICENSE)

Third-party dependencies and their licenses are disclosed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
