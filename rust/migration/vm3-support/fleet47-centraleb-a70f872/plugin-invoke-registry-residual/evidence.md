# fleet47 lane plugin-invoke-registry-residual — evidence

Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (centraleb integration, post wave26 + eb495ec3 merge).
Oracle: `/Users/devin/repos/deepseek-harness` (TypeScript/React).
Baseline revalidated: fleet45-central028-94dca89 plugin-invoke-registry-residual (5 defects PIR-D1..D5).
Method: exact-candidate static inspection via `git show`/`git grep <commit>` only; oracle files read in place. No product source edited.

## Binary freshness (verified 2026-11-29T06:55Z)

- manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json`: candidate_commit = a70f8725f89a66a9ba425bb05e98adaf4003fe28, built_at = 2026-11-29T06:54:46.166035+00:00
- `dsh` sha256 7424dac1…c0cff0 — MATCHES manifest
- `dsh-gpui` sha256 4bf12c2c…af679d — MATCHES manifest

## Runtime status: blocked (lock contention), statically decisive

`/tmp/dsh47-runtime-lock` was continuously owned by other fleet47 lanes at every attempt
(06:58Z memory-base-light/15727, 07:00Z sync-session-multiclient-residual/37273, 07:00:40Z stop-click-cancel-residual/34942).
Per the never-steal rule no dsh/dsh-gpui process was launched. All five defects are negative-composition
or dead-code facts that runtime cannot contradict: a missing registry edge, a missing trait implementation,
and a renderer with zero callers cannot appear at runtime.

## Defect revalidation at a70f8725

### PIR-D1 — JS plugin command registrations — RESIDUAL (machinery added, still disjoint)

Changed since fleet45: commit `2b8370311 fix(commands): mirror captured legacy command registrations` landed.
The capture/mirror seam now exists end-to-end inside the booted Cordis runtime:

- `rust/crates/cordis/src/js_bridge/mod.rs:71-92` — `JsCommandMirror` trait + service key; `:434-463` `JsCommandCapture`; `:1432-1439` post-activation mirroring loop.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:2335` — the worker JS shim implements `commands.register` capture; `:1071` `invoke_command` dispatch back into the JS closure.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:133` — `CommandRuntimeMirror` commits captures into one native `CommandRuntime`.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs:1154-1158` — `CommandsPlugin` mounts the mirror on the booted runtime's commands service.

Why the defect is still residual: the mirror target is the **booted profile runtime's** `CommandRuntime`,
while the GPUI/Host-visible command plane is served by a **fresh, disjoint** `CommandRuntime` created inside
`BrowserBackend::open_with_options` (backend.rs:3266) that only receives the oracle first-party catalog
(`register_oracle_command_catalog`, backend.rs:3271-3273) and directly serves `commands/list` (backend.rs:5667-5669)
and `commands/execute` (backend.rs:718-721, 3459-3466). `git grep CommandRuntime -- rust/apps/dsh/src/` returns
**zero hits**: the desktop Host never extracts the booted `commands` service nor injects it into the backend, and
`BrowserBackendOptions` (backend.rs:1612-1620) has no command-runtime injection point.
Reproduction unchanged: install a JS plugin calling `ctx.commands.register({name:"probe",…})`; `probe` never appears
in `commands/list` and cannot execute in any GPUI/desktop session.

### PIR-D2 — legacy/installed plugin tools cannot reach the production model registry — RESIDUAL

- Backend model-visible registry is a fresh `ToolRegistry` (backend.rs:3211) receiving only native bash/jobs/file tools (backend.rs:3216-3227) plus `activate_legacy_tooling` **iff** `options.legacy_tools` is `Some` (backend.rs:3220-3227).
- Production composition never sets it: `install_desktop_remote` passes only `compose_plugin_manager: false` over `Default` (desktop_remote.rs:692-695); `legacy_tools` is `None` in `Default` (backend.rs:1628). The only `Some(LegacyToolingConfig)` constructions are ignored/integration tests (backend.rs:6807, 8477).
- The tool mirror machinery (`u022a/js_mirror.rs` `ToolRegistryMirror`, mounted by `ToolsPlugin` in app-boot factories.rs) writes into the **booted** runtime's `tools` registry — but `git grep '"tools"|ToolRegistry' -- rust/apps/dsh/src/` returns **zero hits**: desktop.rs extracts llm/agentDefaultModel/agentPresets/permissionPresets/pluginManager only (desktop.rs:168-187) and `BrowserBackendOptions` has no tools-registry injection point.
- `AgentTurnComposer` consumes the backend registry through `TurnCompositionServices::nvidia_nim_with_api_key_resolver(tool_registry, …)` (backend.rs:3245-3247). Installed-plugin tools therefore never become model-visible in production.

### PIR-D3 — plugin_manager absent from active GPUI model registry — RESIDUAL

- `PluginManagerToolNativeFactory` is registered only in the booted Cordis runtime (runtime_boot.rs:1076-1077); the tool definition registers into that runtime's `tools` service (u094c/tools.rs:496-524).
- The active backend model registry wires bash/jobs/file only (backend.rs:3216-3227); `git grep` finds no `plugin_manager` tool registration in rust/apps/web production paths (the `plugin_manager` symbols in backend.rs:3274-3347 are the inventory/manager Remote service, not the model tool).
- Oracle standard preset includes `@deepseek-ai/dsh-plugin-manager/tools` when profileContext exists (oracle standard.patch.yml:134-136, mirrored in rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:135 for the booted side only).

### PIR-D4 — plugin_manager has no authorization adapter — RESIDUAL

- `git grep 'impl PluginManagerAuthorization'` over the exact candidate tree: **zero implementations** (exit 1). Only the trait/wrapper/key/consumption exist in u094c/tools.rs:382-516.
- Every invocation — including read-only `list_plugins` — hits the `None` branch at tools.rs:445-448 (`let Some(authorization) = authorization else { return Err(authorization_unavailable()) }`).
- Oracle resolves sandboxPolicy and runs `approveEscalation` before every action (packages/boot/plugin-manager/src/tools.ts:105-163, oracle excerpt).

### PIR-D5 — live chat command rows bypass oracle disclosure renderer — RESIDUAL

- `git grep render_command_node_view` over the exact tree: exactly one hit — its declaration at u126a/commands.rs:372. Zero production callers; the oracle-shaped disclosure renderer remains dead code.
- Live GPUI wiring unchanged: main.rs:20341 calls `render_row_with_interactions` (u115a); `Row::Command` dispatches to `render_command_status_row` (u115a/transcript.rs:1249, 1152-1198) which appends the multiline body unconditionally at :1189-1197 — no collapsed-by-default disclosure, no chevron, no lazy body mount.
- Oracle: `GenericCommandCard.tsx:18-27` projects multiline text into `body`; `CommandStatusRow.tsx:24-50` starts `expanded=false` and mounts the body only when open.
- Reproduction unchanged: bare `/goal` in a fresh session returns multiline text ("No goal is currently set.\nUsage…", u035b/mod.rs:455-457); the candidate shows it always-expanded and non-collapsible, the oracle shows a collapsed disclosure row.

## Passes revalidated

- commands/list + commands/execute implemented and exposed through dispatcher-derived desktop routes (backend.rs:718-721, 5667-5669; router coverage test desktop_remote.rs:2019+).
- Backend-owned CommandRuntime composed with oracle first-party catalog (command_handlers.rs:763 `register_oracle_command_catalog`).
- All 15 pluginManager Remote methods match oracle names in exact order (manager.rs:2280-2297; oracle names confirmed in packages/boot/plugin-manager and liveshare endpoint-classification).
- Command lifecycle projection maps absent outcome→running, success→ok, failure→error and carries multiline body (u115a/transcript.rs:700-728) — semantics match oracle; only the chrome (disclosure) diverges, which is PIR-D5.
- New since fleet45: full JS command capture/mirror machinery exists in the booted runtime (PIR-P5), and the desktop Host now injects the booted plugin manager into the backend inventory surface (desktop_remote.rs:699-701, compose_plugin_manager option) — plugin inventory remote improvements, though they do not close D1-D4.

## fleet45 overlap classification

| defect | fleet45 | fleet47 |
|---|---|---|
| PIR-D1 | residual | residual (partially mitigated: capture/mirror exists in booted runtime; serving registry still disjoint) |
| PIR-D2 | residual | residual |
| PIR-D3 | residual | residual |
| PIR-D4 | residual | residual |
| PIR-D5 | residual | residual |
