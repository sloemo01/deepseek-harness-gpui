# fleet53 plugin-invoke-registry-residual
Generated: `2026-11-29T11:12:30.160232Z`
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Binary manifest build: `2026-11-29T10:56:56.692688+00:00`; exact sha256/size match: `True`  
Runtime: **not launched** — static exact-candidate evidence is decisive; no screenshots. Binaries were hash-verified before analysis.

## Verdict

**FAIL — 7 open defects.** fleet45 evidence is partially stale: command/tool mirroring and plugin-manager tool registration improved, but production command wiring regressed, mirrored invocation semantics remain incomplete, plugin-manager authorization is absent, and command-card visual parity remains residual.

## F53-PIR-D1 — commands/execute production endpoint (blocker; new regression at 6839679c; fleet45 commands/execute pass is stale)

The GPUI shell still posts commands/execute, but the exact candidate has no production backend registration for that endpoint. The candidate’s own backend contract explicitly marks it not composed (GPUI-BC-004). A slash command therefore cannot reach any CommandRuntime through the production Remote plane.

Reproduction:
1. Open a GPUI chat session.
2. Submit a registered slash command such as /goal or /permission <preset>.
3. Session.command() delegates to NativeCommandsNamespace.execute, which POSTs /api/commands/execute.
4. The Host gateway has no commands/execute implementation, so the call fails before parse, lifecycle logging, attachment admission, or handler invocation.

Candidate refs:
- `rust/apps/dsh-gpui/src/remote.rs:323-360 posts endpoint commands/execute`
- `rust/apps/dsh-gpui/src/main.rs:12308 invokes session.command(line) for slash submission`
- `rust/migration/validation/gpui-desktop-backend-contract.md:35 and :65 state commands/execute is consumed but not composed`
- `mechanical grep commands_execute_production_backend exit=1 over rust/apps/web/src and rust/apps/dsh/src`
Oracle refs:
- `packages/interaction/commands/src/index.ts:360-430 @Remote execute parses, logs command/run and command/done, admits attachments, invokes the handler, and returns CommandExecution`
Evidence: `excerpts/rust_gpui_command_client_and_live_wiring.txt`, `excerpts/rust_contract_command_gap.txt`, `oracle_commands.txt`, `mechanical-grep.txt`

## F53-PIR-D2 — commands/list production catalog / command registry mirroring visibility (blocker; new regression at 6839679c; fleet45 catalog composition conclusion is stale)

The booted profile now has real JS command capture/mirror machinery, but BrowserBackend creates a fresh empty CommandRuntime instead of using the booted profile commands service. No production code extracts the profile commands service. commands/list reads only the detached backend runtime, so mirrored oracle/profile commands are not visible in the production catalog.

Reproduction:
1. Boot the standard profile; oracle patch entries include command-goal, plan-mode, and command-compact.
2. Let the JS bridge mirror their ctx.commands.register captures into the booted profile CommandRuntime.
3. Query commands/list for a live session through the desktop/web Host.
4. The endpoint reads BrowserBackend.command_runtime, a separate CommandRuntime::new() whose constructor starts with empty global/scoped maps; the response is empty or misses every profile command.

Candidate refs:
- `rust/apps/web/src/backend.rs:2672 creates command_runtime: Arc::new(CommandRuntime::new())`
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:563-584 constructor initializes empty command maps`
- `rust/apps/web/src/backend.rs:5408-5418 commands/list reads backend.command_runtime()`
- `mechanical grep profile_command_service_extraction exit=1 over rust/apps/web/src and rust/apps/dsh/src`
- `rust/apps/dsh/src/desktop_remote.rs:2609-2665 regression test asserts only that the returned value is an array, so an empty detached catalog passes`
Oracle refs:
- `packages/interaction/commands/src/index.ts:285-291 register commits into the one live commands service`
- `packages/interaction/commands/src/index.ts:314-320 list returns the effective name-sorted registry view`
- `packages/bundle/web-app/presets/standard.patch.yml:47-48,57-58,81-82 standard profile includes goal/plan/compact command plugins`
Evidence: `excerpts/rust_backend_command_runtime_isolation.txt`, `excerpts/rust_command_runtime_constructor_empty.txt`, `excerpts/rust_command_list_test_hollow_assertion.txt`, `excerpts/rust_profile_mirror_mounts.txt`, `excerpts/rust_command_mirror_capture.txt`, `excerpts/rust_command_mirror_impl.txt`, `oracle_commands.txt`, `oracle_standard_patch.txt`, `mechanical-grep.txt`

## F53-PIR-D3 — plugin_manager authorization/approval behavior (blocker; residual fleet45 PIR-D4, changed impact because plugin_manager registration is now fixed and this failure is unmasked)

PluginManagerToolNativeFactory is now registered in both desktop and web boot, but no production implementation of PluginManagerAuthorization exists. The tool captures authorization=None and every action, including read-only list_plugins/list_bundles, returns APPROVAL_UNAVAILABLE before manager execution.

Reproduction:
1. In a profile where plugin_manager is present, invoke the model tool plugin_manager with {"action":"list_plugins"}.
2. PluginManagerToolPlugin reads pluginManagerAuthorization and finds no service.
3. Execution takes the None branch and returns APPROVAL_UNAVAILABLE before list pagination or manager access.

Candidate refs:
- `rust/apps/dsh/src/runtime_boot.rs:449-452 and rust/apps/web/src/bin/dsh-web.rs:365-368 register PluginManagerToolNativeFactory`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:382-393 declares the authorization trait/service key`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:445-448 returns APPROVAL_UNAVAILABLE when absent`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs:513-516 merely reads the optional service`
- `mechanical grep plugin_manager_authorization_all_rust finds only u094c/tools.rs`
Oracle refs:
- `packages/boot/plugin-manager/src/tools.ts:105-112 resolves sandboxPolicy and calls approveEscalation before every action`
- `packages/bundle/web-app/presets/standard.patch.yml:134-136 includes plugin-manager/tools when profileContext exists`
Evidence: `excerpts/rust_plugin_manager_tool_registration.txt`, `excerpts/rust_plugin_manager_authorization.txt`, `oracle_plugin_manager_tool.txt`, `oracle_standard_patch.txt`, `mechanical-grep.txt`

## F53-PIR-D4 — chat-visible multiline command body disclosure/visual parity (major; residual fleet45 PIR-D5)

The oracle-shaped u126a command renderer exists but remains unreferenced. Live GPUI rows still go through u115a render_row_with_interactions/render_command_status_row, which appends multiline body text unconditionally with no collapsed DisclosureRow, chevron, command icon, running shimmer, or oracle state color semantics. Multiline command output is expanded by default and cannot be collapsed.

Reproduction:
1. Execute a command that returns multiline text, for example bare /goal with no goal set.
2. Observe the chat command row after settlement.
3. The full multiline body is visible immediately under the summary and no disclosure control exists, unlike the oracle collapsed-by-default card.

Candidate refs:
- `rust/crates/client/ui-chat/src/units/u126a/commands.rs:71-165 implements expanded/chevron/body semantics`
- `rust/crates/client/ui-chat/src/units/u126a/commands.rs:372-389 is the only render_command_node_view reference (its definition)`
- `rust/apps/dsh-gpui/src/main.rs:20192-20199 live list calls u115a render_row_with_interactions`
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1148-1199 always appends body when present`
Oracle refs:
- `packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx:17-27 extracts multiline body`
- `packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx:23-57 useState(false), DisclosureRow, chevron/icon/shimmer semantics`
- `packages/client/ui-primitives/src/DisclosureRow.tsx:43-122 disclosure expansion behavior`
Evidence: `excerpts/rust_chat_command_live.txt`, `excerpts/rust_chat_command_correct_unused.txt`, `excerpts/rust_gpui_command_client_and_live_wiring.txt`, `oracle_chat_command.txt`, `mechanical-grep.txt`

## F53-PIR-D5 — mirrored command invocation agent authority (blocker; changed fleet45 PIR-D1: mirror exists but command invocation is not oracle-compatible; currently masked by F53-PIR-D1/D2)

CommandRuntimeMirror does not pass the exact live Agent required by the oracle. It synthesizes a plain JSON object containing only id/sessionId/session.id, and the worker passes that object directly to the JS command handler. Oracle handlers can call live Agent and Session methods; first-party /goal passes the agent to ctx.goals and calls agent.followup for attachments, so mirrored command execution is incompatible even after the missing production endpoint/registry wiring is fixed.

Reproduction:
1. Compose a legacy command plugin whose handler uses the oracle live Agent, such as /goal with attachments or any goal-domain mutation.
2. After connecting commands/execute and the profile registry, invoke the command through the mirror.
3. The worker receives only a plain object; agent.followup is not a function and session append/snapshot/seq behavior required by the goals domain is absent.

Candidate refs:
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99 synthesizes id/sessionId/session.id only`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6303-6311 passes commandFacts.agent directly into definition.handler`
Oracle refs:
- `packages/interaction/commands/src/index.ts:41-57 CommandInvocation.agent is the exact Agent`
- `packages/goal/command-goal/src/index.ts:118-123 uses invocation.agent.followup`
- `packages/goal/command-goal/src/index.ts:136-174 passes invocation.agent to ctx.goals mutations`
Evidence: `excerpts/rust_command_mirror_agent_projection.txt`, `excerpts/oracle_command_invocation_goal.txt`

## F53-PIR-D6 — mirrored tool deferContext/concludeTurn execution effects (major; new at 6839679c validation; latent in the hybrid tool mirror)

The worker deliberately serializes deferredContexts and concludesTurn out of a JS tool execution, but the native mirror reads only outcome.value and never applies those effects to the native ToolRunContext. Model/user-visible follow-up context and turn termination requested by legacy tools are silently dropped.

Reproduction:
1. Register a legacy JS tool whose execute calls exec.deferContext(...) or exec.concludeTurn() (oracle tool-goal does the former).
2. Invoke it through the mirrored native ToolRegistry.
3. The worker returns those effects in JsToolInvokeOutcome, but js_mirror.rs returns only outcome?.value; the native pipeline sees no deferred context or conclusion.

Candidate refs:
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6236-6241 collects deferContext/concludeTurn in the worker shim`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:6275-6279 returns them in the outcome`
- `rust/crates/cordis/src/js_bridge/mod.rs:531-536 defines those outcome fields`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237 discards everything except outcome.value`
Oracle refs:
- `packages/core/tools/src/pipeline.ts:141-146 deferContext/concludeTurn mutate native execution state`
- `packages/core/tools/src/pipeline.ts:570-581 concludingExecutions is reflected in the final result`
- `packages/goal/tool-goal/src/index.ts:301-310 product legacy tool uses exec.deferContext`
Evidence: `excerpts/rust_tool_worker_capture_invoke.txt`, `excerpts/rust_tool_mirror_invocation.txt`, `excerpts/oracle_tool_contract.txt`

## F53-PIR-D7 — mirrored tool definition facets and registration options (major; new at 6839679c validation; latent in the hybrid tool mirror)

The worker capture keeps only scalar discovery metadata plus one execute/render callback id. It ignores tools.register options and never mirrors output.presentationMeta, projectContent, finalizeContent, isConcurrencySafe, presentCall, or presentResult. The native mirror hard-codes all those facets to None. Legacy first-party tools such as web_search/web_fetch and fs read/edit use these exact oracle facets, so scheduling, result post-processing, persisted metadata, and chat cards diverge from the oracle.

Reproduction:
1. Boot a profile containing legacy web or filesystem tools.
2. Invoke web_search/web_fetch or read/edit through the mirrored registry.
3. Compare scheduling/metadata/transcript cards with the oracle: concurrency classifiers are absent, presentationMeta is never projected, and presentCall/presentResult cannot produce oracle web/search/read/diff cards.

Candidate refs:
- `rust/crates/cordis/src/js_bridge/node_worker.rs:2955-2989 accepts options but captures only scalar metadata/hasRender`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313 sets presentation_meta/project_content/finalize_content/is_concurrency_safe/present_call/present_result to None`
- `mechanical inspection finds no presentCall/presentResult/presentationMeta/concurrency bridge path in the worker or mirror`
Oracle refs:
- `packages/core/tools/src/schema.ts:491-545 DefineToolOptions owns these facets`
- `packages/core/tools/src/pipeline.ts:100-115 isConcurrencySafe controls parallel scheduling`
- `packages/core/tools/src/pipeline.ts:570-579 presentationMeta is projected into durable result metadata`
- `packages/web/tool-web/src/search.ts:402-419 and packages/web/tool-web/src/fetch.ts:497-516 product legacy tools use presentationMeta/concurrency/presenters`
Evidence: `excerpts/rust_tool_worker_capture_invoke.txt`, `excerpts/rust_tool_mirror_invocation.txt`, `excerpts/oracle_tool_contract.txt`

## Fixed/passing surfaces
- **JS ctx.commands.register capture/mirror machinery** — fixed-in-profile fleet45 PIR-D1: JsCommandCapture, JsCommandMirror, worker invoke_command, activation mirroring, CommandRuntimeMirror implementation, and CommandsPlugin service mount all exist; production visibility remains blocked by F53-PIR-D1/D2.
- **installed/legacy plugin ctx.tools.register reaching production model registry** — fixed fleet45 PIR-D2: ToolsPlugin mounts the JS tool mirror; desktop extracts the booted ToolRegistry at desktop.rs:187-205; backend uses profile tooling at backend.rs:2552-2568 and passes that registry into TurnCompositionServices at backend.rs:2594-2597.
- **plugin_manager model tool registration** — fixed fleet45 PIR-D3: PluginManagerToolNativeFactory registered by desktop runtime_boot.rs:449-452 and web dsh-web.rs:365-368; invocation remains defective because F53-PIR-D3 has no authorization adapter.
- **pluginManager/* UI remote namespace** — still-pass: Rust METHODS exactly match all 15 oracle @Remote methods in order (static-analysis.json).
- **standard profile command/plugin composition source** — pass-input-source: candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml sha256 exactly equals the TypeScript oracle file.
- **chat command lifecycle state mapping** — partial-pass: u115a fold maps absent outcome/success/failure to running/ok/error and extracts multiline body; visual disclosure remains F53-PIR-D4.

## Pass/fail matrix

See `pass-fail-matrix.json`; machine-readable verdict is `result.json`; exact grep output is `mechanical-grep.txt`; line-numbered exact-candidate/oracle excerpts are under `excerpts/`.
