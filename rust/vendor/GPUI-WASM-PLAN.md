# GPUI on wasm32: plan and dependency-pruning map

This document is the plan for compiling the native GPUI desktop UI to `wasm32-unknown-unknown` and running it in the browser as a client of the existing Axum `dsh-web` server. It is the reference for every change under `rust/vendor/gpui*` and for the wasm client crate `rust/apps/dsh-gpui-web`.

## Goals and non-goals

- Same UI code, same pixels: the browser build runs GPUI's own layout (taffy), element tree, text layout, and scene builder; only the platform backend differs.
- The wasm artifact is a client. It talks to `dsh-web` over the same HTTP unary RPC (`POST /api/<method>`, `client-request` envelope) and WebSocket mux (`open`/`item` frames keyed by `streamId`) that the native GPUI app and the Leptos client use. Session persistence, rusqlite, PTYs, plugin hosting, native TLS, and tokio's reactor stay on the host.
- The Leptos client (`apps/web`, `crates/client/web`) is untouched and stays the shipped browser client until the GPUI wasm client reaches parity.
- Native macOS, Linux, and Windows builds keep working. Every gate is additive: native dependency resolution and native code paths are unchanged.

## Why gpui is vendored

The pinned crates-io `gpui 0.2.2` has platform backends only for macOS, Linux (X11/Wayland via blade), Windows, and the test platform. Platform selection is pure `cfg` in `src/platform.rs`, and the traits a backend implements are `pub(crate)`: `Platform` (54 methods), `PlatformWindow` (65), `PlatformDispatcher` (6), `PlatformTextSystem` (10), `PlatformAtlas` (2), `PlatformDisplay` (4). A backend therefore cannot live outside the crate. `rust/vendor/gpui` is a copy of the published crate, routed through `[patch.crates-io]` in `rust/Cargo.toml`, with `#[cfg(target_arch = "wasm32")] mod web;` added under `src/platform/`.

`gpui_util` and `gpui_http_client` are vendored alongside because they leak OS-only dependencies (`smol`, `which`, `async_zip`, `zed-async-tar`) into gpui's wasm graph. The vendored copies are excluded from the workspace member list; they are patch targets only.

Upstream base: zed `69e2130295c2649963eb639fc70b4f2ee8ea1624` (`crates/gpui`, published as 0.2.2). The first vendoring commit is byte-identical to the published crates so that every local modification is a reviewable diff.

## Local modifications log

Re-apply or retire these when re-vendoring.

| Crate | Change | Reason |
| --- | --- | --- |
| gpui | `smol`, `blade-graphics`, `blade-macros`, `blade-util` moved to `cfg(not(target_arch = "wasm32"))` tables | `smol` pulls `async-io` → `rustix` → `errno` (no wasm32 support); blade is enabled by the default `x11`/`wayland` features and is not used by the web backend |
| gpui | wasm-only deps: `wasm-bindgen`, `wasm-bindgen-futures`, `js-sys`, `web-sys`, `web-time`, `futures-lite`, `glow`, `fontdb`, `rustybuzz`, `ttf-parser`, `tiny-skia` | web backend; text crates are the versions resvg already resolves, so no new crates enter the graph |
| gpui | `Instant` imported from `web_time` on wasm32 in `app.rs`, `window.rs`, `executor.rs`, `platform.rs`, `elements/{animation,img}.rs` | `std::time::Instant::now()` panics on `wasm32-unknown-unknown` |
| gpui | `smol::Timer` / `smol::prelude` replaced on wasm32 by a `setTimeout`-backed `Timer` and `futures_lite::prelude` | see `smol` above |
| gpui | `Application::run` keeps the `App` alive on wasm32 after `Platform::run` returns | the browser event loop cannot block; natively `run` never returns |
| gpui_util | `smol`, `async_zip`, `which` gated off wasm32; `archive`, `command`, `shell_env` modules gated; wasm32 branches in `paths::try_from_bytes`, `set_pre_exec_to_start_new_session`, `get_windows_git_bash` | process spawning, archives, and PATH lookup are host concerns |
| gpui_http_client | `zed-async-tar` built without default features; `async-tar`, `async-compression`, `async-fs`, `tempfile`, `sha2` and module `github_download` gated off wasm32 | the `xattr` default feature of `zed-async-tar` no longer compiles against `libc 0.2.191` on Linux (pre-existing native breakage); the download helpers are unused by DSH |
| gpui, dsh-gpui-web | Apply runtime canvas and IME layout through CSSOM properties and serve the GPUI shell stylesheet as a dist asset | preserve the Host Content Security Policy for scripts and styles |
| dsh-gpui-web | Home hero composed from the shared GPUI foundation, workspace chip, preset seat, and Hero InputBar. Bundles Inter and JetBrains Mono | browser fonts require explicit registration, and the native shell owns host-only startup and session wiring |
| dsh-gpui-web | Same-origin fetch and two logical mux subscriptions. Accepted JSON bodies and frames are capped at 1,048,576 bytes and messages are applied during dispatch | the Host login cookie authenticates unary, workspace and event requests without a second credential flow |
| dsh-cordis | Spool the Node compatibility worker into a private temporary ESM module for the child's lifetime | its 238,185-byte source exceeds Linux's single-argument limit before substitutions |
| dsh-host-frontend-static | Resolve the exact `/gpui/` URL to the sibling GPUI index asset | serve both UI entry points from one dist root |
| dsh-client-ui-conversation | Native-only Cordis, token-meter projection and composer-meter paths. Minimal tokio features for wasm32 | the blank hero uses shared composer geometry, draft logic and chrome without loading host projection services |
| dsh-client-ui-agent-preset | Make the GPUI presentation unit available to wasm32 behind `gpui-wasm` | the GPUI hero shares the seat view without linking Leptos. The default `leptos-browser` feature preserves the existing Leptos callers |
| gpui | `svg_renderer.rs` loads the bundled `resources/fonts/DejaVuSerif.ttf` into the usvg font database on wasm32 and sets it as every generic family; text shaping fixes in `elements/text.rs`; straight-alpha BGRA for SVG `Image` frames in `platform.rs` | the browser has no system fonts, so SVG icons drawn with `<text>` rendered empty; truncation probes (a definite width of 1px or less, as flex measuring passes, no longer truncates) and SVG colour order needed the fixes |
| gpui | `ListState::scroll` returns without notifying when a wheel leaves the scroll top unchanged | a wheel at a list end repainted the whole window on every event |
| gpui | `Interactivity` keeps the prepaint's `scroll_max`, and the div wheel listener clamps to it before comparing offsets | an unclamped offset counted as changed at a scroll end, so every wheel event repainted |
| gpui_platform | `web/browser_glyphs.rs` draws grapheme clusters that no registered face covers through an offscreen 2D canvas; `text_system.rs` adds a synthetic slant and a per-run size carried in the private font feature `DSsz` | pages cannot read system font files, and the bundled faces are Latin subsets without italics |
| gpui | Trailing whitespace hangs past the wrap width in `line_layout.rs` | a space that ends a line must not wrap the word before it, as in browsers |
| gpui | `Window::prepaint_deferred_draws` draws deferred elements created inside deferred elements in a later round, above the round that created them | a dropdown inside a modal panicked |
| gpui | `build.rs` maps the wasm32 cfgs to a macro that the generated Metal header leaves undefined | cbindgen ignores `cfg`, so the wasm-only scene fields changed the native instance stride and macOS drew only the first glyph of each batch |
| gpui | Enforce eight 1024×1024 textures per atlas kind, reuse the shaping and coverage buffers | keep the texture and transient glyph memory bounded under varying sizes and atlas churn |
| gpui | `Window::occlusions_above` lists the mouse-blocking hitboxes in front of a given one | the sidebar Browser clips its iframe around menus and dialogs, which the canvas draws below every DOM element |
| gpui | `ListState::remeasure` lays changed items out again while keeping their last sizes and the scroll position; the list registers its wheel handler before its items paint | a streamed row counted as zero height until the next frame, which pulled the reader back to the end; nested scrollers must receive the wheel first |
| gpui | Allow hoverable tooltips to supply a position derived from the trigger's layout bounds, dismiss any tooltip when its trigger is pressed, and hide hoverable tooltips 200ms after the pointer leaves even when nothing else repaints | anchor edited-file previews to the card and close them like the oracle `HoverCard`; ordinary tooltips remain pointer-relative |
| gpui | `on_hover` listeners also run after a frame in which their element moved under or away from a still pointer | rows that scroll under the pointer show their actions, as browsers do with `mouseenter` and `mouseleave` |
| gpui | `TextSelection`, `selectable_row`, `selectable_table` and `unselectable` in `elements/text_selection.rs`: `TextLayout` paints the selection behind its text and shows the text cursor where no element sets another one; `Window::pointer_is_claimed`; `TextSelection::rows` gives the selected row and byte ends | the transcript and file previews need a browser-like selection across paragraphs, code and tables |
| gpui | On wasm32, `style.rs` clips a box shadow to the outside of an element that has no background | a focus ring drawn as a spread shadow stays a ring, as in CSS, instead of filling the element |
| gpui | Web inset box shadows reuse the shadow pipeline and clip the inverted shadow to the element's corners and content mask. | The docked pane reveal glow stays inside the pane; native shadow rendering is unchanged. |
| gpui | `Div::paint_scale` scales the subtree's paint primitives about the div center and retains the enclosing clip. | The dock drop card scales its border, text, and glyph together without changing layout or hitboxes. |
| gpui | `Window::with_glyph_edge_fade` passes horizontal alpha ramps to WebGL glyph shaders, including color emoji. | A marquee can move shaped text inside a fixed clip and fade either edge without tinting the background. |
| gpui | WebGL2 backdrop filter captures what the element covers of the already drawn scene, mirrors it at the edges like CSS, runs a separable Gaussian blur over a mip-reduced copy, and composites through the element's corners and content mask before drawing its fill. | CSS cannot sample pixels inside the GPUI canvas. Add, slash, permission and shared menus use 40 px blur and 150% saturation with the theme menu fill (70% light, 64% dark); Todo and Goal use the same material. The dock drop scrim uses 6 px blur and 72% theme background, retaining its 140 ms entrance and reduced-motion behavior. |
| gpui | The WebGL2 quad shader draws a dashed border as dashes of 3 border widths and gaps of 2, Chrome's pattern for a thin CSS dashed border; the native shaders keep 2 and 1. | Dashed borders such as the composer and the Add model provider button have the same dash period as the original client |
| dsh-gpui-web | Browser stress mode and optional Linux reference fixture use the same font assets and text layout | compare baseline placement and verify that atlas eviction preserves glyph coverage |
| dsh-client-ui-core | Use a browser-safe monotonic clock for the wasm32 composer draft | completing IME composition calls `Instant::now()` to suppress an adjacent Enter submission |
| dsh-gpui-web | Reuse the neutral Session follow frames and bounded transcript projection. Follow a Session before submitting its prompt. | render durable user messages and live assistant blocks through the existing Session controller endpoints |
| dsh-gpui-web | Keyless Playwright test and a native CLI for the shared mock model server | exercise actual composer input and the Host model-streaming path |
| dsh-gpui-web | Stage an explicit favicon and use the OS clipboard shortcut in the browser test | keep the strict console-error gate and exercise the normal paste event |
| dsh-gpui-web | Submit repeated keyless turns through the same Session and compare settled WASM bytes from turn 3 onward | measure the composer allocator high-water mark independently of transcript length |
| dsh-gpui-web | Render the transcript through a variable-height `ListState` that re-measures only changed rows | bound per-frame layout to the viewport; the eager render grew linear memory from 22,282,240 to 24,444,928 bytes over 33 turns, and the list held 23,396,352 bytes in light and 22,413,312 bytes in dark for 40 turns |
| dsh-gpui-web | Use the shared GPUI navigation list with a bounded Host Session roster; reuse the composer follow stream when opening saved sessions | reopen durable transcript rows without keeping inactive projections or sockets in the browser |
| dsh-gpui-web | Apply workspace selection to session history and Host session creation; defer the picker above the composer | preserve workspace identity across hero and saved transcript navigation |
| dsh-gpui-web | Add a profile-backed appearance modal with revision-fenced Host settings writes | apply the shared GPUI theme and persist the profile preference across browser reloads |
| gpui | On wasm32, `Scene::finish` sorts primitives with `sort_unstable_by_key` | a stable sort allocates a scratch buffer of half of each primitive list every frame (about 275 KB of sprites in a long transcript); the variably sized blocks fragmented the heap and grew it by 327,680 bytes at turn 24 of a 40-turn dark run. Primitives sharing an `order` do not overlap |
| dsh-gpui-web | Retain one freed `stacker` segment in a wasm-only global allocator | `#[stacksafe]` allocates a 2 MiB segment per outermost call on wasm32; freed segments fragmented the heap and grew it by 2,162,688 bytes at an unpredictable turn |
| dsh-gpui-web | Add session-scoped file browsing and text preview with a single in-flight request, capped entries and capped preview bytes | extend right-sidebar coverage without retaining file state across closed panels or session changes |
| gpui | `gpui.rs` re-exports `Instant` (`std` natively, `web_time` on wasm32) and the wasm32 `Timer`; the native-only `gpui.rs` modules are gated `cfg(not(wasm32))` | callers across the crate import one monotonic clock |
| gpui | `text_system.rs` selects the Linux text-system branch for `target_arch = "wasm32"` as well | the wasm32 backend takes the same font-system branch as Linux |
| gpui, gpui_platform | The renderer and the macOS and browser platforms are in `gpui_platform`, which registers itself through `gpui::set_platform_factory`. The platform traits and the scene are public but hidden from the documentation | a renderer or platform change compiles one crate and the program instead of every package that uses gpui. Conversions between a system type and a gpui type use local traits there, because neither type belongs to the crate |
| gpui | `kept.rs`: a frame that only moves things (`Window::request_motion_frame`, a wheel over a list) or that one element animates (`Window::request_frame_here`) shows the parts of the window that did not change again: `kept(id, stamp, child)` elements and the rows of a list with `List::keep_items(stamp)`. It copies what they painted, their hitboxes and their listeners from the last frame, shifted by whole device pixels, clipped and faded anew. A native view inside a part uses `Window::insert_native_hitbox`, which has the part built for each frame. `Window::only_moves` marks notifications that only move things, `Window::only_drags` those of a divider that follows the pressed pointer. A press, a key, 100 ms without motion or half a second of motion (`StillRun`) draws the window in full | building every element of a long chat, both sidebars and the Timeline takes most of the 8.3 ms that a 120 Hz screen leaves for a frame |
| gpui | List item replay retains layout-state reads separately from its prepaint range | replaying a list row does not add state-use entries to that row's prepaint range each frame |
| gpui | `ScrollHandle::anchor_item` applies a child's inset before prepainting its hitboxes; `selectable_member` orders a virtual member below the enclosing selection row | the transcript's nested work scrollers preserve the reading position and copied text as children enter and leave the viewport |
| gpui | A custom wheel handler on a div with `track_scroll` invalidates the div's kept owner if the tracked offset changes | nested scrolling can redraw the moving part and replay the unchanged transcript and panes |
| gpui | `Window::motion_scope` captures the current kept owner for its paint-installed callbacks | a held scrollbar thumb can move its own viewport and thumb without invalidating unrelated panes |
| gpui | `InteractiveElement::track_local_scroll` limits built-in wheel invalidation to the element's painted owner | desktop session-sidebar scrolling retains the stationary chat and dock; other scrollers keep their existing notification behavior |
| gpui | `InteractiveElement::on_hover_local` updates only the painted owner, including when layout moves an element under the pointer | attachment-button fades stay inside the composer during scrolling |
| gpui | `InteractiveElement::on_scroll_wheel_local` lets a custom wheel handler report changed drawing without a tracked offset | the turn rail moves its painted owner and can keep a wheel event at a clamped end quiet |
| gpui_util | `util.rs` gates the native-only helpers on `cfg(not(wasm32))` and excludes wasm32 from the `not(windows)` branch | the same process and PATH concerns as the other `gpui_util` gates |

## Dependency-pruning map

Legend: **client** compiles to wasm32 and ships in the browser artifact; **client (gated)** compiles to wasm32 after an additive `cfg(target_arch = "wasm32")` gate; **host** never compiles to wasm32 and is reached only over the wire.

### gpui and its sub-crates

| Crate | Class | Notes |
| --- | --- | --- |
| gpui (vendored) | client (gated) | browser clock, timers and checks in `src/platform/browser` |
| gpui_platform | client (gated) | web backend in `src/web`, renderer in `src/gpu_renderer` |
| gpui_util, gpui_http_client (vendored) | client (gated) | see modification log |
| gpui_collections, gpui_sum_tree, gpui_refineable, gpui_semantic_version, gpui_perf, gpui-macros | client | pure Rust; `sum_tree`'s rayon runs on the calling thread when threads are unavailable |
| taffy, etagere, lyon, image, resvg, usvg, fontdb, rustybuzz, ttf-parser, tiny-skia, glow | client | pure Rust |
| smol, async-io, rustix, errno, polling, blocking-dependent async-* | host | the original wasm32 failure (`errno`) |
| metal, cocoa, core-graphics, core-text, core-video, objc, block, media | host (macOS target tables already) | |
| blade-graphics, blade-macros, blade-util, naga | host | gated; web renderer is WebGL2 via glow |
| x11rb, xkbcommon, xim, wayland-*, calloop, ashpd, oo7, cosmic-text, font-kit, filedescriptor, open | host (Linux target tables already) | |
| windows, windows-core, scap | host (Windows/Linux target tables already) | |
| which, async_zip, zed-async-tar, xattr, git2, tempfile, async-fs | host | gated in vendored util/http_client |

### DSH workspace crates in the GPUI app's closure

The native app crate `apps/dsh-gpui` reaches 120 workspace crates. Its UI stack is `dsh-ui-prelude` → `dsh-prelude`, and `dsh-prelude` depends on `tokio` with the workspace's `full` feature set, which cannot compile to wasm32 (mio, process, fs, net). The gate for `dsh-prelude` is a wasm32-only `tokio` dependency with `sync`, `macros`, and `rt`; native keeps `full`.

| Crate group | Class | Wasm32 strategy |
| --- | --- | --- |
| `dsh-client-ui-core` composer and transcript projection | client (gated) | the browser owns draft/IME state and a bounded view of the session follow stream. The Host owns session creation, prompt execution, and persistence. |
| `dsh-test-support-llm-mock-server` | host test fixture | the optional app test runner starts it outside the wasm process |
| `dsh-gpui-web-text-native` | host test fixture | optional GPUI reference binary shares test text and fonts with the browser fixture |
| `dsh-prelude` | client (gated) | wasm32 `tokio` features `sync`, `macros`, `rt` |
| `dsh-ui-prelude` (theme, metrics, components, composer, locale, icons, fonts) | client (gated) | depends on gpui + prelude only |
| `dsh-client-ui-core`, `dsh-client-ui-trajectory`, `dsh-client-ui-approval`, `dsh-client-ui-attachment`, `dsh-client-ui-open-in-app`, `dsh-client-connection-trust` | client | already wasm32-clean (built by the Leptos client today) |
| `dsh-client-ui-agent-preset` | client (gated) | browser models and GPUI seat are shared. The GPUI view is enabled with `gpui-wasm` and the native controller stays host-only. The GPUI app disables the default `leptos-browser` feature to exclude the Leptos network stack. |
| `dsh-client-ui-conversation` | client (gated) | wasm32 includes the GPUI hero, InputBar, and neutral conversation state. The context-meter renderer is shared. Cordis and the token-meter/LLM dependency chain stay on the host. |
| `dsh-client-connection` | client (gated, existing) | `host.rs`/`http_rpc.rs` already gated off wasm32 |
| `dsh-client-ui-*` presentation crates (theme, primitives, chat, conversation, sidebar, settings-*, workspace, model-selection, …) | client (gated) | reach `tokio` only through `dsh-prelude`; individual crates gain gates only where they name tokio's reactor/time APIs directly |
| `dsh-client-ui-chat`, `-session`, `-session-status`, `-skill`, `-subagent`, `-workspace`, `-file-actions` | client (gated) | also reach `reqwest`/`tokio-tungstenite` transitively through api crates; wasm32 build uses the browser transport and leaves those edges native-only |
| `dsh-client-file-upload`, `dsh-client-remote-connection`, `dsh-client-shortcuts`, `dsh-client-store` | client (gated) | tokio channels only (`sync`) |
| `dsh-host`, `dsh-host-*` (supervisor, webserver, open-in-app, frontend-static, directory pickers) | host | the native app supervises the backend process; the browser is served by it |
| `dsh-api-*` controllers (session, workspace, terminal, workspace-files, gateway, remotes) | host | the GPUI app imports some of their pure type modules; the wasm client reads the same values as JSON from the wire |
| Session list, Workspace, Settings and Workspace Files controllers | host | the GPUI browser reaches these endpoints over the existing Host transport and reuses the client GPUI navigation and theme foundation |
| `dsh-fs-fs-local`, `notify`, `portable-pty`, `vt100` terminals, `libc`, `cocoa`/`objc` | host | local filesystem, file watching, PTYs |
| `dsh-core-*`, `dsh-session-*`, `dsh-storage-*`, `dsh-llm-*`, `dsh-cordis`, `dsh-mcp-*`, `dsh-shell-*`, `dsh-subprocess-*`, `dsh-sandbox-*`, plugin host/market | host | agent runtime and persistence |
| `rusqlite`, `native-tls`/`openssl`, `tokio` (`full`), `reqwest` (native), `tokio-tungstenite`, `axum` | host | |

### What "same UI code" means at each stage

`apps/dsh-gpui/src/main.rs` is a 23.8k-line module whose shell view owns both presentation and host supervision (`BackendController<ProcessBackend>`, a tokio runtime handle, local file watching). It cannot be compiled to wasm32 without restructuring, and other fleets are editing it. The staged path:

1. The wasm client crate `apps/dsh-gpui-web` renders surfaces with the same shared GPUI crates the native shell uses (`dsh-ui-prelude` components, `metrics`, theme tokens, locale tables, `ComposerInput`, `FishLogo`), so layout, typography, and color come from one source.
2. Hero, composer, and transcript render blocks move out of `main.rs` into shared presentation functions that take a host-agnostic view-model; the native shell and the wasm client both call them. This is a refactor of `main.rs` coordinated with its owners, not an additive gate, so it is listed here as follow-up work.
3. The native shell's `HostBridge` (reqwest + tokio-tungstenite) becomes a trait with a native implementation and a browser implementation (`fetch` + `WebSocket`), after which the shell view itself compiles for both targets.

## Web backend architecture (`vendor/gpui_platform/src/web`)

| Module | Implements | Design |
| --- | --- | --- |
| `dispatcher.rs` | `PlatformDispatcher` | single thread; `dispatch` and `dispatch_on_main_thread` push onto one run queue drained from a microtask, with a per-drain time budget that yields to the browser via `setTimeout(0)`; `dispatch_after` uses `setTimeout`; `is_main_thread` is always true |
| `platform.rs` | `Platform` | `run` invokes the launch callback and returns to the browser event loop; clipboard via a cached `ClipboardItem` fed by DOM `paste`/`copy` events and written through `navigator.clipboard.writeText`; `open_url` via `window.open`; credentials, menus, dock, and file prompts are no-ops or `Err` |
| `window.rs` | `PlatformWindow` | one window per `<canvas>`; size from `ResizeObserver` and `devicePixelRatio`; `requestAnimationFrame` drives `on_request_frame`; `draw(scene)` hands the scene to the renderer |
| `display.rs` | `PlatformDisplay` | the browser viewport |
| `events.rs` | DOM → `PlatformInput` | pointer, wheel (pixel/line/page deltas), keyboard with `KeyboardEvent.key`/`code` mapped to gpui `Keystroke`, IME via a hidden `<textarea>` (`compositionstart`/`update`/`end` → marked text on the input handler), focus/blur → active status |
| `text_system.rs` | `PlatformTextSystem` | fonts registered through `add_fonts` (the app ships its fonts as assets; browsers expose no system fonts); `fontdb` for family/weight/style matching, `rustybuzz` for shaping, `ttf-parser` outlines filled into a borrowed `tiny-skia` pixmap for glyph coverage with gpui's subpixel variants |
| `atlas.rs` | `PlatformAtlas` | `etagere` allocator per texture kind; fixed-size textures with a hard texture-count ceiling; tiles carry a last-used frame stamp and are evicted least-recently-used when allocation fails at the ceiling, never evicting a tile used by the frame being built; pixels go straight to GPU textures via `texSubImage2D`, so atlas pixels do not live in linear memory |
| `renderer.rs` | scene rendering | WebGL2 via `glow`: GLSL ES 3.00 ports of the quad, shadow, underline, monochrome sprite, polychrome sprite, and path shaders from `platform/blade/shaders.wgsl` / `platform/mac/shaders.metal`, instanced draws with per-instance attributes (WebGL2 has no storage buffers); instance data is written into reusable scratch `Vec`s and uploaded with `bufferSubData` from a view of linear memory; glyphs and icons blend by plain coverage, without the native contrast and gamma correction, to match browser text weight |

### Renderer choice

The suggested first step was a canvas2d renderer. Canvas2d cannot reproduce gpui's SDF quad/border/corner math or its Gaussian shadow approximation pixel-for-pixel, and tinting alpha-mask glyphs in canvas2d needs per-color offscreen compositing. Porting the existing shaders to WebGL2 gives the same coverage math as native and is the long-term renderer anyway, so the web backend goes straight to WebGL2. Headless Chromium provides WebGL2 through SwiftShader for the smoke test.

## Memory discipline

- Atlas: monochrome textures `R8`, polychrome `RGBA8`, up to 1024×1024 per shared sheet. Both kinds retain the existing pressure eviction. On drawn frames color tiles also expire after about a minute of disuse; empty color sheets release their GPU textures and reuse the same slots. Current and previous frames remain protected. Texture bytes are GPU-resident, not counted in wasm linear memory.
- Backdrop: each blurred surface on screen keeps one RGBA8 capture with mip levels, limited to 1024×1024 device texels, and two small blur targets. Targets that a frame did not use are deleted after it. The texture sizes are reported as `gpuBackdropTargetBytes`. The separable filter approximates browser CSS; it does not model browser backdrop roots or native window vibrancy.
- Metal backdrops sample an intermediate frame instead of copying from the window surface. The renderer reuses identical uniform bytes; on devices with mappable primary buffers it writes changed bytes in shared memory and remaps retired buffers only after their submitted GPU reads. The intermediate frame is released after consecutive frames without backdrops.
- Render loop: per-primitive-kind scratch instance buffers are cleared, not reallocated, each frame; GPU buffers grow geometrically and are reused. On wasm32 the scene sorts its primitive lists in place, so finishing a frame allocates nothing.
- Glyph rasterization reuses an RGBA scratch buffer and uploads only its alpha channel as each new tile. Shaping reuses a rustybuzz buffer across runs.
- Stack segments: on `wasm32-unknown-unknown`, `stacker` cannot read the stack limit, so each outermost `#[stacksafe]` call in GPUI's element and taffy recursion allocates and frees a 2 MiB segment. The `dsh-gpui-web` global allocator retains one freed segment for the next request of the same layout. Without it, small allocations landed in freed segments and the heap grew once by 2,162,688 bytes at an unpredictable turn.
- Fonts: font bytes are held once (`'static` after registration); faces are parsed lazily and cached per `FontId`. Browser-drawn clusters are interned once per cluster, weight, slant, and size.
- Measurement: the smoke test (`apps/dsh-gpui-web/smoke`) records `WebAssembly.Memory.buffer.byteLength` after boot, after first paint, and after N frames of steady-state repaint, and fails if steady-state growth exceeds a bound. Results, with native RSS for the same surface, are recorded in `apps/dsh-gpui-web/README.md` in bytes.

## Milestones

0. **Complete.** Vendored gpui + `[patch.crates-io]`; `cargo check -p gpui --target wasm32-unknown-unknown` green; this plan with the pruning map.
1. **Complete.** Blank canvas window with the event loop running in the browser (wasm client crate, dispatcher, platform, window, rAF loop).
2. **Complete.** The browser renders the home hero with the authenticated workspace stream and preset roster from `dsh-web`. Chromium completed 300 additional repaints with no linear-memory growth.
3. **Complete.** Linux and Chromium rendered the same text fixture within one pixel at the ink bounds. The browser exercised 5,138 glyph-tile evictions at the 4,194,304-byte monochrome atlas cap and completed 300 text-heavy repaints with no linear-memory growth.
4. **Complete.** Chromium exercises keyboard input, IME, clipboard, focus, mouse, and wheel. The keyless test creates a Session, submits the composer draft, renders live assistant chunks, and verifies the completed response.
5. **Session sidebar.** The browser lists the latest 128 Host sessions and can start a draft or reopen a saved transcript using shared GPUI navigation.
6. **Workspace switching.** The hero chip switches the workspace used for new sessions and sidebar history.
7. **Settings.** The browser opens a settings modal and persists appearance through the Host settings API.
8. **Right sidebar.** Files and Preview use the current session to navigate and read workspace files through the Host.

Each milestone is committed compile-green on both wasm32 and the native host target.

## Build and run

```bash
# Check the vendored gpui for the browser target
CARGO_TARGET_DIR=target/wasm cargo check -p gpui --target wasm32-unknown-unknown
```

The wasm client crate's README documents building the artifact into the `dsh-web` dist directory (served at `/gpui/`) and running the smoke test.
