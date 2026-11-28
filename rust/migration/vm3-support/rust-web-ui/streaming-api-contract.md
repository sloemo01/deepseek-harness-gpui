# Browser host streaming and API contract

Integrated-head evidence: `57a22bc1c9747bb065bf72aa8a7435697f503641`. This document is a contract for the Rust web host/client, not permission to implement production code.

## Transport decision

Use the existing Typert Remote transports:

1. `POST /api/{*endpoint}` for unary Remote methods.
2. `GET /api/remote.mux` upgraded to WebSocket for bidirectional logical streams.

Do not add SSE as the primary browser streaming API in v1. The existing mux already multiplexes many logical streams over one socket, carries uplink items and cancellation from client to server, and has client/server frame parsers and lifecycle behavior in `rust/crates/api/gateway`. SSE cannot replace that behavior without inventing a second upload/cancel path and a second reconnect contract. A future read-only mirror/projection may use SSE, but it must not split authoritative product operations across protocols.

The integrated Gateway root defines `/api/remote.mux` at `rust/crates/api/gateway/src/stream.rs:15`, strict client frames at lines 30-49, strict server frames at lines 51-65, close behavior at lines 21-28, and the compression threshold at line 19. Migration unit `u001` implements mux runtime behavior; its README lists bounded uplink accounting, duplicate stream ids, production-order downlink writes, backlog pressure, heartbeat, cancellation and close isolation (`rust/crates/api/gateway/src/units/u001/README.md:7-14`).

## HTTP surface

### Boot document

`GET /` and `GET /index.html`:

- require browser authentication except where the webserver/admission owner deliberately permits the launch-token exchange path;
- generate HTML in Rust;
- reference immutable static assets by exact URL;
- embed no handwritten JavaScript;
- may embed typed boot JSON (`origin`, feature flags, locale/theme defaults, asset manifest hash) as serialized data;
- set CSP and security headers.

The stock index-injection compatibility concept already exists in `rust/apps/web/src/units/u017b/mod.rs`, and the integrated webserver has injection hooks in `rust/crates/host/webserver/src/units/u007c/server.rs`. The browser product should use those seams only for Rust-generated static scripts/assets required by WASM loading. No legacy script-realm plugin loading is implied.

### Static assets

`GET/HEAD /<asset>`:

- serve only from the compiled Rust web asset root;
- reject malformed escapes before classification and reject traversal outside the root with `403`;
- `404` static misses;
- `405` with `Allow: GET, HEAD` for unsupported methods;
- weak SHA-1/base64url ETag over exact file bytes and `Cache-Control: no-cache` for parity-sensitive mutable assets;
- prefer immutable, hash-addressed assets for the compiled WASM/CSS payload so they can use long-lived immutable caching once the boot document is revalidated.

Integrated evidence: `rust/crates/host/frontend-static/src/units/u009b/static_server.rs:83-112` resolves and classifies paths; `:129-151` orders method, abort, traversal and index/file handling; `:154-197` implements file MIME/ETag/HEAD behavior. The current MIME table is legacy-frontend-centric and omits `.wasm`; add it in the web asset integration lane rather than treating this as a reason to fork static serving.

### Unary API

`POST /api/{*endpoint}`:

- authenticate first;
- cap request bodies at the canonical `MAX_REQUEST_BODY_BYTES` from the host/Gateway owner;
- accept exactly the Typert unary envelope: `{ "type":"client-request", "rpcId": string, "method": string, "payload": RemoteJson }`;
- validate exact keys and reject wrong envelope types;
- dispatch through the canonical `TypertGateway`/RPC router with the admitted Peer;
- emit `{ "type":"server-response", "rpcId": same-id, "result": ... }` with exact correlation;
- preserve omitted-versus-null semantics where the wire contract requires it;
- support binary attachments using the connection owner's multipart framing once byte-bearing `RemoteValue` is available.

Integrated client-side evidence: `rust/crates/client/connection/src/units/u139a/rpc.rs:54-90` defines the request/response envelope and strict serialization path; `:128-155` defines Peer identity and interactions; `:169-260` defines in-process endpoint/interceptor routing.

Cancellation must connect client disconnect, request lifetime and Gateway invocation cancellation. This is a validation gate, not an assumption.

### WebSocket mux

`GET /api/remote.mux` with valid WebSocket upgrade headers:

- authenticate before upgrade;
- validate `Origin` exactly as the authority policy requires;
- pin one admitted Peer to the socket lifetime;
- pass the upgraded socket to the canonical Remote mux server implementation;
- text frames only; binary frames close `1003`/`text messages required`;
- malformed frames close `1008`/`invalid Remote stream request`;
- duplicate stream id is a protocol violation;
- unknown-stream non-open frames are dropped rather than killing the socket;
- downlink frames are produced in one ordered writer;
- peer disposal closes `1001`/`peer left`;
- missed heartbeat policy terminates dead sockets.

The compression contract is unresolved: Gateway documents a compression threshold, but `tokio-tungstenite` 0.27 does not implement `permessage-deflate` (`u001/README.md:43`). The integration lane must choose between a carrier that supports it and an explicit documented no-compression deployment mode; it must not silently claim compression.

## Wire frame semantics

Client-to-server logical stream frames:

```json
{"type":"open","streamId":"...","endpoint":"...","payload":{}}
{"type":"item","streamId":"...","value":{}}
{"type":"end","streamId":"..."}
{"type":"cancel","streamId":"..."}
```

Server-to-client frames:

```json
{"type":"item","streamId":"...","value":{}}
{"type":"error","streamId":"...","error":{}}
{"type":"end","streamId":"..."}
```

Exact keys are part of the contract. At top-level `value`, omission means JavaScript `undefined` and is represented in Rust as `None`; JSON `null` is `Some(Value::Null)`. Browser Rust serializers/deserializers must preserve that distinction even though the browser itself is Rust.

## Reconnect, cancellation and recovery

### Logical stream behavior

- Client cancellation sends a `cancel` frame for the logical stream and disposes local read state.
- Server cancellation or peer loss fails/closes affected logical streams; downstream consumers receive stable Remote failures.
- Reconnect creates a new physical WebSocket and new logical stream generation. In-flight invocations are not assumed durable unless the owning client stream supervisor explicitly reconnects that endpoint.
- Snapshot/journal supervisors own cursor continuity, gap repair, duplicate removal and notification holdback. UI adapters never infer missing events themselves.

Gateway `u001` already implements reconnecting stream, snapshot stream and journal stream supervisors, including generation acceptance and cursor continuity (`README.md:10-11`).

### Browser carrier behavior

The browser needs a WASM implementation of the existing `MuxSocketFactory`/`ClientUnaryRpc` seams:

- unary fetch uses `web-sys`/`wasm-bindgen` fetch and exposes abort;
- WebSocket maps browser open/message/error/close into the carrier-neutral socket contract;
- browser online/offline events feed the recovery controller's network-state input;
- reconnect jitter uses a WASM-compatible random source and clock;
- tab suspension may delay timers, so server heartbeat is authoritative for stale physical sockets.

The integrated connection unit contains both a Tokio-oriented `controller.rs` and a pure effect-driven recovery state machine in `rust/crates/client/connection/src/units/u139a/recovery.rs` (`Timing`, generation effects, cancellation reasons and retry scheduling). Use the effect-driven `recovery.rs` semantics for the browser, driven by a WASM clock/jitter/online-event adapter. Because the crate manifest still depends on `dsh-ui-prelude` and Tokio, the browser lane must introduce a wasm-safe feature/package boundary rather than importing the crate as currently shaped.

## Authentication, admission and cookies

Use the integrated authentication-token behavior rather than inventing a browser login system:

- process launch token is random per process owner and retained across reloads (`rust/crates/host/authentication-token/src/units/u010c/browser_auth.rs:39-58`);
- cookies are HMAC-SHA256 signed, authority-scoped and use the generated `dsh-auth-` prefix (`:24-31`, `:101-110`);
- cookie verification uses constant-time equality (`:95-105`);
- unauthorized API access returns the explicit local-user guidance body (`:33-34`);
- cookie attributes include `Max-Age`, `Path=/`, `Expires`, `HttpOnly`, `SameSite=Strict`, and `Secure` on HTTPS, matching the oracle behavior identified in the pre-integration evidence.

The web host should honor the integrated webserver's central route admission model rather than sprinkling checks in handlers. `WebAuthenticationRule` and `WebAdmission` are defined at `rust/crates/host/webserver/src/units/u007c/server.rs:82-125`; exact/prefix resource and exact upgrade registration appear at `:186-211`; wildcard hosts are rejected during config validation at `:363-374`.

### Origin and cross-site policy

- Validate `Host`/authority consistently with the cookie's authority scope.
- Validate WebSocket `Origin` for cookie-authenticated requests; do not rely on SameSite alone.
- Do not enable broad CORS. Browser product traffic is same-origin. Any future explicit remote control API gets a separately audited credential model.
- Never put bearer tokens in browser `localStorage` or readable JavaScript state. Browser memory is not a persistence boundary.
- Launch-token exchange is a one-time redirect/cookie-issuing flow; after exchange, the client uses cookies automatically.

## Security headers

Minimum CSP direction for CSR WASM:

```text
default-src 'self';
script-src 'self' 'wasm-unsafe-eval';
connect-src 'self';
img-src 'self' blob: data:;
style-src 'self' 'unsafe-inline';
font-src 'self' data:;
object-src 'none';
base-uri 'none';
frame-ancestors 'none';
form-action 'self'
```

`connect-src` remains same-origin. If a target browser requires explicit WebSocket schemes despite `'self'`, generate the exact same-authority `ws://host` or `wss://host` source; never use broad `ws:`/`wss:` scheme-only entries.

`script-src` must be narrowed after measuring the actual generated loader. Prefer a Rust-generated external loader file over inline script. If wasm-bindgen requires inline boot invocation, use a hash/nonce generated per boot response, not `'unsafe-inline'` for scripts. CSS inline allowance is a temporary migration concession because Leptos/component style injection may require it; remove it if static CSS suffices.

Additional headers: `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` or the narrowest compatible policy, `Permissions-Policy` denying camera/microphone/geolocation unless a feature explicitly needs them, and HSTS only for HTTPS deployments that control the host.

## Persistence and service access boundary

The browser is a remote client. It must not link host persistence, workspace, credential, attachment storage, terminal or controller implementation crates. All durable access flows through Remote methods:

- session/workspace controller client faces for session state;
- attachment upload client faces for binary upload;
- workspace-file client faces for permitted file reads/previews;
- settings controller faces for settings;
- job/terminal/document/browser feature client faces for their panels.

The host composes those services but exposes only protocol surfaces. This prevents the browser bundle from accidentally gaining filesystem authority merely because Rust makes linking easy.

## Performance and backpressure requirements

- One ordered WebSocket writer owns downlink frames; no interleaving partial frames.
- Logical uplink byte accounting is bounded; overflow is a protocol violation.
- Snapshot payloads should be immutable snapshots with stable row/node identities so Leptos keyed rendering and signals can avoid full-tree invalidation.
- The UI may batch rendering, but must not reorder durable events or drop required cursor facts.
- Large binary values never traverse JSON text frames; use unary multipart/attachment lanes or explicit upload/download endpoints owned by the relevant service.
- Static WASM must be gzip/brotli compressed at HTTP level where the webserver config supports it; this is distinct from unresolved permessage-deflate for WebSocket.

## Contract validation fixtures

The first implementation must include host-side and browser-side fixture tests for:

1. valid unary request/response correlation and exact-key rejection;
2. fetch abort cancellation;
3. WebSocket open/item/end/cancel ordering;
4. omitted versus null item value;
5. duplicate stream id, binary frame and malformed frame close codes;
6. cancellation propagating to method invocation;
7. reconnect generation invalidating stale events;
8. cursor gap repair before publication;
9. launch-token cookie issuance, malformed signature rejection and authority mismatch;
10. traversal, malformed URI escape, ETag/304 and HEAD behavior;
11. CSP/header presence and absence of broad CORS;
12. WASM bundle dependency audit: no GPUI, host persistence, Electron, React, TypeScript/Vite runtime or handwritten JavaScript.
