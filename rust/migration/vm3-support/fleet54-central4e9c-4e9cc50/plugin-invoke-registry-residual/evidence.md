# fleet54 plugin-invoke-registry-residual

Generated: `2026-11-29T11:52:36Z` (final assembly; extractor timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`)  
Lane: `plugin-invoke-registry-residual`  
Exact candidate/central commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
fleet53 immediate baseline: `6839679c8d6163bd9a392e397c242a1b385b661f` artifacts, used only as prior evidence.

## Verdict

**FAIL — 8 open defects.** Seven fleet53 plugin-invocation/registry defects remain residual at exact candidate `4e9cc501`. One new oracle-composition drift is present: the Standard preset now enables `apply_patch` even though the exact TypeScript oracle Standard preset disables it.

The candidate is not a blind copy of fleet53: `node_worker.rs`, `backend.rs`, `runtime_boot.rs`, and GPUI `main.rs` changed. In particular, mirrored **tool** invocation now has a live-agent plane projection (`agents/resolveToolAgent`/`mirrorAgent`). That improvement does **not** repair mirrored **command** invocation: the command mirror file is byte-identical to fleet53 and still passes a plain identity-only object. The tool-effect and tool-facet discard sites are also byte-identical to fleet53.

## Runtime freshness and serialization

| fact | value |
|---|---|
| manifest | `/Users/devin/dsh-fleet54-runtime/build-manifest.json` |
| manifest candidate | `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` — exact |
| manifest build exit | `0` |
| binary built at | `2026-11-29T11:33:17.537254+00:00` |
| `dsh` | `/tmp/dshcentralrel-target/release/dsh`, sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688` — exact manifest match |
| `dsh-gpui` | `/tmp/dshcentralrel-target/release/dsh-gpui`, sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784` — exact manifest match |
| binary verification time | `2026-11-29T11:48:34Z` in `logs/binary-verification.json` (same hashes also manually verified before static analysis) |
| runtime launch | **none** — exact-candidate static evidence is decisive for every open defect; no screenshot was needed |
| runtime lock | `/tmp/dsh54-runtime-lock` was not acquired. Final recorded attempt `2026-11-29T11:49:44.779381Z` found owner `lane=bash-jobs-lifecycle-residual fleet54`, pid `29721`, acquired `2026-11-29T11:42:15Z`; this lane did not steal or overwrite it (`runtime-lock-attempt.json`) |

Because no `dsh`, `dsh-gpui`, GUI, or app process was launched, no process-tree cleanup was required and no runtime state was created by this lane. A hash-verified runtime driver is preserved at `driver/validate_runtime.py` for reproduction once the fleet lock is available, but it was not executed.

## Exact-source method

All Rust inspection used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` or `git grep` at that commit. No branch was switched and the mutable parent checkout was not treated as candidate source. Oracle inspection used exact commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Machine facts are in `static-analysis.json`; exact grep invocations and output are in `mechanical-grep.txt`; line-numbered excerpts are under `excerpts/`.

fleet53 continuity is mechanical, not inferred: `fleet53-file-continuity.json` hashes the same exact files at `6839679c` and `4e9cc501`. Relevant results:

- unchanged: command mirror, tool mirror, command runtime, u115a transcript renderer, u126a oracle-shaped command renderer, plugin-manager tool implementation, GPUI remote command client;
- changed: JS worker, web backend, desktop boot, GPUI main;
- the changes do not extract the profile command service, register `commands/execute`, repair command invocation authority, or connect the unused u126a renderer.

## Defects

### F54-PIR-D1 — residual: `commands/execute` production endpoint is still absent (blocker)

**fleet53 overlap:** residual F53-PIR-D1. **fleet45 overlap:** fleet45 passing evidence is stale; the regression entered in the 6839679c wave and remains present.

Reproduction:

1. Open a GPUI chat session.
2. Submit a registered slash command such as `/goal`.
3. `execute_command_line` calls `session.command(line)` (`rust/apps/dsh-gpui/src/main.rs:12178-12198`).
4. `NativeCommandsNamespace.execute` POSTs `/api/commands/execute` (`rust/apps/dsh-gpui/src/remote.rs:323-390`).
5. Exact grep `commands_execute_production_backend_exact` over `rust/apps/web/src` and `rust/apps/dsh/src` exits 1 with no production implementation. The candidate’s own contract still says `commands/execute` is consumed but **not composed** (`rust/migration/validation/gpui-desktop-backend-contract.md:34-35,65`).

Oracle expectation: `packages/interaction/commands/src/index.ts:360-430` is a `@Remote execute` implementation that parses, appends `command/run` and `command/done`, admits attachments, invokes the handler, and returns `CommandExecution`.

Evidence: `excerpts/rust_gpui_command_client_and_live_wiring.txt`, `excerpts/rust_contract_command_gap.txt`, `excerpts/oracle_commands.txt`, `mechanical-grep.txt`.

### F54-PIR-D2 — residual: `commands/list` reads a detached empty registry (blocker)

**fleet53 overlap:** residual F53-PIR-D2. **fleet45 overlap:** fleet45 passing evidence is stale; the regression entered in the 6839679c wave and remains present.

The booted profile does create a real command runtime and mirror: `CommandsPlugin` provides service `commands` and mounts `CommandRuntimeMirror` over that runtime (`rust/crates/boot/app-boot/src/units/u093a/factories.rs:1196-1228`). Production never extracts that service. Instead:

- `rust/apps/web/src/backend.rs:2678` constructs `command_runtime: Arc::new(CommandRuntime::new())`;
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:563-584` starts with empty global/scoped command maps;
- `rust/apps/web/src/backend.rs:5426-5436` implements `commands/list` by reading `backend.command_runtime().list(...)`;
- exact grep `profile_command_service_extraction_exact` exits 1: no production extraction of the booted `commands` service;
- the desktop regression test still asserts only that the returned value is an array, so an empty detached catalog passes.

Reproduction: boot the standard profile, allow legacy command plugins to mirror into the profile runtime, create a session, query `commands/list`; the endpoint reads the separate empty backend runtime and misses profile commands.

Oracle expectation: `register` commits into the one live commands service and `list` returns its effective name-sorted registry view (`packages/interaction/commands/src/index.ts:285-291,314-320`).

Evidence: `excerpts/rust_backend_command_runtime_isolation.txt`, `excerpts/rust_command_runtime_constructor_empty.txt`, `excerpts/rust_profile_mirror_mounts.txt`, `excerpts/rust_command_list_test_hollow_assertion.txt`, `mechanical-grep.txt`.

### F54-PIR-D3 — residual: `plugin_manager` authorization/approval adapter is absent (blocker)

**fleet53 overlap:** residual F53-PIR-D3. **fleet45 overlap:** residual fleet45 PIR-D4, now unmasked because tool registration exists.

`PluginManagerToolNativeFactory` remains registered in desktop and web boot, but exact grep `plugin_manager_authorization_exact` finds `PluginManagerAuthorization` only in `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs` — trait, service wrapper, consumption, and tests/implementation are absent elsewhere. At `tools.rs:445-448`, the `None` branch returns `APPROVAL_UNAVAILABLE` before any manager action, including read-only `list_plugins`/`list_bundles`.

Reproduction: invoke model tool `plugin_manager` with `{ "action": "list_plugins" }`; registration succeeds, then execution fails before pagination or manager access because no authorization service exists.

Oracle expectation: `packages/boot/plugin-manager/src/tools.ts:105-112` resolves `sandboxPolicy` and calls `approveEscalation` before every action.

Evidence: `excerpts/rust_plugin_manager_authorization.txt`, `excerpts/rust_plugin_manager_tool_registration.txt`, `excerpts/oracle_plugin_manager_tool.txt`, `mechanical-grep.txt`.

### F54-PIR-D4 — residual: chat-visible multiline command body disclosure/visual parity (major)

**fleet53 overlap:** residual F53-PIR-D4. **fleet45 overlap:** residual fleet45 PIR-D5.

The oracle-shaped u126a renderer still exists but exact grep `render_command_node_view_references_exact` has only its definition (`rust/crates/client/ui-chat/src/units/u126a/commands.rs:372`). Live GPUI rows still call u115a `render_row_with_interactions` (`rust/apps/dsh-gpui/src/main.rs:20193`). `u115a render_command_status_row` (`rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1148-1199`) unconditionally appends multiline body text when present; there is no oracle collapsed-by-default `DisclosureRow`, chevron, command icon, running shimmer, or oracle state color semantics.

Reproduction: execute a command producing multiline output, such as bare `/goal` with no goal set. The full multiline body is visible immediately and cannot be collapsed, unlike the oracle card.

Oracle expectation: `GenericCommandCard.tsx:17-27` extracts multiline body; `CommandStatusRow.tsx:23-57` uses `useState(false)`, `DisclosureRow`, chevron/icon/shimmer; `DisclosureRow.tsx:43-122` owns expansion behavior.

Evidence: `excerpts/rust_chat_command_live.txt`, `excerpts/rust_chat_command_correct_unused.txt`, `excerpts/rust_gpui_command_client_and_live_wiring.txt`, `excerpts/oracle_chat_command.txt`.

### F54-PIR-D5 — residual: mirrored command invocation still lacks live Agent authority (blocker)

**fleet53 overlap:** residual F53-PIR-D5. **fleet45 overlap:** changed fleet45 PIR-D1 — mirror machinery now exists, but invocation authority is not oracle-compatible.

The command mirror source is byte-identical to fleet53 (`fleet53-file-continuity.json`). At `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99` it synthesizes a plain JSON object with only `id`, `sessionId`, and `session.id`. At `rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6475`, the worker passes `commandFacts.agent` directly to the legacy command handler. Unlike the new tool path, there is no `agents/resolveToolAgent`, `mirrorAgent`, `followup`, live session event plane, or domain-capable Agent proxy in the command path.

Reproduction: after connecting the missing endpoint/registry, invoke `/goal` with attachments or a goal mutation. Oracle `/goal` calls `invocation.agent.followup` and passes the exact agent into `ctx.goals`; the mirrored plain object cannot perform either.

Oracle expectation: `CommandInvocation.agent` is the exact receiving `Agent` (`packages/interaction/commands/src/index.ts:41-57`); `execute` forwards that exact object (`index.ts:421`); `/goal` uses `agent.followup` and `ctx.goals` (`packages/goal/command-goal/src/index.ts:118-174`).

Evidence: `excerpts/rust_command_mirror_agent_projection.txt`, `excerpts/oracle_command_invocation_goal.txt`.

### F54-PIR-D6 — residual: mirrored tool `deferContext`/`concludeTurn` effects are collected then discarded (major)

**fleet53 overlap:** residual F53-PIR-D6. **fleet45 overlap:** newly identified in fleet53; still latent at 4e9cc501.

The worker collects `deferredContexts` and `concludesTurn` in its execution shim and returns both fields (`rust/crates/cordis/src/js_bridge/node_worker.rs:6385-6438`; bridge struct fields at `js_bridge/mod.rs:531-536`). The native mirror still returns only `Ok(outcome?.value)` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237`). It never applies deferred context or turn conclusion to the native `ToolRunContext`. The tool mirror file is byte-identical to fleet53.

Reproduction: register a legacy JS tool that calls `exec.deferContext(...)` or `exec.concludeTurn()` (oracle `tool-goal` uses `deferContext`), invoke it through the mirrored registry, and observe that follow-up context/turn termination are silently dropped.

Oracle expectation: `packages/core/tools/src/pipeline.ts:141-146` mutates execution state; `pipeline.ts:570-581` reflects conclusion in the final result; `packages/goal/tool-goal/src/index.ts:301-310` is a product use.

Evidence: `excerpts/rust_tool_worker_capture_invoke.txt`, `excerpts/rust_tool_mirror_invocation.txt`, `excerpts/oracle_tool_contract.txt`.

### F54-PIR-D7 — residual: mirrored tool registration drops options and function facets (major)

**fleet53 overlap:** residual F53-PIR-D7. **fleet45 overlap:** newly identified in fleet53; still latent at 4e9cc501.

The worker registration capture stores only scalar metadata plus `hasRender` (`node_worker.rs:3132-3142`). It does not capture registration `options.when` into the native mirror and does not bridge `output.presentationMeta`, `projectContent`, `finalizeContent`, `isConcurrencySafe`, `presentCall`, or `presentResult`. The native mirror hard-codes all those facets to `None` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313`). This file is byte-identical to fleet53.

Reproduction: boot a profile with legacy web/filesystem tools, invoke `web_search`/`web_fetch` or read/edit through the mirrored registry, and compare scheduling/result metadata/transcript cards with the oracle. Concurrency classifiers are absent, presentation metadata is never projected, post-processing cannot run, and oracle-specific cards cannot be produced.

Oracle expectation: registration options are part of the service contract (`packages/core/tools/src/contracts.ts:124`); `DefineToolOptions` owns the facets (`schema.ts:491-545`); the pipeline uses concurrency and presentation metadata (`pipeline.ts:100-115,570-579`); product web tools use these facets (`packages/web/tool-web/src/search.ts:402-419`, `fetch.ts:497-516`).

Evidence: `excerpts/rust_tool_worker_capture_invoke.txt`, `excerpts/rust_tool_mirror_invocation.txt`, `excerpts/oracle_tool_contract.txt`, `mechanical-grep.txt`.

### F54-PIR-D8 — new at 4e9cc501: Standard preset enables `apply_patch` unlike the oracle (major oracle-composition drift)

**fleet53 overlap:** new. fleet53’s embedded Standard patch was byte-identical to the oracle. **fleet45 overlap:** new drift, not residual.

Exact diff (`standard-patch-oracle.diff`) is only:

```diff
-              # Set false to drop the apply_patch tool beside edit.
-              applyPatch: false
+              applyPatch: true
```

Candidate: `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-30`. Oracle: `packages/bundle/web-app/presets/standard.patch.yml:27-31`. This is not an unused reference copy: `rust/crates/bundle/web-app/src/units/u099c/mod.rs:24-42` embeds that exact patch with `include_str!`, `rust/crates/boot/app-boot/src/units/u093a/composition.rs:36-48` selects embedded bundle patches, and `rust/apps/dsh/src/runtime_boot.rs:220-238` parses them into the production composition. Oracle `tool-fs` documents `applyPatch` as opt-in and defaults it false (`packages/fs/tool-fs/src/index.ts:36-37,53`); registration calls `applyApplyPatchTool` only when true (`index.ts:97-101`). Therefore the Rust Standard preset's model-visible tool catalog gains `apply_patch` where the exact oracle Standard catalog excludes it.

The introducing commit inside the candidate range is `5578602a4924774a66994be31a5877b7b78dcb64` (`Enable apply_patch in the Standard web preset`). The commit is intentional by subject, but no oracle-compatible composition evidence or documented accepted deviation was present in the exact candidate artifacts inspected here; mechanically it is an exact oracle drift and model-visible catalog divergence. The separate TypeScript payload reference copies under `packages/` remain byte-identical (`candidate-oracle-file-comparison.json`), but those are not the embedded patch bytes selected above; see `candidate-oracle-file-comparison-note.txt`.

Evidence: `standard-patch-oracle.diff`, `excerpts/rust_standard_patch_apply_patch_drift.txt`, `excerpts/rust_embedded_standard_patch_use.txt`, `static-analysis.json`.

## Fixed, improved, and passing surfaces

- **JS `ctx.commands.register` capture/mirror machinery:** still present. `JsCommandCapture`, `JsCommandMirror`, worker `invoke_command`, activation mirroring, `CommandRuntimeMirror`, and `CommandsPlugin` service mount exist. This is an internal pass but production-visible behavior is masked by D1/D2.
- **Installed/legacy plugin `ctx.tools.register` reaching the production model registry:** still passing. `ToolsPlugin` mounts the JS tool mirror; desktop extracts the booted `ToolRegistry` (`rust/apps/dsh/src/desktop.rs:186-206`); backend profile tooling flows into `TurnCompositionServices` (`rust/apps/web/src/backend.rs:2554` and following).
- **Mirrored tool Agent projection:** improved at 4e9cc501. Native facts now carry `scopeKey` and session facts, and the worker can resolve `agents/resolveToolAgent` then use `mirrorAgent` (`node_worker.rs:6407-6429`). This improvement does not apply to commands (D5).
- **`plugin_manager` model tool registration:** still passing as registration. Desktop `runtime_boot.rs` and web `dsh-web.rs` register `PluginManagerToolNativeFactory`; invocation remains blocked by D3.
- **`pluginManager/*` UI remote namespace:** still passing mechanically. Rust `METHODS` exactly match the 15 oracle `@Remote` methods in order (`static-analysis.json`).
- **chat command lifecycle state mapping:** partial pass. u115a maps absent outcome/success/failure to running/ok/error and extracts multiline body; visual disclosure remains D4.
- **command rows in Standard patch:** the six command plugin rows remain present, but the Standard patch is no longer oracle-identical because of D8.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Defect machine records: `defects.json`. Final lane verdict record: `result.json`.

| surface | result |
|---|---|
| booted-profile JS `ctx.tools.register` mirroring into production model registry | pass |
| mirrored tool live Agent projection | pass-improved/static |
| mirrored tool `deferContext`/`concludeTurn` effects | fail — D6 |
| mirrored tool registration options/function facets | fail — D7 |
| booted-profile JS `ctx.commands.register` capture/mirror machinery | pass-internal, production-masked |
| `commands/list` production catalog reflects booted registry | fail — D2 |
| `commands/execute` production endpoint | fail — D1 |
| mirrored command live Agent authority | fail — D5 |
| `plugin_manager` model tool registration | pass-registration |
| `plugin_manager` authorization/approval behavior | fail — D3 |
| `pluginManager/*` UI remote namespace | pass |
| Standard profile command/plugin composition source | fail — D8 |
| chat command lifecycle state mapping | partial-pass |
| chat command multiline body disclosure/visual parity | fail — D4 |

## Commands and artifact discipline

Exact command inventory and timestamps: `COMMANDS_AND_TIMESTAMPS.txt`. Main extractors:

```sh
python3 driver/generate_static_evidence.py
python3 driver/supplement_static_evidence.py
```

The extractors internally ran exact `git show`/`git grep` commands recorded in `mechanical-grep.txt`, plus sha256/stat verification. Additional commands were read-only `git diff/log/grep` inspections and Python artifact assembly. No product source was edited; no commit, push, PR, branch switch, cargo build, broad test suite, dependency install, or extra worktree occurred. No binaries, `node_modules`, payload caches, extraction trees, target directories, or large runtime state were copied into artifacts. Artifacts are small source excerpts, JSON, text logs/diffs, and validation scripts only.
