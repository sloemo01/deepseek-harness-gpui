# First implementation lanes for the Rust web UI

Integrated-head baseline: `57a22bc1c9747bb065bf72aa8a7435697f503641`. The 50-lane migration integration now contains substantial host and client migration units, so the first browser implementation is primarily **composition and extraction**, not reimplementation.

Machine-readable version: `implementation-lanes.json`.

## Ownership rules

- The existing migration units remain owner-controlled: examples relevant here are `apps/web -> rust/apps/web/src/units/u017b`, `packages/client/web -> rust/crates/client/web/src/units/u143c`, `api/gateway -> u001`, `host/webserver -> u007c`, `host/frontend-static -> u009b`, `host/authentication-token -> u010c`, `client/connection -> u139a`, `ui-chat -> u115a`, `ui-conversation -> u117a`, `ui-layout -> u147a`, and `ui-workspace -> u163a`.
- New composition/extraction code uses integration-owned scopes named `webhost/`, `webclient/`, and the proposed crates `rust/crates/client/ui-core` and `rust/crates/client/ui-leptos`. These names do not collide with existing `src/units/uNNN` directories, but the migration controller must still record the allocation before production edits.
- This artifact edited only `rust/migration/vm3-support/rust-web-ui/`; no production implementation was changed.
- Every extraction must keep `dsh-gpui` compiling and behaviorally stable before the next lane starts.

## Lane summary

| Lane | Purpose | Ownership-safe target roots | Tasks |
|---|---|---|---|
| `web-host-composition` | Compose existing webserver/static/auth/Gateway units in Axum host | `rust/apps/web/src/webhost/` | WH-01..WH-06 |
| `web-client-transport` | WASM boot, browser fetch/WebSocket carriers, reconnect driver | `rust/crates/client/web/src/webclient/` | WC-01..WC-04 |
| `web-ui-core-extraction` | Shared platform-neutral state/view models for GPUI and Leptos | `rust/crates/client/ui-core/src/` | UC-01..UC-04 |
| `web-leptos-foundation` | Browser-only Leptos primitives/shell/platform adapters | `rust/crates/client/ui-leptos/src/` | UL-01..UL-03 |
| `web-conversation-vertical` | First useful browser conversation/workspace slice | `rust/crates/client/ui-leptos/src/conversation/`, `composer/`, `workspace/` | CV-01..CV-03 |

## Task list

### WH-01 — Create the Axum web host assembly shell

- Target: `rust/apps/web/src/webhost/`
- Consumes: `dsh-host`, `dsh-bundle-web-app`, `dsh-host-webserver`
- Work: add server module tree, options/config, tracing, startup/shutdown wiring and Router composition seam. Do not alter `u017b` compatibility code.
- Integrated-head note: `dsh-host-webserver` now has route/admission/config machinery in `u007c`; compose it instead of recreating a router table.
- Gates: `cargo check --locked -p dsh-app-web --all-targets`; isolated host boots with no wildcard bind; readiness is false before bind.

### WH-02 — Serve compiled Rust/WASM static assets through the existing static owner

- Target: `rust/apps/web/src/webhost/assets.rs`
- Depends on: WH-01, WC-01
- Consumes: `dsh-host-frontend-static`
- Work: adapt compiled WASM/CSS/font/image assets to the `u009b` static contract; add `.wasm` MIME handling; preserve traversal, malformed escape, ETag/304 and HEAD behavior. Prefer immutable hash-addressed asset URLs with a revalidated boot document.
- Gates: traversal/malformed URI/304/HEAD fixture; no Vite/tsdown/React files in asset manifest.

### WH-03 — Compose browser admission and launch-token exchange

- Target: `rust/apps/web/src/webhost/admission.rs`
- Depends on: WH-01
- Consumes: `dsh-host-authentication-token`, `dsh-host-webserver`, `dsh-host-authentication-desktop` where authority policy is shared
- Work: wire process launch-token exchange to signed authority-scoped cookies, central route admission, Origin validation and peer lifetime. Do not duplicate HMAC/cookie serialization logic now present in `u010c/browser_auth.rs`.
- Gates: valid launch token redirects once; malformed signature/authority/Origin rejection; SameSite/HttpOnly/Secure attributes; no token in browser-readable storage.

### WH-04 — Bridge unary HTTP RPC to canonical Gateway dispatch

- Target: `rust/apps/web/src/webhost/unary_api.rs`
- Depends on: WH-01, WH-03
- Consumes: `dsh-api-gateway`, `dsh-client-connection` protocol contracts only as needed for test fixtures, controller host services
- Work: implement `POST /api/{*endpoint}` envelope validation, body cap, exact rpcId echo and canonical dispatch. Reconcile root host/Gateway transport code with `u001` once; do not create a third implementation.
- Gates: exact-key fixtures; wrong rpcId/replayed response rejection; body cap; client disconnect cancels invocation.

### WH-05 — Mount `/api/remote.mux` as a WebSocket upgrade

- Target: `rust/apps/web/src/webhost/remote_mux.rs`
- Depends on: WH-03, WH-04
- Consumes: `dsh-api-gateway` mux server, `dsh-host-webserver` upgrade registration
- Work: adapt Axum upgrade to the canonical mux socket owner, pin admitted Peer, enforce text-only frames, heartbeat, ordered writer and cleanup. Resolve compression explicitly: implement permessage-deflate through an appropriate carrier or document/deploy no compression.
- Gates: duplicate stream id/malformed frame/binary close fixtures; bounded uplink; ordered downlink; peer disposal close.

### WH-06 — Add browser CSP/security headers

- Target: `rust/apps/web/src/webhost/security.rs`, `boot_document.rs`
- Depends on: WH-02
- Work: Rust-generated boot document, CSP, `nosniff`, referrer/permissions policy and no broad CORS. Minimize inline script/style; use generated external loader or nonce/hash.
- Gates: response header fixture; payload audit proves no handwritten JavaScript; frame/object/base-uri restrictions present.

### WC-01 — Create the wasm32 Leptos client entry and build manifest

- Target: `rust/crates/client/web/src/webclient/boot.rs`, `app.rs`
- Depends on: none
- Consumes: Leptos, `wasm-bindgen`, `web-sys`, `dsh-client-ui-leptos` once created
- Work: establish wasm32 target configuration, panic hook, boot configuration type, root mount and asset naming contract. The existing `u143c` unit is GPUI boot compatibility evidence; keep it untouched.
- Gates: `cargo check --locked -p dsh-client-web --target wasm32-unknown-unknown`; dependency tree contains no `gpui` or host persistence crates.

### WC-02 — Implement browser unary fetch transport

- Target: `rust/crates/client/web/src/webclient/transport/fetch.rs`
- Depends on: WC-01
- Consumes: unary envelope contracts from `dsh-client-connection`/`dsh-api-gateway` after wasm-safe extraction
- Work: implement fetch POST, abort, exact response validation, multipart attachment decode boundary and failure classification.
- Gates: strict envelope fixtures in wasm/browser test harness; abort does not publish stale response.

### WC-03 — Implement browser WebSocket mux carrier

- Target: `rust/crates/client/web/src/webclient/transport/websocket.rs`
- Depends on: WC-01
- Consumes: `MuxSocketFactory` seam and frame contracts from `dsh-api-gateway`
- Work: implement browser WebSocket lifecycle, text-only sends/receives, close classification and ordered writer behind the existing carrier-neutral seam.
- Gates: frame roundtrip; error/close classification; send-after-close and binary handling fixtures.

### WC-04 — Drive connection generations and reconnect recovery in WASM

- Target: `rust/crates/client/web/src/webclient/transport/recovery_driver.rs`
- Depends on: WC-02, WC-03
- Consumes: `dsh-client-connection` recovery semantics after extracting wasm-safe timing/state
- Work: adapt integrated `ConnectionController` behavior to browser clocks/jitter/online events without importing Tokio/GPUI into the browser graph. Attach listeners before declaring readiness.
- Gates: reconnect generation monotonicity; stale generation events rejected; offline/online transition fixture; readiness timeout/warning behavior.

### UC-01 — Create `dsh-client-ui-core` as a wasm-safe neutral crate

- Target: `rust/crates/client/ui-core/src/`
- Depends on: none
- Work: create crate skeleton and dependency ceiling. Initially allow serde/narrow utility crates only. No GPUI, Leptos, web-sys, Tokio, host services or persistence.
- Gates: host `cargo check`; wasm target check; dependency-tree audit.

### UC-02 — Move layout, theme token and locale-neutral primitives into ui-core

- Target: `rust/crates/client/ui-core/src/layout.rs`, `theme.rs`, `locale.rs`
- Depends on: UC-01
- Consumes/extracts from: `dsh-ui-prelude`, `dsh-client-ui-layout/u147a`, locale crates
- Work: extract column solving/breakpoints, token identity/palette data and locale fallback/interpolation types. Keep GPUI re-exports/adapters compiling.
- Gates: `cargo check --locked -p dsh-gpui --all-targets`; layout/locale fixture parity.

### UC-03 — Move composer draft, submit machine and input policy into ui-core

- Target: `rust/crates/client/ui-core/src/composer/`
- Depends on: UC-01
- Consumes/extracts from: `ui-conversation/u117a/draft.rs`, `input_machine.rs`, `user_text_document.rs`, existing GPUI composer types
- Work: unify draft/caret/undo/command-claim/submit effects. Browser adapter owns DOM selection/IME; GPUI owns native input.
- Gates: machine fixture parity with TypeScript oracle; Unicode offset tests; GPUI composer regression check.

### UC-04 — Move conversation/chat/scroll/shortcut view models into ui-core

- Target: `rust/crates/client/ui-core/src/conversation/`, `chat/`, `scroll.rs`, `shortcuts.rs`
- Depends on: UC-01
- Consumes/extracts from: `ui-conversation/u117a/assembler.rs`, `ui-chat/u115a/model.rs`, `projection.rs`, `process.rs`, `scroll.rs`, `ui-workspace/u163a/tree.rs`, `navigation.rs`, `shortcuts.rs`
- Work: preserve pure folds/projections, replace GPUI scalar/types with neutral units, keep render functions in adapters.
- Gates: durable event order/cursor fixtures; row projection snapshot fixture; `dsh-gpui` check.

### UL-01 — Create `dsh-client-ui-leptos` primitive adapter crate

- Target: `rust/crates/client/ui-leptos/src/primitives/`
- Depends on: UC-01
- Work: create Leptos adapter crate with buttons/inputs/menu/modal/focus primitives and accessibility conventions. No protocol or business logic.
- Gates: wasm check; no GPUI dependency; primitive DOM fixture.

### UL-02 — Implement Leptos AppFrame and shell slot composition

- Target: `rust/crates/client/ui-leptos/src/shell/`
- Depends on: UC-02, UL-01
- Consumes: JSX IR mapping for `packages/client/ui-layout/src/client/AppFrame.tsx` and slot/registry contracts
- Work: CSS grid/flex shell, sidebar/rightbar tracks, drag handles, pointer capture and composition slots. Translate DOM structure, not React runtime semantics.
- Gates: JSX IR checklist complete; layout interaction fixture; GPUI shell still passes native fixture.

### UL-03 — Implement browser theme, locale, keyboard and clipboard adapters

- Target: `rust/crates/client/ui-leptos/src/platform/`
- Depends on: UC-02, UL-01
- Work: install CSS variables/static assets, DOM keyboard-to-command adapter, focus modality, clipboard and browser storage preference adapter.
- Gates: locale fallback fixture; key arbitration fixture; no hardcoded copy outside typed locale catalogs.

### CV-01 — Implement streaming transcript Leptos adapter

- Target: `rust/crates/client/ui-leptos/src/conversation/`
- Depends on: UC-04, UL-02, WC-04
- Work: keyed rows, process groups, markdown DOM rendering, virtualization/follow-bottom behavior and streaming overlay binding.
- Gates: keyless recorded-session browser fixture; streamed revision ordering; scroll anchoring/prepend compensation fixture.

### CV-02 — Implement browser composer, attachments and drag-drop

- Target: `rust/crates/client/ui-leptos/src/composer/`, `rust/crates/client/web/src/webclient/platform.rs`
- Depends on: UC-03, UL-03, CV-01
- Work: controlled editor/contenteditable decision, paste/drop/File API upload adapters, chips/references/quotes, submit/cancel and upload progress.
- Gates: Unicode/IME fixture; attachment cancellation/retry; malicious paste sanitization; no host path trust.

### CV-03 — Implement workspace/session navigation and first end-to-end browser turn

- Target: `rust/crates/client/ui-leptos/src/workspace/`, `rust/crates/client/web/src/webclient/app.rs`
- Depends on: CV-01, WH-05
- Work: workspace/session pickers, activation, sidebar rows/actions, reconnect display and complete send/stream/cancel/reconnect turn against a keyless fixture.
- Gates: browser end-to-end fixture; keyless recorded-session parity; `dsh-gpui` regression check; payload/runtime audit.

## Global validation gates

1. `cargo fmt --all -- --check`
2. `cargo check --locked -p dsh-app-web --all-targets`
3. `cargo check --locked -p dsh-client-web --target wasm32-unknown-unknown`
4. `cargo check --locked -p dsh-gpui --all-targets` after every extraction
5. dependency audit: no `gpui` under `dsh-client-web`/`dsh-client-ui-leptos`; no `leptos`/`web-sys` under `dsh-gpui`
6. host fixture: auth, Origin, static traversal/cache, unary envelope, mux frame/backpressure/cancellation/reconnect
7. browser fixture: keyless recorded-session streaming turn, Unicode composer, attachments, keyboard and scroll behavior
8. payload audit: no Electron, React, TypeScript compiler/runtime, Vite/tsdown runtime, handwritten JavaScript; generated wasm-bindgen glue only
9. security audit: CSP, cookie attributes, no broad CORS, no raw HTML injection
10. migration ownership audit: no edits under existing `src/units/uNNN` by these lanes unless separately assigned

## Explicitly deferred lanes

- SSR/hydration optimization after CSR parity.
- Plugin-market dynamic web UI contributions beyond statically compiled official surfaces.
- Full settings/jobs/workflows/terminal/browser/document preview expansion after the first vertical slice.
- Plugin/preset/model browser adapters (`b42/u142b`, integrated `u154a/u154b`, `b45/u151a`, `b46/u151b,u153a,u157a-u157c`) after the core slice; host plugin loading, preset registries and LLM providers remain host-owned.
- Byte-bearing multipart attachments end-to-end if the Gateway `RemoteValue` facade is still unavailable.
- permessage-deflate if the selected carrier cannot implement it; this must be documented and tested rather than silently assumed.
