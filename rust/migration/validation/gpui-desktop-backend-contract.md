# GPUI desktop backend Remote contract (vm5 handoff)

Scope: the unary endpoints, logical streams, and `$events` invalidations consumed by `rust/apps/dsh-gpui`. The oracle reference is `/Users/devin/repos/ts-oracle`; the desktop composition is `rust/apps/dsh/src/desktop_remote.rs` and the canonical backend composition is `rust/apps/web/src/backend.rs`.

## Wire invariants

- Unary calls are `POST /api/<endpoint>` with body `{type:"client-request",rpcId,method,payload:{args:<object>}}` (`rust/apps/dsh-gpui/src/remote.rs`, `HostUnaryClient::unary_args`).
- Gateway invocation descriptors use exact named wire arguments. Extra keys are rejected; missing JSON-source keys are accepted as `undefined` only because the Rust composition marks those parameters `accepts_undefined` (`rust/apps/web/src/backend.rs`, helper `parameter`; `rust/crates/api/gateway/src/units/u001/gateway.rs`, `assert_exact_arguments`).
- Logical streams open `$endpoint` over `/api/remote.mux`. `$events` is the forwarded Remote-event stream; `ready` is a reset boundary, and each `emit` carries `{event,args}`.
- The shell maps legacy positional calls to oracle wire names in `rust/apps/dsh-gpui/src/main.rs::positional_rpc_args`. Zero-argument endpoints must be called with `{}` rather than omitted/unknown keys.

## Verified served unary surfaces

These are composed and router-registered in the desktop backend. The parenthesized names are the shell's wire-argument projection.

### Workspace and session

- `workspace/create`, `workspace/list`, `workspace/resolve`, `workspace/get`, `workspace/rename`, `workspace/setActiveSession`, `workspace/pinSession`, `workspace/unpinSession`: request object nested under `request` where the generated client supplies one; no extra keys.
- `workspace/initializeDefault`: `{}`.
- `session/create`, `session/open`, `session/prompt`, `session/interrupt`, `session/setMode`, `session/setModel`, `session/setPerformanceUsage`, `session/setAgentPreset`: the generated client sends one `request` object.
- `session/read`: `{request, watermark}` as implemented by the session-controller stream/unary owner.
- `session/list`: the parameter is deliberately named `_request`; oracle `SessionController.list(_request, signal)` confirms this is not a typo or defect.
- `session/checkpoint`, `session/revert`, `session/show`, `session/createDeliverable`: generated `request` object.
- `session/modelCatalog`: `{}`.

### Terminal

Unary: `terminal/environment` `{agentId}`, `terminal/shells` `{agentId}` (the shell may omit `agentId`; the backend JSON parameter treats absence as undefined), `terminal/list` `{sessionId}`, `terminal/create` `{agentId,request}`, `terminal/rename` `{agentId,id,title}`, `terminal/close` `{agentId,id}`.

Logical streams: `terminal/attach` `{agentId,id}` bidirectional; `terminal/retain` `{sessionId,id}` downstream; `terminal/watch` `{sessionId}` downstream.

### Commands and interaction

- `commands/list` `{agentId}` is composed and has runtime evidence in `desktop_remote_commands_list_serves_the_session_command_catalog`.
- `commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**; residual gap GPUI-BC-004. The command runtime exists, but no production `CommandAgent` adapter is composed, so registering it would have been a stub.
- `permissionPresets/catalog` `{}` is composed when a permission-preset profile contribution exists.
- `permissionPresets/set` `{request:{sessionId,preset}}` is consumed but **not composed**; residual gap GPUI-BC-005. Oracle behavior resolves the live `ctx.sessions` object and appends durable knob events; Rust currently has only `CatalogLiveSessions` that resolves no live session, so exposing it without the live-session adapter would violate the oracle.
- `productAnalytics/report` `{event}` is composed.
- Authorization endpoints (`authorization/notice`, `authorization/prompt`, `authorization/answer`, `authorization/commit`, `authorization/cancel`) are installed only for profiles carrying an authorization service.

### Settings, credentials, LLM, account, plugins

- Settings: `settings/describe` `{}`, `settings/update` `{ns,patch,expectedRevision}`, `settings/replace` `{ns,section,expectedRevision}`, `settings/mutate` `{ns,ops,expectedRevision}`, `settings/openSettingsDocument` `{}`. Committed changes publish `settings/document-updated` `[ns,revision]`.
- Credentials: `credentials/describe` `{refs}`, `credentials/set` `{ref,value}`, `credentials/unset` `{ref}`. This lane fixed `$events` projection for committed local writes: `credentials/reference-updated` `[ref]` and `credentials/record-updated` `[key]` now publish through the desktop `RemoteEventBroker` rather than stopping inside the provider.
- LLM: `llm/listProviders` `{}`, `llm/listConfigurableProviders` `{}`, `llm/discoverModels` `{settingsNs,request}`. `llm/adapters-updated` and `llm/models-updated` are reserved/forwarded event names; `llm/models-updated` publication remains composition-dependent.
- Account core: `account/getState`, `account/startSignIn`, `account/cancelSignIn`, `account/signOut` with `{}`; `account/getProfile`, `account/getBalance`, `account/hasRunningAccountTasks` are composed by the account backend surface.
- Plugin/inventory surfaces: `pluginManager/listBundles` `{}` plus the plugin-manager install/update/uninstall endpoints are composed when a plugin manager exists; `pluginInventory/describe` is exposed by the inventory host surface. `plugin-manager/plugins-changed` and related events are forwarded through the API-remotes plugin.
- Directory picker: `directoryPicker/pick`, `directoryPicker/list`, `directoryPicker/createDirectory` are composed by the desktop host.

### Agent presets

- `agentPresets/list` `{}` is composed when the profile supplies an `AgentPresetRegistry`.
- `agentPresets/read` `{agentPreset}` is consumed by the shell. This lane composed the production registry implementation on the desktop router; failures preserve oracle structured codes such as `agent-preset/not-found` with `details.agentPreset` and `details.available`.
- `agentPresets/select` `{agent,agentPreset}` is consumed but remains **not composed**; residual gap GPUI-BC-006. It requires the live agent lookup (`InvocationParameterSource::Lookup`, lookup `agents`) and the exact session-start locking semantics. The production registry remote implementation exists in `rust/crates/preset/agent-preset-registry/src/units/u103b/remote.rs`, but the desktop composition does not yet have a correct `LiveAgentHost` integration point to expose it honestly.

## Shell-consumed unary surfaces with no desktop implementation

These are real consumption gaps, not wire-shape defects:

| ID | Endpoint(s) | shell call shape | vm5 implementation requirement |
|---|---|---|---|
| GPUI-BC-001 | `account/getNotifications`, `account/getNotificationContent`, `account/reportNotificationEvent` | `{client}` or `{id,client}` / `{id,event,client}` | Implement oracle DeepSeek-account notification validation, polling/content cache lifecycle, locale/client metadata, unauthorized behavior, and reporting semantics. This is substantial, not a route alias. |
| GPUI-BC-002 | `subagents/prompt` | `{request}` | Implement a live subagent controller and preserve child-session/task event ownership. |
| GPUI-BC-003 | `subagents/interruptByUser` | `{childSessionId}` | Same live subagent controller. |
| GPUI-BC-004 | `commands/execute` | `{agentId,line,submittedAttachments}` | Compose a production `CommandAgent` adapter over a live session/agent; do not register a placeholder. |
| GPUI-BC-005 | `permissionPresets/set` | `{request}` | Bridge real `LiveSession` objects to `PermissionSession` and compose `PermissionPresetService::set_preset` so durable `permission/preset`, sandbox, and approval events are appended exactly once. |
| GPUI-BC-006 | `agentPresets/select` | `{agent,agentPreset}` | Compose the live-agent lookup resolver and session projection integration documented in `session-controller/src/units/u002/presets.rs`. |
| GPUI-BC-007 | `skills/list` | `{sessionId}` | Compose `SessionSkillCatalog` with the real skill service/provider. The catalog implementation exists, but backend composition does not wire it. |
| GPUI-BC-008 | `fileReferences/list` | `{agentId,query}` | Compose a production filesystem/file-reference provider; do not return empty results as a substitute. |
| GPUI-BC-009 | `sessionReferenceResolver/candidates` | `{agentId,query}` | Compose the real reference resolver candidate provider. |
| GPUI-BC-010 | `session/initializeDefaultModel` | `{}` | Implement oracle default-model initialization semantics in the session controller. |

## Events consumed by the shell

The GPUI shell subscribes once to `$events` and treats `ready` as a connection/reset boundary (`rust/apps/dsh-gpui/src/main.rs`, `models_host.rs`). Invalidations are payload conventions, not substitute snapshots; consumers re-read the authoritative unary surface.

| Event | Shell effect | Backend status |
|---|---|---|
| `settings/document-updated` args `[ns,revision]` | refresh `settings/describe` | served at committed settings revision points. |
| `credentials/reference-updated` args `[ref]` | refresh credentials/model settings | fixed in this lane for writes routed through desktop `credentials/set`/`unset`. |
| `credentials/record-updated` args `[key]` | refresh credentials/model settings | fixed in this lane for committed credential-record changes routed through the local provider write edge. |
| `llm/adapters-updated` args `[]` | refresh model/provider views | forwarded when the owning LLM composition publishes it; shell transport behavior is correct. |
| `permission-presets/catalog-changed` args `[]` | refresh `permissionPresets/catalog` | event name is forwarded by API-remotes, but a direct desktop permission-service publisher is not yet composed; residual with GPUI-BC-005. |
| `agent-preset/selected` args `[agentPreset]` or session-resource form | refresh preset/projections | forwarded event family exists; no direct desktop `agentPresets/select` writer exists yet (GPUI-BC-006). |
| account sign-in/session events including `deepseek-account/session-expired` | account state invalidation | forwarded when the account service is composed; notification-specific watch surfaces are GPUI-BC-001. |
| plugin-manager events such as `plugin-manager/plugins-changed` | refresh plugin inventory/bundles | forwarded through the API-remotes plugin when the manager is composed. |

## Memory and backpressure decisions

- No long-lived credential watcher task or unbounded cache was added. Credential writes subscribe immediately before their serialized mutation, forward the committed provider broadcast on the same call edge, and drop the receiver when the call returns. Serialization prevents two concurrent writers from re-forwarding each other's process-wide broadcast as duplicate client invalidations.
- `RemoteEventBroker` remains the bounded fan-out owner. A lagging event receiver is lossy by design; the write itself is durable and the subscriber reconnect/reset boundary is `ready`. No event replay is fabricated.
- The shell already imposes bounded text/payload budgets for preset and permission catalogs (`models_host.rs`, `settings_integrations.rs`, `main.rs`); preserve those limits in vm5 rather than buffering unbounded remote payloads.

## Validation evidence in this lane

- Runtime regression added in `desktop_remote_serves_settings_and_session_unary_endpoints`: a real `credentials/set` through HTTP unary must emit `credentials/reference-updated` on `$events` before the following settings event.
- Runtime regression added in `desktop_remote_serves_agent_and_permission_preset_catalogs`: `agentPresets/read` routes through the desktop unary endpoint and returns the production registry's structured `agent-preset/not-found` failure for an unknown preset.
- Existing runtime evidence continues to pin `commands/list`, settings revision conflict behavior, terminal unary/stream behavior, router coverage, and `/api/remote.mux` acceptance.
