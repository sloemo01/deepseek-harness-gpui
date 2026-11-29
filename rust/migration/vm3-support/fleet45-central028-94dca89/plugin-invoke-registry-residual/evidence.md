# plugin-invoke-registry-residual evidence

Candidate under validation: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration). Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Rust evidence was read with `git show`/`git grep` at the exact candidate; the parent checkout was not switched and no product source was edited, committed, pushed, or built.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet45-runtime/build-manifest.json` names candidate `94dca89161d346718661593dcac0d0b06be36273` and was built at `2026-11-29T06:01:22.763363+00:00`. Both binaries match manifest SHA-256 and size (`logs/binary-verification.json`): `dsh-gpui` SHA-256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, mtime `2026-11-29T06:01:22.634499Z`. Verification time: `2026-11-29T06:10:38.835603Z`.

No dsh/dsh-gpui process was launched. The mandatory atomic mkdir lock `/tmp/dsh45-runtime-lock` remained continuously owned by other fleet45 lanes (`logs/runtime-lock-contention.json`; attempts also in `logs/runtime-lock-attempts.txt`). Therefore launch time and screenshot time are empty and this lane makes no runtime pass claim. The counted defects are negative-composition or exact live-wiring defects that are decisive without runtime. The prepared validation-only driver remains under `driver/` but did not run.

## Change control since fleet44

Relevant exact diff scope (`fleet44-to-candidate-relevant-files.txt`) contains only:

- `rust/crates/client/ui-plugin-manager/Cargo.toml`
- `rust/crates/client/ui-plugin-manager/src/units/u151a/page_view.rs`

That change is plugin-manager artwork/visual parity and does not affect command/tool registration mirroring or active model-registry composition. The core fleet44 defect evidence was nevertheless rechecked mechanically at exact candidate `94dca89161d346718661593dcac0d0b06be36273`.

## Mechanical pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Mechanical facts: `static-analysis.json`; exact grep output: `mechanical-grep.txt`.

| Surface | Result | Classification |
|---|---:|---|
| `commands/list` endpoint | pass | still fixed |
| `commands/execute` endpoint | pass | still fixed |
| first-party command catalog composition | pass | still fixed; exact six oracle descriptors equal |
| installed-plugin `ctx.commands.register` mirroring | **fail** | residual PIR-D1 |
| installed/legacy plugin `ctx.tools.register` production model visibility | **fail** | residual PIR-D2 |
| `plugin_manager` in active GPUI model registry | **fail** | residual PIR-D3 |
| `plugin_manager` authorization adapter | **fail** | residual PIR-D4 |
| `pluginManager/*` UI Remote namespace | pass | all 15 methods exact-order equal |
| command running/ok/error state mapping | partial pass | state fold correct |
| command multiline disclosure/visual behavior | **fail** | new PIR-D5 |

## Counted defects

### PIR-D1 — residual: JS plugin command registrations are not captured or mirrored (major)

Compose or install a legacy JS plugin whose apply/inject calls ctx.commands.register({name:"probe",...}). Oracle behavior: registration enters the shared CommandRuntime and appears in commands/list/commands/execute (packages/interaction/commands/README.md:34-45; src/index.ts:263-320,360-430). Candidate behavior: exact git grep for command/Command in rust/crates/cordis/src/js_bridge/mod.rs returns zero hits; activation captures are tools/prompt/web/LLM only (js_bridge lines 390-470,721-748) and post-activation mirroring handles tool/web/LLM captures only (lines 1333-1395). The registration cannot enter the native backend CommandRuntime used by GPUI.

Evidence: `mechanical-grep.txt`, `excerpts/rust_js_bridge_captures.txt`, `excerpts/oracle_commands.txt`.

### PIR-D2 — residual: plugin tools cannot reach production GPUI model registry (blocker)

Install a plugin contributing ctx.tools.register and start a production desktop GPUI model turn. The oracle registers tools in the shared model-visible registry (packages/core/tools/src/index.ts:111-150). Candidate desktop uses BrowserBackend::open (desktop_remote.rs:678), which selects BrowserBackendOptions::default whose legacy_tools is None (backend.rs:1526-1535,2979-2980). Legacy capture mirroring activates only for explicit options.legacy_tools (backend.rs:3117-3122), while compose_dispatcher_for_host also defaults it away (backend.rs:5147-5152). desktop.rs:170-188 extracts llm/default-model/presets/permission but never the booted tools registry. AgentTurnComposer consumes only services.tool_registry (composer.rs:2136-2139), so the worker registration never becomes model-visible.

Evidence: `excerpts/rust_backend_options.txt`, `excerpts/rust_desktop_composition.txt`, `excerpts/rust_desktop_remote.txt`, `excerpts/rust_turn_composer.txt`, `excerpts/oracle_core_tools_registry.txt`.

### PIR-D3 — residual: plugin_manager absent from active GPUI model registry (blocker)

Trace a standard-profile model turn: backend.rs:3102 creates a fresh ToolRegistry; lines 3109-3116 register native bash, jobs, and file tools only. Exact grep over rust/apps/web, rust/crates/api/session-controller, and rust/crates/core/tools finds zero plugin_manager/PluginManagerTool/tool-plugin-manager mentions. The oracle standard web preset includes @deepseek-ai/dsh-plugin-manager/tools when profileContext exists (standard.patch.yml:134-136). Although runtime_boot registers a native factory in the separate booted Cordis runtime (runtime_boot.rs:1071-1078), desktop never passes that registry into BrowserBackend. The model therefore cannot see or call plugin_manager.

Evidence: `mechanical-grep.txt`, `excerpts/rust_backend_options.txt`, `excerpts/rust_runtime_boot_plugin_manager.txt`, `excerpts/oracle_standard_patch.txt`.

### PIR-D4 — residual: plugin_manager authorization adapter missing (blocker)

In the separate booted Cordis runtime where PluginManagerToolNativeFactory can register the native tool, invoke {"action":"list_plugins"}. PluginManagerToolPlugin reads pluginManagerAuthorization at tools.rs:513-516; exact grep shows PluginManagerAuthorization only in u094c/tools.rs as trait/wrapper/key/consumption, with no provider implementation in rust/. Execution therefore takes the None branch at tools.rs:445-448 and returns APPROVAL_UNAVAILABLE before even a read-only list. Oracle behavior resolves sandboxPolicy and runs approveEscalation before every action (packages/boot/plugin-manager/src/tools.ts:105-163).

Evidence: `mechanical-grep.txt`, `excerpts/rust_plugin_manager_tools.txt`, `excerpts/oracle_plugin_manager_tool.txt`.

### PIR-D5 — new: live chat command cards bypass oracle disclosure rendering (major)

Execute bare /goal in a fresh session. The candidate goal command returns multiline text ("No goal is currently set.\nUsage...", u035b/mod.rs:455-457). Oracle GenericCommandCard turns multiline outcome text into body (GenericCommandCard.tsx:18-27), while CommandStatusRow starts expanded=false and renders body only when the DisclosureRow is open (CommandStatusRow.tsx:24-57; DisclosureRow.tsx:114-121). Candidate has an oracle-shaped implementation in u126a/commands.rs:180-229 and render_command_node_view at 372-389, but exact grep finds only the declaration/no production caller. Live GPUI instead calls u115a render_row_with_interactions from main.rs:20185-20192; Row::Command dispatches to the legacy renderer at transcript.rs:2001-2008, and that renderer appends body unconditionally at transcript.rs:1189-1197 with no icon, collapsed disclosure, chevron, running shimmer, or oracle state color semantics. Thus multiline command output is visibly expanded by default and cannot be collapsed.

Evidence: `excerpts/rust_goal_multiline.txt`, `excerpts/oracle_chat_command.txt`, `excerpts/rust_chat_command_correct_unused.txt`, `excerpts/rust_gpui_live_row_wiring.txt`, `excerpts/rust_chat_command_live.txt`.

## Passing surfaces

1. `commands/list` is registered in `rust/apps/web/src/backend.rs:5405-5418`; `commands/execute` in `backend.rs:617-663` and executes through `backend.rs:3262-3301`. Desktop routes derive from dispatcher inventory at `rust/apps/dsh/src/desktop_remote.rs:709-724`.
2. `BrowserBackend` composes one `CommandRuntime` at `backend.rs:3150-3157`; `command_handlers.rs:762-828` mechanically matches the six oracle first-party descriptors exactly (`static-analysis.json.first_party_command_catalog_comparison.exact_equal = true`).
3. All 15 `pluginManager` Remote method names match oracle `@Remote` order exactly (`static-analysis.json.plugin_manager_remote_method_comparison.exact_order_equal = true`).
4. The live transcript fold maps command outcome absence/success/failure to running/ok/error and carries multiline body text (`excerpts/rust_chat_command_live.txt`). PIR-D5 is about the live renderer/disclosure behavior, not this underlying state mapping.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `static-analysis.json`, `pass-fail-matrix.json` — mechanical comparison and matrix.
- `mechanical-grep.txt` — exact presence/absence grep evidence.
- `excerpts/` — exact-candidate and oracle line-numbered source excerpts.
- `logs/binary-verification.json` — freshness/hash evidence.
- `logs/runtime-lock-contention.json`, `logs/runtime-lock-attempts.txt` — serialization blockage evidence.
- `driver/` — validation-only static extractor and prepared runtime driver; the runtime driver was not executed.
- `fleet44-to-candidate-relevant-files.txt` — scoped change control.

Generated: `2026-11-29T06:13:31.231452Z`.
