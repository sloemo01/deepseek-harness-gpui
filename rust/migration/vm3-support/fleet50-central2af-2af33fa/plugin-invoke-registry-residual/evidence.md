# fleet50 plugin-invoke-registry-residual evidence

Lane: `plugin-invoke-registry-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (exact source read only through `git show 2af33fae...:path` / `git grep ... 2af33fae...`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Static evidence generated: `2026-11-29T08:51:34Z` (see `logs/generator-last-run.json`)

## Runtime freshness / serialization

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at every poll:

- `2026-11-29T08:39:59Z` — missing; `/Users/devin/dsh-fleet50-runtime` did not exist
- `2026-11-29T08:43:06Z` — missing
- `2026-11-29T08:46:40Z` — missing
- `2026-11-29T08:48:23Z` — missing
- `2026-11-29T08:51:37Z` — missing
- `2026-11-29T08:52:08Z` — missing

No binary was launched, no GUI was driven, and `/tmp/dsh50-runtime-lock` was not acquired because there was no fresh manifest-described binary to verify or run. `binary_built_at` is therefore empty. This does not weaken the negative-composition findings below: absent endpoint registrations, absent dependency-injection edges, absent trait implementations, and zero-caller renderers cannot appear at runtime.

## Method and artifact map

- Exact mechanical facts: `static-analysis.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Exact grep commands/results: `mechanical-grep.txt`
- Exact command forms: `logs/exact-commands.txt`
- Candidate excerpts: `excerpts/candidate_*.txt` (small numbered source excerpts only)
- Oracle excerpts: `excerpts/oracle_*.txt`
- Relevant churn since fleet48: `fleet48-to-candidate-relevant-files.txt`; notably `rust/apps/web/src/command_handlers.rs` was deleted and `backend.rs`, `command_plane.rs`, `desktop_remote.rs`, `runtime_boot.rs`, command runtime, JS bridge, and chat transcript files changed.

No product source was edited; no commits/pushes/PRs; no cargo builds or dependency installs were run.

## Oracle anchors used

- `packages/interaction/commands/src/index.ts:263-320` — shared `CommandRuntime.register/list`; `:332-430` — remote `execute` lifecycle and attachment admission (`excerpts/oracle_commands_runtime.txt`).
- First-party registrations (`excerpts/oracle_first_party_command_registrations.txt`): compact `command-compact/src/index.ts:102-107`, export `session-log-export/src/index.ts:81-88`, feedback `command-feedback/src/index.ts:120-127`, goal `command-goal/src/index.ts:193-199`, permission `permission-presets/src/index.ts:262-275`, plan `plan-mode/src/index.ts:249-255`.
- `packages/core/tools/src/index.ts:111-150` — shared model-visible tool registry (`excerpts/oracle_core_tools_registry.txt`).
- `packages/bundle/web-app/presets/standard.patch.yml:21-29,47-59,72-83,128-136` — standard tool/command/plugin-manager composition (`excerpts/oracle_standard_preset_plugins.txt`).
- `packages/boot/plugin-manager/src/tools.ts:105-163` — oracle `plugin_manager` resolves `sandboxPolicy` and calls `approveEscalation` before every action (`excerpts/oracle_plugin_manager_tool.txt`).
- `packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx:17-27` and `CommandStatusRow.tsx:23-58` — command rows start collapsed and lazily disclose multiline bodies (`excerpts/oracle_chat_command.txt`).

## Defect revalidation at exact candidate 2af33fae

### PIR-D1 — plugin command registrations still do not reach the GPUI/Host command registry — RESIDUAL, implementation changed

Fleet45 overlap: **residual** (not fixed). The capture/mirror seam is now real, but it writes to a different registry.

Facts:

1. The booted Cordis profile's `CommandsPlugin` creates a `CommandRuntime`, publishes it as `commands`, and mounts `CommandRuntimeMirror` (`rust/crates/boot/app-boot/src/units/u093a/factories.rs:982-1000`; `excerpts/candidate_profile_registries.txt`).
2. JS `ctx.commands.register` captures exist (`rust/crates/cordis/src/js_bridge/mod.rs:433-468`) and post-activation mirroring calls `mirror_command` (`js_bridge/mod.rs:1475-1484`); `CommandRuntimeMirror` commits to that profile runtime (`rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:133-168`).
3. The production browser/desktop backend instead creates its own fresh `CommandRuntime` at `rust/apps/web/src/backend.rs:2544`; mechanical analysis finds zero registration calls on that backend runtime.
4. `BrowserBackendOptions` (`backend.rs:1776-1786`) has no command-runtime injection field. Desktop extracts `pluginManager` (`rust/apps/dsh/src/desktop.rs:179-184`) but no `commands` service; `install_desktop_remote` uses default backend options except `compose_plugin_manager:false` (`rust/apps/dsh/src/desktop_remote.rs:760-765`).
5. `commands/list` reads only the backend-owned runtime (`backend.rs:5063-5071`).

Reproduction: compose/install any JS plugin whose activation calls `ctx.commands.register({name:"probe", ...})`. Oracle behavior puts `probe` in the receiving agent's `commands/list` and makes it executable. Candidate static wiring puts it only in the booted profile runtime, while the GPUI-visible endpoint reads an empty disjoint runtime. The production `commands/list` therefore cannot contain the plugin command.

### PIR-N1 — first-party command catalog regressed from fleet47/fleet48 pass to empty production catalog — NEW REGRESSION / CHANGED

Fleet47 evidence treated the backend first-party catalog as a pass because `rust/apps/web/src/command_handlers.rs` registered the six oracle rows. That file is deleted at 2af33fae. No replacement registration reaches the backend runtime: `backend_command_registration_call_count = 0` in `static-analysis.json`.

The oracle rows mechanically extracted into `static-analysis.json` are exactly six: `compact`, `export`, `feedback`, `goal`, `permission`, `plan` with their oracle descriptions/input/recordInput metadata. The candidate production-host statically reachable row list is empty. Thus even if no third-party plugin is installed, the production GPUI command menu cannot enumerate the standard first-party commands. This is counted as a separate fail row because it regresses a formerly passing surface, although its root cause overlaps PIR-D1's disjoint registry.

### PIR-N2 — `commands/execute` endpoint is absent; slash invocation cannot execute as a command — NEW REGRESSION relative fleet47/48, explicitly documented at candidate

Facts:

1. Oracle exposes `CommandRuntime.execute` as `@Remote` (`packages/interaction/commands/src/index.ts:360-430`).
2. Candidate native `CommandRuntime` implements execution (`rust/crates/interaction/commands/src/units/u007c/runtime.rs:727-750`), so the core algorithm exists.
3. Exact mechanical grep finds **zero** occurrences of `commands/execute` in `rust/apps/web/src/backend.rs`, and no registration shape for the endpoint (`static-analysis.json`, `mechanical-grep.txt`).
4. The candidate's own validation contract states this explicitly: `rust/migration/validation/gpui-desktop-backend-contract.md:35` says `commands/execute` is consumed by the shell but is **not composed**; line 65 names residual gap GPUI-BC-004 (`excerpts/candidate_backend_contract_note.txt`).
5. GPUI nevertheless posts to `commands/execute` in `rust/apps/dsh-gpui/src/remote.rs:350-392`. `execute_command_line` invokes that path (`rust/apps/dsh-gpui/src/main.rs:12116-12135`).
6. Manual typed slash admission first requires the command to exist in the empty `commands/list` catalog (`main.rs:5006-5058`), so common slash input is submitted as an ordinary model prompt rather than intercepted; if invoked through any path that reaches `session.command`, the missing endpoint fails remotely.

Reproduction: in a GPUI session type `/compact` or `/goal`. Because the catalog is empty, admission falls through to `submit_composer_admission` as a prompt. If a catalog row or direct client path invokes `session.command`, remote.rs posts to a route the Host never registers. Oracle behavior is lifecycle logging and command execution without sending the line to the model.

### PIR-D2 — plugin `ctx.tools.register` registrations still do not reach the production model registry — RESIDUAL

Fleet45 overlap: **residual**.

Facts:

1. Oracle `ctx.tools.register` writes the shared registry consumed by system-prompt/tool resolution (`packages/core/tools/src/index.ts:111-150`).
2. The booted profile's `ToolsPlugin` does mount a `ToolRegistryMirror` (`rust/crates/boot/app-boot/src/units/u093a/factories.rs:955-980`); the mirror itself is real (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:1-13,122-150`).
3. The production backend creates a fresh `ToolRegistry` at `rust/apps/web/src/backend.rs:2468`, directly registers only the native bash tool (`backend.rs:2469`, definition starts at `backend.rs:1969`), optionally activates `options.legacy_tools`, then passes that registry into `TurnCompositionServices::nvidia_nim_with_api_key_resolver` (`backend.rs:2495-2498`).
4. `BrowserBackendOptions` has no external tool-registry injection field; its default `legacy_tools` is `None` (`backend.rs:1776-1797`). Desktop remote uses that default (`desktop_remote.rs:760-765`), and desktop extracts no `tools` service from the booted runtime (`desktop.rs:166-193`).
5. The turn composer consumes `services.tool_registry` through `CanonicalToolResolver` (`rust/crates/api/session-controller/src/units/u002/composer.rs:2265-2285`; `excerpts/candidate_turn_composer_tools.txt`).

Reproduction: install a plugin contributing a tool and ask the model to use it. Oracle exposes the tool in the model's registry. Candidate production model turns use the fresh backend registry, so the plugin tool is never model-visible.

### PIR-D3 — `plugin_manager` is still absent from the active GPUI model registry — RESIDUAL, implementation changed

Fleet45 overlap: **residual**, with partial implementation progress.

Progress: `rust/apps/dsh/src/runtime_boot.rs:1053-1056` now registers `PluginManagerToolNativeFactory`, and the factory/plugin implementation exists in `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:488-556`.

Residual defect: exact grep over active production model composition (`rust/apps/web`, `rust/crates/api/session-controller`, `rust/crates/core/tools`) has zero `PluginManagerTool` / `tool-plugin-manager` / `plugin_manager_tool_definition` hits (`static-analysis.json tool_registry_facts.active_backend_plugin_manager_tool_mentions = 0`). The factory registers into the booted Cordis profile registry, not the backend's fresh model registry. Oracle standard composition includes `@deepseek-ai/dsh-plugin-manager/tools` when profile context exists (`packages/bundle/web-app/presets/standard.patch.yml:134-136`).

Reproduction: ask a production GPUI agent to list or manage plugins. The oracle model has the `plugin_manager` tool; candidate model-visible tool composition cannot include it.

### PIR-D4 — `plugin_manager` authorization adapter is still missing — RESIDUAL

Fleet45 overlap: **residual**.

Exact grep finds `PluginManagerAuthorization` only in `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`: trait declaration, service wrapper/key, optional consumption. There is no implementation or provider anywhere in `rust/` (`mechanical-grep.txt`, `static-analysis.json plugin_manager_authorization_facts`).

The generated tool deliberately fails every action when the optional adapter is absent: `tools.rs:445-448` returns `authorization_unavailable()`; the error says plugin management requires danger-full-access or an available user approval answerer (`tools.rs:395-401`). Oracle behavior resolves the real sandbox policy and invokes `approveEscalation` with the real approval service before every action (`packages/boot/plugin-manager/src/tools.ts:105-112`).

Reproduction: even after wiring the tool into a model registry, call `plugin_manager` with `list_plugins`. It reaches the missing authorization branch rather than the oracle escalation/approval path. Currently masked in production by PIR-D4 but statically certain.

### PIR-D5 — live chat command rows still bypass the oracle disclosure renderer — RESIDUAL

Fleet45 overlap: **residual**.

Facts:

1. Candidate fold/state projection is correct: `u115a/transcript.rs:337-390` maps no outcome to `running`, success to `ok`, failure to `error`, and extracts multiline body.
2. The oracle-shaped native renderer exists in `u126a/commands.rs:59-230` and `render_command_node_view` at `:371-390`, including `expanded`, chevron, `api-outline` icon, click/keyboard toggle, and conditional body mounting.
3. Exact grep finds `render_command_node_view` only once — its declaration. It has zero production callers.
4. Live GPUI imports and calls `u115a::transcript::render_row_with_interactions` (`rust/apps/dsh-gpui/src/main.rs:109-113,19978-19985`). `Row::Command` dispatches to the legacy `u115a` helper (`transcript.rs:2000-2006`).
5. That helper appends `body` unconditionally (`transcript.rs:1188-1197`); it has no expanded state, chevron, command icon, or disclosure interaction (`excerpts/candidate_chat_command_live.txt`).

Oracle behavior: `GenericCommandCard.tsx:18-27` passes multiline output as `body`; `CommandStatusRow.tsx:24-58` initializes `expanded=false`, shows command icon/chevron through `DisclosureRow`, and mounts the body only when open.

Reproduction: execute a command with multiline output such as bare `/goal` in the oracle. Candidate live GPUI shows the full body always-expanded and non-collapsible; oracle shows a collapsed disclosure row.

## Surfaces that pass static comparison

- `commands/list` endpoint registration exists (`backend.rs:5063-5071`) and desktop route exposure is dispatcher-inventory-derived rather than a handwritten copy (`desktop_remote.rs:806-821`); a regression test pins it (`desktop_remote.rs:2376-2433`). This is endpoint existence only — content fails under PIR-D1/D1a.
- All 15 `pluginManager/*` UI Remote method names match the oracle exactly and in order (`rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2397-2413`; see `static-analysis.json plugin_manager_remote_method_comparison`).
- Basic command lifecycle state mapping (`running/ok/error`) matches oracle semantics even though visual disclosure chrome does not.

## Additional observation not counted as a separate fleet50 defect

The mirror implementations retain native registrations in vectors and do not unlink one mirrored registration when the corresponding JS plugin activation/disposer runs (`candidate_command_mirror.txt`, `candidate_tool_mirror.txt`; the tool mirror comments explicitly call per-capture removal an interop gap). Because production registries are currently disjoint (PIR-D1/D3), this lifecycle mismatch is masked and was not counted as a separate user-visible fleet50 defect. It must be revalidated when the registry injection defects are fixed.

## fleet45/fleet48 overlap classification

| surface | fleet45/48 status | 2af33fae status |
|---|---|---|
| PIR-D1 plugin commands into production registry | residual / partially changed | **residual** |
| first-party command catalog | pass in fleet47/48 | **new regression** |
| commands/list endpoint existence | pass | **still pass** |
| commands/execute endpoint | pass in fleet47/48 | **new regression / documented not composed** |
| PIR-D2 plugin tools into model registry | residual | **residual** |
| PIR-D3 plugin_manager in active model registry | residual | **residual, changed implementation** |
| PIR-D4 plugin_manager authorization | residual | **residual** |
| pluginManager UI Remote namespace | pass | **still pass** |
| command lifecycle state mapping | pass | **still pass** |
| PIR-D5 chat disclosure/visual parity | residual | **residual** |
