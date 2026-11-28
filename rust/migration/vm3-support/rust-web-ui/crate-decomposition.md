# Crate decomposition for the Rust web UI

This decomposition preserves the existing migration ownership model. It does not edit production crates. The `webhost/`, `webclient/`, `ui-core/` and `ui-leptos/` names below are proposed integration-owned scopes because they are disjoint from all existing `src/units/uNNN` migration directories; the migration controller still must record that allocation before implementation.

## 1. `rust/apps/web` — `dsh-app-web`

Role: browser-facing Axum host application. At integrated head `57a22bc1c9` the crate exists and `src/units/u017b` preserves web boot/error compatibility data, but there is no browser host assembly. Add composition in a disjoint `webhost/` scope rather than rewriting `u017b`.

### Owned responsibilities

| Module | Responsibility |
|---|---|
| `src/webhost/server.rs` | `WebHostOptions`, startup, lifecycle state, graceful shutdown and final Router assembly. Reuse `dsh-host` readiness/lifecycle invariants rather than copying them. |
| `src/webhost/assets.rs` | Static WASM/CSS/font/image/icon serving, exact MIME types, ETag/cache policy, GET/HEAD behavior, traversal rejection, index fallback and boot asset manifest. |
| `src/webhost/admission.rs` | Browser launch-token exchange, signed-cookie verification, authority/Host validation, Origin validation, API peer lifetime and admission bridge. Compose the integrated cryptographic/format behavior in `dsh-host-authentication-token`; do not duplicate HMAC, cookie serialization or expiry logic. |
| `src/webhost/unary_api.rs` | `POST /api/{*endpoint}` envelope handling and canonical `TypertGateway` unary dispatch. This module must reconcile existing partial `dsh-host::rpc` and Gateway `u001` behavior, not add a third implementation. |
| `src/webhost/remote_mux.rs` | `/api/remote.mux` upgrade and adaptation into the Gateway mux server. Pins the admitted Peer for the socket lifetime and enforces cancellation/backpressure/close behavior. |
| `src/webhost/security.rs` | CSP and browser security headers. |
| `src/webhost/boot_document.rs` | Rust-generated index HTML and typed boot JSON. No handwritten JavaScript and no TypeScript module graph. |

### Consumed crates

- Host/protocol: `dsh-host`, `dsh-api-gateway`, `dsh-api-remotes`, `dsh-host-webserver`, `dsh-host-frontend-static`, `dsh-host-authentication-token`, `dsh-host-authentication-desktop`.
- Composition/backend: `dsh-bundle-web-app`, `dsh-core-session`, `dsh-core-agent-loop`, controller crates (`dsh-api-session-controller`, `dsh-api-workspace-controller`, `dsh-api-settings-controller`, `dsh-api-job-controller`, `dsh-api-terminal-controller`, `dsh-api-workspace-files`), attachment/credentials/storage owning crates.

### Explicit non-responsibilities

- No session database or persistence-file reads outside owning services.
- No controller/business reimplementation.
- No DOM, Leptos or browser presentation logic.
- No Leptos server functions for product operations.
- No serving of the legacy React/Vite client.

## 2. `rust/crates/client/web` — `dsh-client-web`

Role: Rust/WASM browser application composition root. At integrated head `57a22bc1c9` the crate exists, but `src/units/u143c` is a GPUI native boot/fallback implementation (`mount.rs` imports GPUI and implements `Render`). Add the browser composition root in a disjoint `webclient/` scope.

### Owned responsibilities

| Module | Responsibility |
|---|---|
| `src/webclient/boot.rs` | WASM entry, panic hook, typed boot configuration, root mount, initial connection creation. |
| `src/webclient/app.rs` | Feature composition, top-level routing state, session/workspace activation and Leptos root component assembly. |
| `src/webclient/transport/fetch.rs` | Browser Fetch implementation of the transport-neutral unary RPC carrier, including abort and multipart byte handling. |
| `src/webclient/transport/websocket.rs` | `web-sys` WebSocket adapter for the existing mux protocol. |
| `src/webclient/transport/recovery_driver.rs` | WASM clock, jitter, online/offline events, readiness deadline and quiescent reconnect driver around `dsh-client-connection` recovery logic. |
| `src/webclient/platform.rs` | Browser-only local storage, clipboard, visibility, online state and file picker/File API adapters. |

### Consumed crates

- Presentation: `dsh-client-ui-leptos`, `dsh-client-ui-core`.
- Protocol/client models: `dsh-client-connection`, client faces of `dsh-api-session-controller` and `dsh-api-workspace-controller`, `dsh-client-store`, `dsh-client-locale`, `dsh-client-shortcuts`, `dsh-client-resources`, `dsh-client-file-upload`.
- Browser FFI: `leptos`, `wasm-bindgen`, `web-sys`, `js-sys`, `wasm-bindgen-futures` as needed.

### Explicit non-responsibilities

- No GPUI imports.
- No host service implementations or persistence access.
- No ad hoc REST endpoints when a Typert Remote method exists.
- No TypeScript/JavaScript plugin module interpreter.
- No duplication of state machines owned by `dsh-client-ui-core` or client model crates.

## 3. Proposed `rust/crates/client/ui-core` — `dsh-client-ui-core`

Role: platform-neutral UI/domain state shared by GPUI and browser adapters. This crate does not exist at the integrated baseline and is required because `dsh-ui-prelude` currently depends on GPUI.

### Owned responsibilities

| Module | Contents |
|---|---|
| `layout` | Column solve, breakpoints, drawer/docked intent, panel width constraints. Source evidence: `rust/crates/ui-prelude/src/layout.rs` already ports `compute_columns`. |
| `theme` | Theme preference, token/palette identity, font/asset identifiers. Rendering stays outside. |
| `locale` | Locale identity, catalog lookup/fallback types and interpolation data. Browser/GPUI font and text shaping stay outside. |
| `composer` | Draft snapshots, caret/selection/undo semantics, command claim and submit state machine, semantic attachments/references/quotes. Oracle evidence: `packages/client/ui-conversation/src/client/input/machine.ts:3` explicitly says zero React/DOM/Cordis. |
| `conversation` | Conversation event envelopes, target-neutral nodes, snapshot identity, grouping and stream folding. Existing starting point: `rust/crates/client/ui-conversation/src/units/u117a/assembler.rs`. |
| `chat` | Chat rows/process projections, token/format helpers and view data. Integrated extraction seeds include `model.rs`, `projection.rs`, `process.rs` and `scroll.rs`; GPUI rendering remains in `view.rs`, `markdown_view.rs` and `transcript.rs`. |
| `scroll` | Bottom-follow intent, reader anchoring and virtualization planning over abstract numeric units. GPUI `ScrollHandle` and DOM scroll APIs are adapters. |
| `shortcuts` | Command identity, keymap data, conflict/arbitration and platform shortcut policy. Physical event translation stays outside. |

### Dependency ceiling

Allowed initially: `serde`, `serde_json`, narrow utility/unicode crates and possibly `dsh-prelude` after a wasm/feature audit. Forbidden: `gpui`, `leptos`, `web-sys`, `tokio`, host services, storage backends and browser APIs.

## 4. Proposed `rust/crates/client/ui-leptos` — `dsh-client-ui-leptos`

Role: browser-only Leptos render adapter library. Keeping it separate from `dsh-client-web` prevents the application root from becoming a monolith and lets component lanes be independently validated.

### Owned responsibilities

| Module | Contents |
|---|---|
| `primitives` | Buttons, inputs, menus, modal/top-layer focus, tooltips, icons, pills, rows and shared DOM accessibility behavior. |
| `markdown` | Safe rendering of neutral markdown nodes. Raw HTML is not rendered; code/math/document renderers are explicit adapters. |
| `shell` | Leptos AppFrame, sidebar/rightbar tracks, drag handles, document title and slot-like composition points. |
| `conversation` | Streaming transcript, process groups, markdown rows, virtualized scroll and follow-bottom behavior. |
| `composer` | Browser editor, chips, quotes, paste/drop/file-picker UI and upload progress presentation. |
| `workspace` | Workspace picker, session rows/actions and initial navigation. |
| `platform` | CSS variables/theme installation, browser keyboard events, clipboard, focus modality and responsive viewport signals. |

### Explicit non-responsibilities

- No wire protocol or business ownership.
- No durable state except browser-local presentation preferences routed through typed client storage contracts.
- No direct use of controller implementation crates; consume typed client faces and ui-core snapshots.

## 5. Existing `rust/crates/ui-prelude` — `dsh-ui-prelude`

Role: retain as GPUI-facing prelude/adapter for the desktop product. It currently re-exports GPUI and contains both neutral and GPUI-specific code. The migration path is:

1. Extract neutral logic into `dsh-client-ui-core` without changing behavior.
2. Re-export or consume that logic from `dsh-ui-prelude` so GPUI call sites do not churn wholesale.
3. Leave GPUI-only modules in `dsh-ui-prelude`: native input view, `ScrollHandle` integration, fonts/assets registration, window chrome, pixels/theme rendering and SVG/native controls.
4. Never import `dsh-ui-prelude` from `dsh-client-web` or `dsh-client-ui-leptos`.

## 6. Plugin, preset and model boundary

The integrated head already contains substantial host/model/preset/plugin machinery: examples include `dsh-llm-llm`, `dsh-preset-agent-preset-registry`, `dsh-boot-plugin-manager`, `dsh-boot-plugin-market`, and client UI crates `dsh-client-ui-agent-preset`, `dsh-client-ui-model-selection`, `dsh-client-ui-plugin-manager` and `dsh-client-ui-plugin-market`. The boundary is unchanged:

- `dsh-app-web` composes host-side plugin loading, preset registries, model providers and their controller/service faces. LLM streaming remains host-owned and reaches the browser as session/controller events.
- `dsh-client-web` never links LLM provider, preset registry, plugin loader, plugin market index or host persistence implementation crates. It consumes typed Remote client faces and immutable UI models.
- The existing client UI crates are behavioral evidence and extraction sources, but most declare `dsh-ui-prelude` and therefore remain GPUI-coupled. Model/preset/plugin browser adapters belong in later `dsh-client-ui-leptos` lanes after the core conversation slice.
- Dynamic TypeScript script-realm plugin UI is not part of the Rust web product. v1 may statically compile official Rust UI contributions; arbitrary third-party dynamic UI requires a separate WASM component sandbox decision.

Relevant VM4 ownership inputs: model selection `b42/u142b`; plugin manager `b45/u151a`, `b46/u151b,u153a`; plugin market `b46/u157a-u157c`; host plugin manager `b28/u094a-u094c`; host plugin market `b30/u099b`; LLM core `b24/u085a-u085c`; preset host crates `b30/u102a,u103b`. Integrated agent-preset UI exists under `u154a/u154b` even though some completed units are excluded from `manifest-50.json`'s remaining-work list.

## 7. Feature crate policy

Existing migration crates such as `dsh-client-ui-conversation`, `dsh-client-ui-chat`, `dsh-client-ui-layout`, `dsh-client-ui-theme`, `dsh-client-ui-primitives` and `dsh-client-ui-workspace` remain the behavioral source owners. At the integrated head many already contain substantial neutral modules, but their manifests depend on `dsh-ui-prelude`; therefore the browser implementation must extract contracts or introduce wasm-safe feature boundaries rather than importing those crates wholesale or forking behavior.

Recommended internal shape after integration:

```text
dsh-client-ui-<feature>
  core/     wasm-safe state machines, projections, locale keys, contracts
  gpui/     optional native adapter pieces where not centralized in ui-prelude/app shell

dsh-client-ui-leptos
  <feature>/ browser DOM adapter consuming public core contracts
```

Do not move every feature into new crates. Use `dsh-client-ui-core` only for contracts shared by multiple features or required by both first-party shells. Feature-private neutral logic remains in its owning feature crate behind wasm-compatible modules/features.

## 8. Dependency direction

```text
dsh-app-web
  → host controllers/services/protocol owners

dsh-client-web
  → dsh-client-ui-leptos
  → browser transport adapters
  → client model/protocol crates

dsh-client-ui-leptos
  → dsh-client-ui-core + browser FFI

GPUI shell / dsh-ui-prelude
  → dsh-client-ui-core + gpui

dsh-client-ui-core
  → no shell, browser, host, tokio, or persistence dependencies
```

Violation checks belong in `cargo tree` gates listed in `implementation-lanes.json`.
