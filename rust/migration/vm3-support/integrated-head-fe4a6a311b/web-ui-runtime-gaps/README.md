# Rust web UI integrated-head runtime/product gap audit

Audit commit: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`)  
Lane: `web-ui-runtime-gaps`  
Method: read-only static inspection with ripgrep and Python scanning only. No `cargo check/build/test`, broad compilation, git mutation, or production-file edit was performed.

## Executive summary

The Rust browser implementation is **not yet a runnable product** at the integrated head. The inspected protocol pieces are substantial: the Axum host has canonical unary dispatch, a Remote stream mux, admission/security/static-file modules, and the browser crate has canonical fetch/WebSocket/recovery transport modules. The client also uses correct Typert envelope keys and several correct Session/Workspace wire shapes.

However, static integration evidence shows three blocking layers:

1. **No runnable artifact/product path:** `rust/apps/web` has no `src/main.rs`, no repository-owned HTML entry, no wasm-bindgen asset generation path, and zero `WebHostState::production(...)` call sites.
2. **Runtime composition contracts are disconnected:** boot config is parsed then discarded; exact raw-byte upload routes are absent; canonical browser transport/recovery is implemented but unused; TLS/public-url startup options do not reach the web host.
3. **Product surface is a minimal shell, not parity:** BrowserApp mounts only workspace navigation, a simplified transcript, and a composer. It wires 13 unary endpoints plus 2 streams, while the oracle client has 65 `packages/client/ui-*` packages, 263 web e2e files, and roughly 1565 client source files / 230858 lines. Most migrated Rust `ui-*` crates are GPUI-oriented rather than browser/Leptos UI.

Result: even if compilation succeeds, the current browser UI cannot be built/launched as a complete web product through repository-owned integration. If manually assembled, it would provide only a narrow first-useful chat shell with major runtime and product gaps.

## Counts

- Defects: **16**
- Critical: **3**
- High: **10**
- Medium: **3**
- Low: **0**
- Rust browser unary endpoints wired: **13**
- Rust browser stream endpoints wired: **2**
- Oracle web e2e files: **263**
- Oracle client UI packages: **65**

## What is wired

### Host/runtime surfaces

- `rust/apps/web/src/webhost/mod.rs:256-268` conditionally registers `/health`, `/connect`, `/api/remote.mux`, catch-all `/api/{*endpoint}`, and static fallback.
- `rust/apps/web/src/webhost/unary_api.rs` validates canonical unary HTTP shape, parses `client-request`, checks rpc ids, invokes `gateway.invoke_carrier`, and serializes canonical `server-response` values.
- `rust/apps/web/src/webhost/remote_mux.rs` hands the admitted WebSocket to `serve_remote_stream_mux_framed` with mux options.
- `rust/crates/client/web/src/webclient/app.rs` emits correct `client-request` envelopes with object-shaped `payload.args` and mux `open` frames with object-shaped `payload.args`.
- Browser wired unary endpoints: `commands/execute, session/cancel, session/create, session/list, session/prompt, session/rename, workspace/archiveSession, workspace/create, workspace/initializeDefault, workspace/pinSession, workspace/rename, workspace/unarchiveSession, workspace/unpinSession`.
- Browser wired stream endpoints: `session/follow, workspace/follow`.
- `session/follow` uses an address/activate/assistantStream/maxMessages shape, and `commands/execute` uses the oracle-confirmed `agentId`, `line`, and `submittedAttachments` keys.
- Upload intent is correct in shape: `POST /api/session/uploadFileBinary` as `application/octet-stream` with query parameters.

### Browser-capable UI crates

- `rust/crates/client/ui-leptos` contains browser components and foundational CSS.
- `rust/crates/client/ui-core` contains a richer conversation assembler and browser projection helpers.
- Most other migrated `ui-*` crates contain zero Leptos components and substantial GPUI references; see `ui-crate-inventory.csv`.

## Exact defect findings

### 1. `WEB-UI-001` — No launchable Rust web binary or browser artifact build pipeline exists (critical, high confidence)

- Area: `build/launch`; lane size: `xlarge`
- User impact: There is no reproducible way to produce the browser bundle or start the migrated web product, so end users cannot run it at all.
- Remediation scope: Create the Rust web artifact/build lane: wasm-bindgen glue generation, stylesheet hashing/copying, index template generation, executable target, and smoke fixture validation.
- Key evidence:
  - `integration-scan.json` rustAppsWebHasMainRs / rustAppsWebHtmlFiles / wasmArtifactBuildScripts: Static scan found no rust/apps/web/src/main.rs, no HTML file under rust/apps/web, and only metadata mentions of dsh_client_web_bg.wasm (not a generator).
  - `rust/crates/client/web/Cargo.toml` 7-16: The crate declares cdylib/rlib output and browser artifact metadata for dsh_client_web.js, dsh_client_web_bg.wasm, and dsh_client_web.css, but no checked-in or scripted producer is present.
  - `apps/web/src/main.ts` 1-37: The oracle has a browser entry that imports the web boot kernel and runs AppWebEntry from a real index page.

### 2. `WEB-UI-002` — The web host has no production composition root or real backend wiring (critical, high confidence)

- Area: `host/composition`; lane size: `xlarge`
- User impact: Even if the library compiles, there is no integrated process that connects the browser host to the real harness gateway and serves real assets.
- Remediation scope: Implement the web launch composition lane: profile/CLI entry, gateway/bundle composition, credential provider/process owner wiring, static dist discovery, and startup failure reporting.
- Dependencies: `WEB-UI-001`
- Key evidence:
  - `integration-scan.json` productionCallSites: Static scan found zero WebHostState::production(...) call sites in rust/.
  - `rust/apps/web/src/webhost/mod.rs` 169-177: production(config, gateway, process_owner, credentials) requires an already-composed TypertGatewayRuntime, ProcessOwner, and CredentialProvider.
  - `rust/apps/web/src/webhost/mod.rs` 40-54: WebHostConfig carries only bind/dist_index/security/app metadata; no composition root supplies gateway, credentials, process ownership, assets, or a dist index.
  - `packages/client/web/src/boot-client.ts` 62-84: The oracle web boot composes a manifest-driven client plugin tree before mounting the renderer.

### 3. `WEB-UI-003` — Boot configuration, API base, workspace/session deep links, and asset manifest are dead (high, high confidence)

- Area: `boot/routing`; lane size: `medium`
- User impact: Hosted/non-root deployments, desktop/browser transport overrides, deep links to a workspace or session, and cache-aware asset selection cannot work.
- Remediation scope: Implement the boot-routing lane: inject and validate boot config in the host, pass it into BrowserApp, resolve API/WebSocket/asset bases, and consume initial workspace/session routing.
- Dependencies: `WEB-UI-001, WEB-UI-002`
- Key evidence:
  - `rust/crates/client/web/src/webclient/boot.rs` 37-45: BootConfig declares api_base, asset_manifest, workspace_id, and session_id.
  - `rust/crates/client/web/src/webclient/boot.rs` 107-108: mount_boot(_config) explicitly discards the parsed config and mounts BrowserApp without parameters.
  - `rust/crates/client/web/src/webclient/app.rs` 61,82: Browser transport hardcodes the current-origin /api/remote.mux and /api/{endpoint} paths.
  - `integration-scan.json` bootConfigInjectionSites: No host-side dsh-boot-config or BOOT_CONFIG_ELEMENT_ID injection site exists outside the client parser.

### 4. `WEB-UI-004` — The exact raw-byte file-upload route is absent, so attachments cannot upload (high, high confidence)

- Area: `api/exact-routes`; lane size: `medium`
- User impact: Every attachment upload reaches the JSON-only catch-all and fails with 415 before reaching the implemented Rust upload service.
- Remediation scope: Wire the file-upload exact-route lane: add the upload unit to web host composition, register exact routes before unary dispatch, and browser-test file/image upload results.
- Dependencies: `WEB-UI-002`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 27,567-590: The browser posts application/octet-stream bytes to /api/session/uploadFileBinary.
  - `rust/apps/web/src/webhost/mod.rs` 263-264: The host registers only /api/remote.mux and a catch-all /api/{*endpoint} unary route; no exact-route registry is consulted first.
  - `rust/apps/web/src/webhost/unary_api.rs` 105-116: The catch-all route validates JSON unary requests and therefore rejects non-application/json upload bytes.
  - `integration-scan.json` fileUploadDependencyInAppWeb: rust/apps/web has no dsh-client-file-upload dependency or wiring.
  - `packages/client/file-upload/src/http-route.ts` 29-68: The oracle exact route accepts POST application/octet-stream, sessionId/name/mediaType query parameters, and returns a JSON result with status 200.

### 5. `WEB-UI-005` — The browser app bypasses the canonical typed transport, mux, and recovery driver (high, high confidence)

- Area: `transport/recovery`; lane size: `large`
- User impact: The app loses multipart byte support, uplink-stream support, typed carrier-loss classification, cancellation generation semantics, network-aware backoff/jitter, and future protocol fixes made in the canonical transport.
- Remediation scope: Replace hand-rolled app transport with the canonical browser transport lane: construct BrowserFetchUnary/BrowserWebSocketMux from boot config, expose typed stream handles, and drive reconnects through BrowserRecoveryDriver.
- Dependencies: `WEB-UI-003`
- Key evidence:
  - `integration-scan.json` appUsesCanonicalTransport: No BrowserFetchUnary, BrowserWebSocketMux, BrowserRecoveryDriver, or transport::wire reference occurs in app.rs or boot.rs.
  - `rust/crates/client/web/src/webclient/app.rs` 67-101,140-190: BrowserApp hand-rolls fetch JSON unary calls and its own WebSocket open/item/end parsing.
  - `rust/crates/client/web/src/webclient/app.rs` 26,969: Reconnection uses a fixed 700 ms timer rather than the shared recovery driver.
  - `packages/client/connection/src/client/rpc.ts` 34-66: The oracle browser transport uses the canonical client-request envelope and handles multipart binary responses.

### 6. `WEB-UI-006` — Unary byte attachments cannot cross the current host/client JSON path (medium, high confidence)

- Area: `wire/binary`; lane size: `medium`
- User impact: Any byte-returning API such as workspace file bytes cannot produce correct results on the current browser path, blocking file/media features.
- Remediation scope: Complete canonical multipart/binary unary support in the host and consume it through BrowserFetchUnary; validate one byte-valued endpoint end to end.
- Dependencies: `WEB-UI-005`
- Key evidence:
  - `rust/apps/web/src/webhost/unary_api.rs` 147-157: The host explicitly drops detached byte values because the serde_json facade cannot carry them and always returns attachments: Vec::new().
  - `rust/crates/client/web/src/webclient/app.rs` 96-99: The hand-rolled browser caller always parses the response as JSON.
  - `packages/client/connection/src/client/rpc.ts` 57-66: The oracle dispatches multipart responses through parseBinaryResponse rather than assuming JSON.

### 7. `WEB-UI-007` — Only a small subset of Session/Workspace Remote APIs is wired; paging and control APIs are missing (high, high confidence)

- Area: `api/session-workspace`; lane size: `large`
- User impact: Users cannot search or fork sessions, choose models, page older history, inspect/control state, edit queued prompts, use workspace-path opening, or perform several workspace operations.
- Remediation scope: Implement the Session/Workspace API coverage lane in vertical slices: model/catalog operations, search/fork/open path, history paging, queue/control state, then workspace delete/reorder parity.
- Dependencies: `WEB-UI-005`
- Key evidence:
  - `integration-scan.json` rustClientUnaryEndpoints / rustClientStreamEndpoints: The browser wires 13 unary endpoints and 2 stream endpoints: session list/create/rename/prompt/cancel, workspace create/initializeDefault/rename/pin/archive variants, session/follow, workspace/follow, and commands/execute.
  - `endpoint-coverage.csv` all rows: Oracle core decorators expose session search/create/selectModel/modelCatalog/openWorkspacePath/rename/fork/prompt/attachment/updateQueue/cancel/page/events/state/wait/follow/projections/control and workspace create/delete/reorder/follow operations; most are not wired.
  - `rust/crates/client/web/src/webclient/app.rs` 451-457: Session follow requests maxMessages: 50.
  - `rust/crates/client/web/src/webclient/app.rs` no session/page match: There is no session/page call, so history older than the follow snapshot cannot be loaded.
  - `packages/api/session-controller/src/index.ts` 483-604: Oracle methods include updateQueue, cancel, page, events, observeEvent/observeProjections/observeState, wait, follow, projections, and control.

### 8. `WEB-UI-008` — Transcript projection and rendering are lossy compared with the oracle and native shell (high, high confidence)

- Area: `ui/conversation`; lane size: `large`
- User impact: Tool calls/results, reasoning, process details, rich cards, attachments, turn navigation, fork/copy interactions, and long output are missing or flattened, making real sessions hard to inspect.
- Remediation scope: Implement the browser conversation lane: reuse the assembler, port event-to-node semantics, preserve full tool metadata, and add Leptos renderers for tool/turn/attachment rows before advanced cards.
- Dependencies: `WEB-UI-007`
- Key evidence:
  - `rust/crates/client/ui-core/src/conversation/browser.rs` 400-499: TranscriptProjection handles only a small set of user/assistant/tool/turn/command/error events and returns empty rows for unknown events.
  - `rust/crates/client/ui-core/src/conversation/browser.rs` 419-442: Tool output is flattened to text and truncated at 400 characters.
  - `rust/crates/client/ui-core/src/conversation/assembler.rs` 1-80: A richer ConversationAssembler exists in ui-core but BrowserApp uses the simplified browser projection instead.
  - `rust/apps/dsh-gpui/src/main.rs` 23,3956: The native shell uses dsh_client_ui_chat rows and render_row.
  - `packages/client/ui-chat/src/index.ts` 1-40: The oracle Chat package owns rich browser transcript behavior and cards.

### 9. `WEB-UI-009` — The browser client has no manifest/plugin/slot composition architecture; almost all migrated feature UI is GPUI-only (critical, high confidence)

- Area: `ui/client-architecture`; lane size: `xlarge`
- User impact: The browser build cannot grow into the oracle product by activating feature plugins or replacing renderers; porting GPUI units does not produce browser UI, so feature parity is structurally absent rather than merely incomplete.
- Remediation scope: Implement the browser client composition lane: define a WASM-compatible module/plugin registry and lifecycle, browser renderer/slot contracts, a static manifest, activation diagnostics, and migrate shell features behind slots.
- Dependencies: `WEB-UI-001, WEB-UI-003`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 1153-1194: BrowserApp mounts a fixed main layout with WorkspaceNavigator, ConversationTranscript, and ComposerPanel only.
  - `ui-crate-inventory.csv` all rows: Most migrated ui-* crates contain zero Leptos components and hundreds/thousands of GPUI references; only ui-leptos contains browser components.
  - `rust/crates/client/ui-chat/src/units/u115a/view.rs` 1-30: The migrated Chat view is explicitly native GPUI presentation.
  - `rust/crates/client/web/src/lib.rs` 8-12: Generated migration units are compiled only for non-wasm native-boot, not the browser target.
  - `packages/client/web/src/boot-client.ts` 22-32,71-84: The oracle requires module-system, renderer, layout, session, chat, sidebar, and status entries, composes all manifest rows through Loader, and audits activation.

### 10. `WEB-UI-010` — Workspace and session navigation are incomplete and can become stale (high, high confidence)

- Area: `ui/navigation`; lane size: `large`
- User impact: Users cannot manage the full workspace hierarchy or find/fork/open sessions; renamed/created/deleted entities can disappear or remain stale until manual refresh/reload.
- Remediation scope: Implement the navigation-management lane: continuous sidebar projection, session search/fork/open-path actions, workspace delete/reorder, accessible rename dialogs, and invalidation rules.
- Dependencies: `WEB-UI-007`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 517-527: refresh_sessions is a one-shot session/list request rather than a continuously projected query.
  - `rust/crates/client/web/src/webclient/app.rs` 733-779: Archive/pin actions are exposed, but there is no workspace delete/reorder, session search/fork/open-path, or richer navigation control.
  - `packages/api/workspace-controller/src/index.ts` 129-189: Oracle workspace operations include delete, insertBefore, insertSessionBefore, archive/unarchive, pin/unpin.
  - `packages/api/session-controller/src/index.ts` 268,347,422: Oracle session operations include search, openWorkspacePath, and fork.

### 11. `WEB-UI-011` — Settings, model selection/catalog, credentials/account, and agent-preset UI are absent (high, high confidence)

- Area: `ui/settings-account`; lane size: `large`
- User impact: Browser users cannot configure providers/settings, choose or inspect models, manage credentials/account state, or select agent presets.
- Remediation scope: Implement the settings/model lane: settings Remote client, modal/document editor, model catalog/selection controls, credential/account status, and preset picker as separate composable panels.
- Dependencies: `WEB-UI-007, WEB-UI-009`
- Key evidence:
  - `integration-scan.json` rustClientUnaryEndpoints: No settings/*, credentials/*, session/selectModel, session/modelCatalog, or agent-preset endpoint is wired in the browser app.
  - `rust/apps/dsh-gpui/src/main.rs` 397,4145: The native shell owns settings state and renders a settings modal.
  - `packages/api/settings-controller/src/index.ts` 97-166: Oracle settings Remote methods include describe/update/replace/mutate/openSettingsDocument.
  - `packages/api/session-controller/src/index.ts` 289-317: Oracle session methods include selectModel and modelCatalog.

### 12. `WEB-UI-012` — File/document sidebars, terminal surfaces, and open-in-app workflows are absent (high, high confidence)

- Area: `ui/workspace-files-terminal`; lane size: `large`
- User impact: Users cannot inspect workspace files/documents, use integrated terminals, or open workspace paths in external applications from the browser client.
- Remediation scope: Implement the workspace-files/terminal lane in two vertical slices: file tree/search/preview using workspaceFiles, then terminal list/attach/watch using terminal streams.
- Dependencies: `WEB-UI-005, WEB-UI-006, WEB-UI-009`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 1153-1194: The browser layout contains only the workspace list, transcript, and composer; no left/right sidebar, file tree, document preview, or terminal container exists.
  - `rust/apps/dsh-gpui/src/main.rs` 425,442,3592,4135: The native shell owns terminal manager/shells, files navigator, workspace panel, and related rendering.
  - `packages/api/workspace-files/src/index.ts` 272-425: Oracle workspace file APIs include read/readBytes/stat/list/search/changes.
  - `packages/api/terminal-controller/src/index.ts` 152-353: Oracle terminal APIs include environment/shells/list/create/watch/retain/attach/rename/close.

### 13. `WEB-UI-013` — Human-in-the-loop interactions, queue editing/steering, and feedback controls are absent (high, high confidence)

- Area: `ui/interactions`; lane size: `large`
- User impact: Users cannot approve or reject actions, answer agent questions, review plans, steer running work, edit queued prompts, or submit structured feedback.
- Remediation scope: Implement the interaction lane: interaction event projections, approval/question/plan cards, prompt steer/queue editing controls, feedback entry points, and cancellation semantics.
- Dependencies: `WEB-UI-007, WEB-UI-008`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 784-791: Prompt submission hardcodes mode queue and has no steer/edit-queue/control affordance.
  - `rust/crates/client/ui-core/src/conversation/browser.rs` 400-499: The projection has no dedicated approval, user-question, plan-review, feedback, or interaction row states.
  - `packages/api/session-controller/src/index.ts` 441-604: The oracle exposes prompt modes, updateQueue, wait, follow, projections, and control surfaces needed by interactive sessions.

### 14. `WEB-UI-014` — Secure deployment configuration is incomplete: TLS/public-url startup options do not reach the host (high, high confidence)

- Area: `deployment/security`; lane size: `medium`
- User impact: Non-loopback or production browser deployment cannot be configured securely through the migrated stack; secure-cookie and public-origin behavior is incomplete.
- Remediation scope: Implement the deployment lane: validated public URL, TLS termination or explicit proxy contract, trusted-host/connect behavior, secure cookie inference, and startup warnings/errors.
- Dependencies: `WEB-UI-002`
- Key evidence:
  - `rust/apps/web/src/webhost/mod.rs` 40-48: WebHostConfig has bind, secure_cookies, trusted_hosts, cookie lifetime, websocket options, and app metadata but no TLS or public URL fields.
  - `rust/apps/web/src/webhost/mod.rs` 83-92: WebserverConfig is constructed with tls: None unconditionally.
  - `rust/crates/bundle/web-app/src/units/u099c/startup.rs` 26-46,154-182: The startup unit parses host/port/public-url/trusted-host/TLS-shaped options, but no composition passes them into WebHostConfig because there is no call graph.
  - `rust/apps/web/src/webhost/security.rs` 21-40: The host hardens CSP/cookies for plain HTTP but cannot terminate TLS itself.

### 15. `WEB-UI-015` — Browser copy, localization, theme tokens, and accessibility behavior are hardcoded or absent (medium, high confidence)

- Area: `ui/localization-design`; lane size: `medium`
- User impact: The browser UI cannot be localized or consistently themed; hardcoded browser prompts and sparse labels also weaken accessibility and copy review.
- Remediation scope: Implement the localization/theme lane: typed copy dictionaries, locale selection, token-based Leptos theme classes, semantic aria labels, and removal of hardcoded product copy.
- Dependencies: `WEB-UI-009, WEB-UI-016`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 898-916: shell_styles hardcodes colors, spacing, and layout CSS in Rust source.
  - `rust/crates/client/web/src/webclient/app.rs` 1000-1150: User-visible English strings such as status, empty state, rename prompt, and composer copy are hardcoded.
  - `packages/client/ui-theme/brand-font.css` 1-20: The oracle browser entry imports theme/brand assets and uses design-system-owned styling.
  - `packages/client/locale/src/index.ts` 1-80: The oracle owns typed locale infrastructure and dictionaries.

### 16. `WEB-UI-016` — Runtime-injected inline CSS and the CSP unsafe-inline exception replace the declared external stylesheet contract (medium, high confidence)

- Area: `ui/styling-security`; lane size: `small`
- User impact: The CSP remains weaker than necessary, styles are not cacheable/hashed artifacts, and visual output cannot be validated or versioned as the declared CSS asset.
- Remediation scope: Implement the styling artifact lane: compile Leptos/theme CSS to the declared external asset, use class tokens, remove runtime style injection, and tighten style-src once validated.
- Dependencies: `WEB-UI-001`
- Key evidence:
  - `rust/crates/client/web/src/webclient/app.rs` 919-932: install_styles creates a <style id="dsh-rust-web-styles"> element and injects hardcoded CSS at runtime.
  - `rust/apps/web/src/webhost/security.rs` 16-31: The CSP permits style-src unsafe-inline; the comment says this is temporary until generated stylesheet/class policy lands.
  - `rust/crates/client/web/Cargo.toml` 7-16: Browser metadata declares dsh_client_web.css, but no generation/copy pipeline exists.
  - `apps/web/src/main.ts` 1-5: The oracle entry imports theme CSS through the build/bundler instead of runtime inline style injection.

## Prioritized remediation lanes

The lane order below reflects unblock order, not implementation difficulty. Each scope is bounded so one agent can implement it without spanning unrelated subsystems.

1. `RS-ARTIFACT` — **Browser artifact and executable build pipeline** (xlarge): defects `WEB-UI-001`. Boundary: Own wasm-bindgen/static asset generation, index template, executable target, and artifact smoke validation only.
1. `RS-LAUNCH` — **Web host launch composition and secure deployment wiring** (xlarge): defects `WEB-UI-002, WEB-UI-014`. Boundary: Own profile/CLI composition, gateway/credential/process wiring, public URL/TLS/proxy configuration, and startup diagnostics. Depends on `RS-ARTIFACT`.
1. `RS-BOOT` — **Boot configuration, deep links, and base-path routing** (medium): defects `WEB-UI-003`. Boundary: Own boot JSON injection/parsing, api_base/asset manifest consumption, and initial workspace/session routing. Depends on `RS-ARTIFACT`.
1. `RS-UPLOAD` — **Exact fetch routes and file/image upload** (medium): defects `WEB-UI-004`. Boundary: Own exact-route precedence, upload service wiring, upload response handling, and browser validation. Depends on `RS-LAUNCH`.
1. `RS-TRANSPORT` — **Canonical browser transport, streams, recovery, and binary responses** (large): defects `WEB-UI-005, WEB-UI-006`. Boundary: Own replacement of hand-rolled browser transport with canonical unary/mux/recovery and multipart bytes. Depends on `RS-BOOT`.
1. `RS-SESSIONS` — **Session/Workspace API and navigation coverage** (large): defects `WEB-UI-007, WEB-UI-010`. Boundary: Own session/workspace endpoint coverage, history paging, search/fork/open-path, queue prerequisites, and navigation invalidation. Depends on `RS-TRANSPORT`.
1. `RS-COMPOSITION` — **WASM-compatible client composition and slot architecture** (xlarge): defects `WEB-UI-009`. Boundary: Own browser plugin/module registry, lifecycle/activation diagnostics, renderer contracts, and slot points only. Depends on `RS-BOOT`.
1. `RS-CONVERSATION` — **Faithful browser conversation projection and rendering** (large): defects `WEB-UI-008`. Boundary: Own event assembly, transcript rows, tool/turn/attachment renderers, and transcript interactions. Depends on `RS-SESSIONS`.
1. `RS-INTERACTIONS` — **Human-in-loop interaction surfaces** (large): defects `WEB-UI-013`. Boundary: Own approvals/questions/plan review/steer/queue editing/feedback interaction UI and API calls. Depends on `RS-CONVERSATION`.
1. `RS-SETTINGS` — **Settings, models, credentials/account, and presets** (large): defects `WEB-UI-011`. Boundary: Own settings document/modal, model catalog/selection, account/credential status, and preset selection. Depends on `RS-SESSIONS, RS-COMPOSITION`.
1. `RS-WORKSPACE-SURFACES` — **Workspace files/document preview and terminal panels** (large): defects `WEB-UI-012`. Boundary: Own file tree/search/preview and terminal list/attach panels; does not own core conversation or composition. Depends on `RS-TRANSPORT, RS-COMPOSITION`.
1. `RS-LOCALIZATION` — **Locale-owned copy, accessibility, and browser theme tokens** (medium): defects `WEB-UI-015`. Boundary: Own typed copy dictionaries, aria semantics, locale selection, and theme-token usage. Depends on `RS-COMPOSITION`.
1. `RS-STYLING` — **External styling artifact and CSP tightening** (small): defects `WEB-UI-016`. Boundary: Own CSS generation/copying, class-token migration, removal of inline style injection, and CSP validation. Depends on `RS-ARTIFACT`.

## Supporting evidence files

- `structured-output.json` — machine-readable schema/auditCommit/lane/generatedBy/statistics/defects/remediationScopes/validationNotes output.
- `integration-scan.json` — static integration scan facts and endpoint inventories.
- `endpoint-coverage.csv` — core oracle Session/Workspace Remote decorators compared with endpoints wired in BrowserApp.
- `oracle-api-decorators.json` — extracted oracle API decorator evidence across selected API packages.
- `ui-crate-inventory.csv` — static Rust UI-crate file/line/component/GPUI-reference inventory.
- `generate-evidence.py` and `write-artifacts.py` — artifact-local reproducibility helpers; they scan sources only and do not compile or modify production code.

## Validation notes and limits

- Compilation is **unverified** by design: no cargo command was run. This report does not claim that the workspace typechecks.
- No obvious static syntax blocker was observed in the inspected host/client modules, but broad compilation could still reveal type or target-specific errors.
- No production implementation file was edited.
- The observed possible duplicate workspace member entries are not counted as a defect because Cargo behavior was not verified under the no-build constraint.
- Positive wire-shape findings were checked against oracle source/tests before omitting them as defects. In particular, `_request` on `session/list` and `agentId` on `commands/execute` are intentional oracle-compatible keys.
