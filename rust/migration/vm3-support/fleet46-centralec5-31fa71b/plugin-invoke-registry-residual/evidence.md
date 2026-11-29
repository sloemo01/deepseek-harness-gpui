# plugin-invoke-registry-residual evidence

Candidate under validation: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation` / centralec5 integration). Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Rust evidence was read with `git show`/`git grep` at the exact candidate; the parent checkout was not switched and no product source was edited, committed, pushed, built, or deleted.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet46-runtime/build-manifest.json` names candidate `31fa71b4669701467269b310d760e99e69779a77` and was built at `2026-11-29T06:28:47.371348+00:00`. Both binaries match manifest SHA-256 and size (`logs/binary-verification.json`): `dsh-gpui` SHA-256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, mtime `2026-11-29T06:28:47.279943Z`; `dsh` SHA-256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, mtime `2026-11-29T06:28:47.220819Z`. Verification time: `2026-11-29T06:38:57.961551Z`.

No dsh/dsh-gpui process was launched. The mandatory atomic mkdir lock `/tmp/dsh46-runtime-lock` was owned by other fleet46 lanes when checked (`logs/runtime-lock-contention.json`); this lane never steals a lock. Therefore launch time and screenshot time are empty and this lane makes no runtime pass claim. The counted defects are negative-composition or exact live-wiring defects that are decisive without runtime.

## Change control since fleet45

Relevant exact diff scope (`fleet45-to-candidate-relevant-files.txt`) contains backend title/model-selection changes plus browser detail and ui-commands catalog/surface work. It does not touch `rust/crates/cordis/src/js_bridge/mod.rs`, production desktop legacy-tools composition, plugin-manager tool authorization, or the live u115a GPUI command row path. The core fleet45 defect evidence was nevertheless rechecked mechanically at exact candidate `31fa71b4669701467269b310d760e99e69779a77`.

## Mechanical pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Mechanical facts: `static-analysis.json`; exact grep output: `mechanical-grep.txt`.

| Surface | Result | Classification |
|---|---:|---|
| `commands/list` endpoint | pass | still fixed |
| `commands/execute` endpoint | pass | still fixed |
| first-party command catalog composition | pass | still fixed; six oracle descriptors equal |
| installed-plugin `ctx.commands.register` mirroring | **fail** | residual PIR-D1 |
| installed/legacy plugin `ctx.tools.register` production model visibility | **fail** | residual PIR-D2 |
| `plugin_manager` in active GPUI model registry | **fail** | residual PIR-D3 |
| `plugin_manager` authorization adapter | **fail** | residual PIR-D4 |
| `pluginManager/*` UI Remote namespace | pass | all 15 methods exact-order equal |
| command running/ok/error state mapping | partial pass | state fold correct |
| command multiline disclosure/visual behavior | **fail** | residual PIR-D5 (new in fleet45) |

## Counted defects

### PIR-D1 — residual: JS plugin command registrations are still not captured or mirrored (major)

Compose or install a legacy JS plugin whose apply/inject calls ctx.commands.register({name:"probe",...}). Oracle behavior: registration enters the shared CommandRuntime and appears in commands/list/commands/execute (packages/interaction/commands/README.md:34-48; packages/interaction/commands/src/index.ts:263-320,332-430). Candidate behavior: exact git grep for command|Command in rust/crates/cordis/src/js_bridge/mod.rs at 31fa71b4669701467269b310d760e99e69779a77 returns zero hits; activation captures are tools/prompt/web/LLM only (js_bridge.rs lines 390-470,721-748) and post-activation mirroring handles tool/web/LLM captures only (lines 1333-1398). No registration can enter the native backend CommandRuntime used by GPUI.

Evidence: `mechanical-grep.txt`, `excerpts/rust_js_bridge_captures.txt`, `excerpts/oracle_commands.txt`, `static-analysis.json`.

### PIR-D2 — residual: Legacy/installed plugin tools still cannot reach the production GPUI model tool registry (blocker)

Install a plugin contributing ctx.tools.register and start a production desktop GPUI model turn. Oracle registers tools in the shared model-visible registry (packages/core/tools/src/index.ts:111-150). Candidate production desktop uses BrowserBackend::open at rust/apps/dsh/src/desktop_remote.rs:678; BrowserBackend::open selects BrowserBackendOptions::default at rust/apps/web/src/backend.rs:2981, whose legacy_tools is None (backend.rs:1526-1535). Legacy capture mirroring activates only for explicit options.legacy_tools (backend.rs:3121-3126), while compose_dispatcher_for_host still uses BrowserBackendOptions::default() (backend.rs:5169). rust/apps/dsh/src/desktop.rs:168-190 extracts llm/default-model/presets/permission but never the booted tools registry. AgentTurnComposer consumes only services.tool_registry (composer.rs:2136-2139), so worker registrations never become model-visible.

Evidence: `excerpts/rust_backend_options.txt`, `excerpts/rust_desktop_composition.txt`, `excerpts/rust_desktop_remote.txt`, `excerpts/rust_turn_composer.txt`, `excerpts/oracle_core_tools_registry.txt`.

### PIR-D3 — residual: plugin_manager is still absent from the active GPUI BrowserBackend model registry (blocker)

Trace a standard-profile model turn: rust/apps/web/src/backend.rs:3106 creates a fresh ToolRegistry; lines 3113-3120 register native bash, jobs, and file tools only. Exact candidate grep over rust/apps/web, rust/crates/api/session-controller, and rust/crates/core/tools finds zero plugin_manager/PluginManagerTool/tool-plugin-manager mentions. The oracle standard web preset includes @deepseek-ai/dsh-plugin-manager/tools when profileContext exists (packages/bundle/web-app/presets/standard.patch.yml:134-136). runtime_boot registers a native factory in the separate booted Cordis runtime (runtime_boot.rs:1077), but desktop never passes that registry into BrowserBackend. The model therefore cannot see or call plugin_manager.

Evidence: `mechanical-grep.txt`, `excerpts/rust_backend_options.txt`, `excerpts/rust_runtime_boot_plugin_manager.txt`, `excerpts/oracle_standard_patch.txt`, `excerpts/rust_turn_composer.txt`.

### PIR-D4 — residual: plugin_manager authorization adapter is still missing (blocker)

In the separate booted Cordis runtime where PluginManagerToolNativeFactory can register the native tool, invoke {"action":"list_plugins"}. PluginManagerToolPlugin reads pluginManagerAuthorization at rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:513-516; exact grep shows PluginManagerAuthorization only in that file as trait/wrapper/key/consumption, with no provider implementation in rust/. Execution therefore takes the None branch at tools.rs:445-447 and returns APPROVAL_UNAVAILABLE before even a read-only list. Oracle behavior resolves sandboxPolicy and runs approveEscalation before every action (packages/boot/plugin-manager/src/tools.ts:105-163).

Evidence: `mechanical-grep.txt`, `excerpts/rust_plugin_manager_tools.txt`, `excerpts/oracle_plugin_manager_tool.txt`.

### PIR-D5 — residual: Live chat command cards still bypass oracle disclosure rendering (major)

Execute bare /goal in a fresh session. The command outcome can carry multiline text. Oracle GenericCommandCard turns multiline outcome text into body (packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx:17-27), while CommandStatusRow starts expanded=false and renders body only when DisclosureRow is open (CommandStatusRow.tsx:23-58; DisclosureRow.tsx:43-122). Candidate has an oracle-shaped implementation in rust/crates/client/ui-chat/src/units/u126a/commands.rs:71-105,180-230,372-390, but exact grep finds only its declaration/no production caller. Live GPUI instead calls u115a render_row_with_interactions from rust/apps/dsh-gpui/src/main.rs:20259-20266; Row::Command dispatches to the legacy renderer at u115a/transcript.rs:2001-2007, and that renderer appends body unconditionally at transcript.rs:1189-1198 with no icon, collapsed disclosure, chevron, running shimmer, or oracle state color semantics. Multiline command output is visibly expanded by default and cannot be collapsed.

Evidence: `excerpts/oracle_chat_command.txt`, `excerpts/rust_chat_command_correct_unused.txt`, `excerpts/rust_gpui_live_row_wiring.txt`, `excerpts/rust_chat_command_live.txt`, `mechanical-grep.txt`.

## Passing surfaces

1. `commands/list` is registered in `rust/apps/web/src/backend.rs:5426-5435`; `commands/execute` in `backend.rs:626-663` and executes through `backend.rs:3284-3319`. Desktop routes derive from dispatcher inventory at `rust/apps/dsh/src/desktop_remote.rs:709-724`.
2. `BrowserBackend` composes one `CommandRuntime` at `backend.rs:3167-3174`; `command_handlers.rs:763-828` mechanically matches the six oracle first-party descriptors (`static-analysis.json`).
3. All 15 `pluginManager` Remote method names match oracle `@Remote` order exactly (`static-analysis.json`; candidate `manager.rs:2216-2232`).
4. The live transcript fold maps command outcome absence/success/failure to running/ok/error and carries multiline body text (`u115a/transcript.rs:385-390,719-727`). PIR-D5 is the live renderer/disclosure behavior, not this underlying state mapping.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `static-analysis.json`, `pass-fail-matrix.json` — mechanical comparison and matrix.
- `mechanical-grep.txt` — exact presence/absence grep evidence.
- `excerpts/` — exact-candidate and oracle line-numbered source excerpts.
- `logs/binary-verification.json` — freshness/hash evidence.
- `logs/runtime-lock-contention.json`, `logs/runtime-lock-status.txt` — serialization blockage evidence.
- `driver/` — validation-only copied runtime driver and input-method helper source; it was not executed because the lock was unavailable. `driver/macmouse.swift` was compiled only into `/tmp/dsh46-plugin-invoke-runtime/macmouse` before lock acquisition.
- `fleet45-to-candidate-relevant-files.txt` — scoped change control.

Generated: `2026-11-29T06:40:06.243451Z`.
