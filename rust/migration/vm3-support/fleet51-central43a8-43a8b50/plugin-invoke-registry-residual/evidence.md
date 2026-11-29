# plugin-invoke-registry-residual evidence

Candidate under validation: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` direct central `gpui-rust-rewrite`. Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Every candidate excerpt and grep was produced with `git show`/`git grep` at the exact commit; the parent checkout was not switched and no product source was edited, built, committed, pushed, or deleted.

Generated: `2026-11-29T09:35:02.189092Z`. Machine verdict: `result.json`. Matrix: `pass-fail-matrix.json`. Mechanical facts: `static-analysis.json`.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names the exact candidate and was built at `2026-11-29T09:24:01.185045+00:00`. Verification at `2026-11-29T09:31:41.100070Z` found both hashes and sizes correct:

- `dsh`: sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, match `True`, mtime `2026-11-29T09:24:01.009701Z`
- `dsh-gpui`: sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, match `True`, mtime `2026-11-29T09:24:01.073174Z`

No dsh/dsh-gpui process was launched. A single atomic mkdir probe of `/tmp/dsh51-runtime-lock` at `2026-11-29T09:32:43.493834Z` failed because the lock was owned by `lane=stop-click-cancel-residual`. Launch time and screenshot time are therefore empty. This is not a runtime pass/fail claim: the seven defects are exact negative-composition or live-wiring facts that are statically decisive regardless of UI timing.

## Mechanical matrix

| Surface | Result | Classification |
|---|---:|---|
| `commands/list` endpoint existence | pass | still fixed as an endpoint, but content fails |
| effective command catalog contents | **fail** | residual PIR-D1 plus first-party regression |
| first-party command catalog composition | **fail** | new PIR-N1 |
| `commands/execute` endpoint / direct invocation | **fail** | new PIR-N2 |
| plugin `ctx.tools.register` production model visibility | **fail** | residual PIR-D2 |
| `plugin_manager` active model registry | **fail** | residual PIR-D3 |
| `plugin_manager` authorization adapter | **fail** | residual PIR-D4 |
| `pluginManager/*` UI Remote namespace | pass | all 15 methods exact-order equal |
| command running/ok/error state fold | partial pass | state mapping correct |
| multiline command disclosure/visual parity | **fail** | residual PIR-D5 |

## Counted defects

### PIR-D1 — residual: plugin command registrations mirror into the wrong registry (blocker)

The wave-era command mirror now exists: `node_worker` captures `ctx.commands.register`; `JsBridgePlugin` mirrors captures at `js_bridge/mod.rs:1475-1484`; `CommandsPlugin` publishes `JS_COMMAND_MIRROR_SERVICE_KEY` at `factories.rs:982-1000`; `CommandRuntimeMirror` registers metadata and invokes the JS callback. That partial mechanism is real progress over fleet45.

Production remains disconnected. `desktop.rs:168-193` extracts LLM/default-model/presets/permission/pluginManager but no commands service. `BrowserBackendOptions` (`backend.rs:1776-1785`) has no command-runtime injection field. `desktop_remote.rs:760-770` uses default backend options. `BrowserBackend` constructs a fresh empty `CommandRuntime` at `backend.rs:2546`; mechanical grep finds no host registration call. `commands/list` at `backend.rs:5082-5090` reads that empty registry. Therefore oracle behavior at `packages/interaction/commands/src/index.ts:285-320` is not reproduced for either installed plugins or the first-party legacy admissions.

### PIR-N1 — new: first-party command catalog is empty (blocker)

The oracle catalog rows parsed mechanically are compact, export, feedback, goal, permission, and plan with exact metadata (`static-analysis.json.command_registry_facts.oracle_catalog_rows`). `rust/apps/web/src/command_handlers.rs` is deleted relative to fleet48, and no replacement registration reaches the backend command runtime. `candidate_production_host_catalog_rows_statically_reachable` is `[]`. GPUI suppresses the slash menu when loaded commands are empty (`candidate_gpui_command_invocation.txt`), so this is user-visible even before invocation.

### PIR-N2 — new: `commands/execute` is absent while GPUI posts to it (blocker)

`remote.rs:350` sets endpoint `commands/execute` and lines 351-360 post the oracle-shaped arguments. Exact grep over `rust/apps/web/src` and `rust/apps/dsh/src` finds zero `commands/execute` occurrences. The native runtime has `execute` at `u007c/runtime.rs:738-750`, but no production route composes it. The candidate contract document explicitly marks the endpoint “not composed” at line 35. Oracle exposes it as `@Remote execute` at `packages/interaction/commands/src/index.ts:360-366`.

### PIR-D2 — residual: plugin tools do not reach the production model registry (blocker)

Profile boot now mirrors legacy tool captures into the booted profile's `ToolRegistry` (`factories.rs:955-977`), but model turns do not use that registry. `BrowserBackend` creates a fresh registry at `backend.rs:2469`, registers bash at 2470, activates only explicit `legacy_tools` at 2471-2475, and passes this fresh registry to `TurnCompositionServices` at 2496-2499. Desktop default options leave `legacy_tools: None` and no tools service is extracted. Oracle shared registration is `packages/core/tools/src/index.ts:128-150`.

### PIR-D3 — residual: `plugin_manager` absent from active model registry (blocker)

`runtime_boot.rs:1053-1055` registers `PluginManagerToolNativeFactory` in the booted profile, an implementation change. Exact grep over the active web backend/session-controller/core-tools composition still returns zero `PluginManagerTool`/`tool-plugin-manager`/`plugin_manager_tool_definition` hits. Since the active registry is the fresh backend registry above, the model cannot see or invoke `plugin_manager` despite the oracle standard preset entry at `standard.patch.yml:135`.

### PIR-D4 — residual: `plugin_manager` authorization adapter missing (blocker)

`PluginManagerAuthorization` occurs only in `u094c/tools.rs` as trait, wrapper, key, and consumption. No provider implementation exists in Rust. `PluginManagerToolPlugin` reads the optional service at `tools.rs:513-516`; execution returns `APPROVAL_UNAVAILABLE` at `tools.rs:445-448` whenever it is absent. The oracle resolves sandbox policy and calls `approveEscalation` before actions (`packages/boot/plugin-manager/src/tools.ts:90-164`). PIR-D3 masks this in the production model registry, but the booted path is still nonfunctional.

### PIR-D5 — residual: live command rows are always expanded and non-collapsible (major)

The state fold is correct: absent outcome maps to running, success to ok, failure to error, and multiline text is carried as body (`transcript.rs:337-390`). Visual parity is not. The oracle collapses multiline body behind `DisclosureRow` (`CommandStatusRow.tsx:24-57`). Candidate `u126a render_command_node_view` has only its declaration as a grep hit. Live GPUI uses `u115a render_row_with_interactions` (`main.rs` excerpt), and `render_command_status_row` appends body unconditionally at `transcript.rs:1189-1197` without expanded state, chevron, command icon, disclosure interaction, or shimmer. PIR-N2 masks creation of new rows but persisted/replayed rows still render incorrectly.

## Passing surfaces

1. `commands/list` endpoint registration exists (`backend.rs:5082`) and desktop route inventory derivation remains present (`desktop_remote.rs:806-821`). This is endpoint existence only; the effective catalog fails.
2. All 15 `pluginManager` Remote methods match oracle names in exact order (`static-analysis.json.plugin_manager_remote_method_comparison.exact_order_equal=true`).
3. The underlying chat projection maps command outcomes to running/ok/error correctly.
4. Command and tool JS mirror infrastructure now exists in the booted profile; the defect is production composition/sharing, not absence of the low-level capture mechanism.

## Artifact index

- `result.json` — machine-readable verdict, defects, overlap classification, runtime status.
- `pass-fail-matrix.json` — surface matrix.
- `static-analysis.json` — parsed facts and exact booleans/line numbers.
- `mechanical-grep.txt` — exact grep commands, exit statuses, output.
- `excerpts/` — small exact-candidate and oracle source excerpts with line numbers.
- `logs/binary-verification.json` — manifest/hash/mtime evidence.
- `logs/runtime-lock-attempt.json` — serialization probe evidence.
- `logs/exact-commands.txt` — extractor command templates.
- `fleet48-to-candidate-relevant-files.txt` — scoped change control; includes deletion of `rust/apps/web/src/command_handlers.rs`.
- `driver/generate_static_evidence.py` — validation-only extractor used here.
