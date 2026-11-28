# Rust web UI architecture decision

Baseline: `/Users/devin/repos/deepseek-harness-gpui` at integrated head `57a22bc1c9747bb065bf72aa8a7435697f503641`; TypeScript oracle: `/Users/devin/repos/deepseek-harness`. Older generated evidence is explicitly labeled pre-integration where used.

## Decision

Build the browser product as a **Leptos Rust/WASM client** hosted by an **Axum Rust web host**:

- `rust/apps/web` (`dsh-app-web`) becomes the browser-facing host assembly: static Rust/WASM assets, admission, security headers, unary `/api/{*endpoint}`, and WebSocket `/api/remote.mux`.
- `rust/crates/client/web` (`dsh-client-web`) becomes the WASM composition root: boot, browser transports, connection recovery, and feature wiring.
- Add two proposed crates so the desktop and browser do not diverge: `dsh-client-ui-core` for platform-neutral state/view models and `dsh-client-ui-leptos` for replaceable browser render adapters.
- Keep `rust/apps/dsh-gpui` and the GPUI adapter path as the native desktop product. Browser work must not regress or replace it.
- Keep the existing Typert Remote protocol. Do not introduce Leptos server functions as a second backend API.
- Use client-side rendering first. This is an authenticated application console, not an SEO site. Leptos SSR/hydration through its Axum integration is a later performance option, not a correctness dependency.
- Ship no Electron, React, TypeScript runtime, Vite, tsdown, or handwritten JavaScript. The unavoidable exception is generated `wasm-bindgen` JavaScript glue that loads the Rust WASM artifact.

## Why Leptos

The verified framework comparison is in `architecture-decision.json`. In short:

- Leptos has fine-grained reactive signals, a JSX-like `view!` macro, and documented official Axum integration. Those three properties match immutable streaming snapshots, TS2RUST JSX IR, and the existing Rust host respectively.
- Dioxus is credible and React-like, but its cross-platform abstraction and tooling overlap the standing GPUI desktop product instead of complementing it.
- Yew is viable, but its virtual-DOM/hooks model is a weaker fit for high-frequency streaming revisions.
- egui is a serious Rust GUI toolkit but not a DOM web application framework; it would make browser accessibility, selection, CSS parity, drag-drop and document semantics owned custom work.

## Current baseline facts that shape the plan

1. `rust/apps/web` and `rust/crates/client/web` are architectural homes, but their integrated migration units are compatibility/native-boot artifacts rather than a browser WASM implementation. `apps/web/u017b` preserves boot/error contract data; `client/web/u143c` renders boot progress through GPUI (`rust/crates/client/web/src/units/u143c/mount.rs:3-10`). Browser composition still needs disjoint `webhost/` and `webclient/` scopes.
2. `rust/apps/dsh-gpui/src/main.rs` contains the native GPUI shell with sidebar, composer, transcript placeholders, actions and window behavior. This is the desktop product to preserve.
3. `rust/crates/host/src/lib.rs:95-120` has an Axum host with `/health`, `/api/{*endpoint}`, lifecycle readiness and wildcard-bind rejection.
4. `rust/crates/api/gateway/src/units/u001/stream_server.rs` implements important Remote mux behavior: upgraded-WebSocket ownership, bounded uplink inboxes, ordered downlink writes, backlog pressure, heartbeat and close isolation. Its README records exact stream, reconnect, event, access and parity behavior (`u001/README.md:7-14`).
5. Gateway root modules now expose carrier-independent wire contracts (`rust/crates/api/gateway/src/lib.rs:1-39`), while `units/u001` owns the runtime implementation. The web host must compose one canonical implementation path and must not create a third envelope/mux implementation.
6. The integrated head now has substantial host implementations: webserver route/admission/config machinery in `rust/crates/host/webserver/src/units/u007c/server.rs`, static path/ETag/HEAD behavior in `frontend-static/u009b/static_server.rs`, and HMAC authority-scoped launch-token/cookie logic in `authentication-token/u010c/browser_auth.rs`. The browser host should compose these units rather than duplicate them.
7. `dsh-ui-prelude` depends on GPUI (`rust/crates/ui-prelude/Cargo.toml:10-13`). Many integrated client crates also declare `dsh-ui-prelude`, so even pure modules are not currently consumable by a browser crate without pulling GPUI into the dependency graph.
8. The integrated UI units contain useful pure extraction seeds: conversation `assembler.rs`, `draft.rs`, `input_machine.rs`, `user_text_document.rs`; chat `model.rs`, `projection.rs`, `process.rs`, `scroll.rs`; workspace `tree.rs`, `navigation.rs`, `stores.rs`, `shortcuts.rs`. GPUI rendering remains colocated in files such as chat `view.rs`/`markdown_view.rs` and layout `shell.rs`. Extraction, not duplication, is required.
9. No `rust/migration/pipeline-*` or `rust/migration/vm3-support/pipeline-*` artifacts exist at the integrated head. The focused sample under `evidence/ts2rust-jsx-sample/` is pre-integration pipeline evidence; 8 representative files yielded 16 JSX roots, 4 interfaces, 5 aliases and 22 functions.

## Target shape

```text
browser
  └─ dsh-client-web (WASM composition root, Leptos)
      ├─ webclient/transport: fetch + WebSocket carriers
      ├─ dsh-client-ui-leptos: DOM render adapters
      └─ dsh-client-ui-core: neutral state machines/view models
            ▲                         │
            │                         └─ also consumed by GPUI adapters
            └─ dsh-client-connection + controller client faces

rust/apps/web (Axum)
  ├─ static assets: wasm/css/fonts/icons, immutable hashed files
  ├─ auth/admission: launch token, signed cookie, Origin policy
  ├─ POST /api/{*endpoint} → canonical TypertGateway unary dispatch
  └─ WS /api/remote.mux → canonical Remote stream mux
        └─ existing controllers, session/core, persistence, tools, models
```

The browser never imports host persistence or controller implementation crates. It uses generated/validated client protocol faces and React-free client models. The host never learns DOM or Leptos concepts.

The same rule applies to the integrated plugin/preset/model stack: `dsh-app-web` composes host-owned LLM providers, preset registries and plugin loading, while the WASM client consumes typed Remote faces. Existing browser-visible plugin/model/preset crates (`ui-agent-preset`, `ui-model-selection`, `ui-plugin-manager`, `ui-plugin-market`) are behavioral evidence and later extraction sources, not direct WASM dependencies. Dynamic TypeScript script-realm plugin UI remains out of scope.

## Implementation sequence

1. **Host transport first.** Create `rust/apps/web/src/webhost/`; compose the already integrated webserver/static/authentication units, then add asset-manifest adaptation, security headers, unary bridge and `/api/remote.mux` composition.
2. **WASM boot and carriers.** Create `rust/crates/client/web/src/webclient/`; compile Leptos for `wasm32-unknown-unknown`, implement Fetch/WebSocket carrier adapters, then connection recovery.
3. **Extract neutral UI core.** Create `dsh-client-ui-core`; move layout math, locale/theme types, composer draft/submit machine, conversation folds, chat row projections, scroll intent and shortcut data out of GPUI-coupled modules. Keep GPUI compiling after every move.
4. **Build Leptos foundation.** Create `dsh-client-ui-leptos`; implement primitives, theme/locale binding, AppFrame/shell composition, keyboard/focus and markdown DOM rendering.
5. **First useful product slice.** Wire workspace/session selection, streaming transcript, composer, attachments, cancellation and reconnect. Validate one complete browser turn against a keyless fixture.
6. **Expand lanes.** Sidebar files/terminal/browser/document preview, settings, jobs, plugins, workflows and experimental surfaces follow only after the first browser turn and the GPUI fixture both pass.

Detailed tasks, dependencies, target directories and gates are in `implementation-lanes.md` and `implementation-lanes.json`.

## Hard architectural rules

- Do not embed the legacy React client or a WebView in either product.
- Do not add a TypeScript build/runtime to the shipped browser product.
- Do not use browser cargo/feature builds that link host persistence, shell or GPUI code.
- Do not duplicate `SubmitMachine`, conversation assembly, layout solving, row projection, scrolling intent or shortcut policy in Leptos adapters.
- Do not create a parallel SSE/REST stream protocol in v1. The existing WebSocket mux already carries bidirectional logical streams, cancellation and uplinks.
- Do not expose wildcard bind addresses. The existing host rejects wildcard binds and that invariant remains.
- Browser markdown is rendered from the neutral parsed node tree; raw HTML is dropped, never interpolated into `inner_html`.

## Validation gate set

- `cargo check --locked -p dsh-app-web --all-targets`
- `cargo check --locked -p dsh-client-web --target wasm32-unknown-unknown`
- `cargo check --locked -p dsh-gpui --all-targets` after every neutral extraction
- dependency-tree checks: no GPUI in `dsh-client-web`; no Leptos/web-sys in `dsh-gpui`
- keyless recorded-session replay through the fixture backend and browser client
- browser security fixture for CSP, cookie, Origin, traversal and cache behavior
- payload audit proving no Electron/React/TypeScript/Vite/tsdown runtime and no handwritten JavaScript

## Artifact map

- `architecture-decision.json`: machine-readable framework evidence and decision.
- `crate-decomposition.md/.json`: crate and module boundaries.
- `platform-neutral-boundaries.md`: what is shared versus adapter-owned.
- `streaming-api-contract.md`: browser host protocol and security contract.
- `implementation-lanes.md/.json`: 20 first tasks and validation gates.
- `ts2rust-jsx-lane-map.json/.csv`: conversion mapping from JSX IR to Leptos lanes.
- `risk-register.md`: implementation risks and mitigations.
- `evidence/ts2rust-jsx-sample/`: focused generated IR/skeleton evidence created because no vm3 pipeline artifacts were present.
