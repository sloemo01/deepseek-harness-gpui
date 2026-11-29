# Fleet60 validation evidence — plugin invocation / registry residual

Lane: `plugin-invoke-registry-residual`  
Exact central candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Immediate prior evidence: fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` (evidence only, not assumed current proof)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean  
Artifact finalized: `2026-11-29T15:26:22.699857Z` (runtime host had already exited at `2026-11-29T15:22:25.878705Z`)  
Status: **FAIL — 9 open defects** (three confirmed by fresh exact-binary runtime evidence; all nine confirmed against exact candidate source and oracle)

## Scope and discipline

Validation/evidence only. No product source was edited, no commit/push/PR was made, no parent checkout branch was switched, no cargo build/test/dependency installation was run, and no extra worktree was created. Static Rust reads used exact `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>` and exact `git grep d6e23593aa48c69ef4e823a842eaddb61d2ad200` output, not mutable parent HEAD. Oracle comparison used the clean oracle checkout recorded above.

## Binary freshness, launch, serialization, and cleanup

`/Users/devin/dsh-fleet60-runtime/build-manifest.json` is exact for candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200` and was copied to `build-manifest-copy.json`. Verification is in `logs/binary-verification.json`, `static-analysis.json`, and the first record of `runtime-evidence.jsonl`:

- manifest built_at: `2026-11-29T15:20:18.665153+00:00`
- `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size `62089168`, manifest mtime `2026-11-29T15:20:18.515532+00:00`; actual sha256/size matched exactly
- `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size `60899936`, manifest mtime `2026-11-29T15:20:18.576134+00:00`; actual sha256/size matched exactly during static verification
- runtime source root `/Users/devin/dsh-central-baea` was exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200` and clean before launch

The lane acquired `/tmp/dsh60-runtime-lock` before any process launch and the runtime driver rewrote `owner` with its lane/pid. No unserialized process was launched. The production desktop-host launch was:

```text
2026-11-29T15:22:11.635131Z
/Users/devin/dsh-fleet60-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh60-plugin-invoke-registry-ff7eikcf/project
pid 16892, cwd /tmp/dsh60-plugin-invoke-registry-ff7eikcf/workspace, private DSH_HOME under the same temp root
```

Ready at `2026-11-29T15:22:25.596036Z`; production shutdown returned `0` at `2026-11-29T15:22:25.878705Z`. The lane removed its lock at `2026-11-29T15:22:36Z` after process-tree cleanup. The temp root was removed; `ls -d /tmp/dsh60-plugin-invoke-registry-*` later printed no lane temp directories. No GUI screenshot was taken because this lane's runtime probe was the production desktop-host command plane rather than GUI rendering; screenshot time is therefore absent. Runtime command-plane timestamps are exact in `runtime-evidence.jsonl`.

## Fresh runtime results

1. `session/create` at `2026-11-29T15:22:25.596112Z` returned HTTP 200 and `agentPreset: standard`.
2. Immediate `commands/list` at `2026-11-29T15:22:25.604740Z` returned HTTP 200/`result.ok=true` but only `export`, `feedback`, and `permission`. It omitted `compact`, `goal`, and `plan`; exact oracle catalog equality was `false` (`commands-list-comparison.json`).
3. `commands/execute` bare `/goal` at `2026-11-29T15:22:25.605663Z` returned HTTP 200/`result.ok=true` with command result `kind=error`, text `The goal command is not valid for the current state. Run /goal to view available commands.` (`commands-execute-response.json`). In the oracle, bare `/goal` with no current goal follows the success path `No goal is currently set.`; the displayed error is the `GoalError` surface, and the goal service explicitly enforces exact live-agent identity (`packages/goal/goal/src/index.ts:471-475`). This is runtime corroboration of the mirrored-command live-Agent authority defect.
4. `commands/execute` `/goal runtime attachment probe` with a valid 1x1 PNG at `2026-11-29T15:22:25.608268Z` returned HTTP 200/`result.ok=true` with command result `kind=error`, text `/goal: attachments are unavailable because no attachment store is composed` (`commands-execute-attachment-response.json`).
5. After execution, `commands/list` at `2026-11-29T15:22:25.762382Z` exactly equaled the six-command oracle catalog: `compact`, `export`, `feedback`, `goal`, `permission`, `plan` (`commands-list-after-execute-comparison.json`). This before/after asymmetry is direct runtime confirmation of lazy live-Agent activation/preset mounting.

## Mechanical candidate-vs-fleet58 comparison

`candidate-vs-fleet58-file-hashes.json` records exact byte hashes of lane-relevant files and stable snippets. `relevant-candidate-diff.txt` preserves the focused fleet58→candidate diff.

Byte-identical lane-relevant files include:

- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs`
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
- `rust/crates/client/ui-chat/src/units/u126a/commands.rs`
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml`
- `rust/apps/web/src/command_plane.rs`
- `rust/apps/dsh/src/desktop.rs`
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs`
- `rust/apps/dsh-gpui/src/remote.rs`

Changed enclosing files do **not** close the defects:

- `node_worker.rs` changed for the post-fleet58 permission/runtime-context pre-step plane, but `worker_handle_invoke_command`, `worker_tool_capture_registration`, `worker_activation_result_capture_copy`, and `tool_mirror_execute_outcome` snippets are byte-identical to fleet58.
- `backend.rs` changed only in settings-test data in the focused lane diff; `backend_session_create` is byte-identical to fleet58.
- `dsh-gpui/src/main.rs` changed for other UI surfaces, but the live command row still goes through `render_row_with_interactions` at exact line `20444`, and the underlying `u115a/transcript.rs` renderer is byte-identical.
- `runtime_boot.rs`/`dsh-web.rs` line movement/additions concern other composition surfaces; plugin-manager tool registration remains present but no authorization provider appears.

## Open defects at exact candidate

Machine-readable details, exact reproduction steps, candidate refs, oracle refs, runtime evidence, and fleet45/fleet58 overlap classification are in `defects.json`. Summary:

1. **F60-PIR-D1 — blocker — plugin_manager authorization/approval adapter is absent** (residual fleet58/fleet45 overlap). Exact grep confines `PluginManagerAuthorization` to `tools.rs`; registration exists, but no production implementation does.
2. **F60-PIR-D2 — blocker — mirrored command invocation passes a plain identity object instead of the exact live Agent** (residual fleet58; changed fleet45 overlap). Static mechanism is byte-identical; fresh bare `/goal` runtime probe returns the oracle `GoalError` surface rather than bare-show success.
3. **F60-PIR-D3 — major — chat-visible multiline command bodies remain expanded without oracle disclosure/visual semantics** (residual fleet58/fleet45 overlap). The oracle-shaped u126a renderer exists only as its own definition; live u115a always appends the body with no disclosure/icon/shimmer parity.
4. **F60-PIR-D4 — major — Standard preset enables apply_patch unlike the oracle composition** (residual fleet58; post-fleet45 oracle-composition drift). Candidate `standard.patch.yml` has `applyPatch: true`; oracle has `applyPatch: false`.
5. **F60-PIR-D5 — blocker — mirrored tool deferContext/concludeTurn effects are collected then discarded** (residual fleet58). Worker returns both fields; `js_mirror.rs:273-278` returns only `outcome.value`.
6. **F60-PIR-D6 — major — mirrored tool registration still drops `options.when` and most function facets required for scheduling, post-processing, and chat cards** (residual but narrowed fleet58). `presentationMeta` remains mirrored, but capture omits registration `when` and native definition hard-codes project/finalize/concurrency/present facets `None`.
7. **F60-PIR-D7 — major — command attachment admission is not connected to the production attachment store or file receipt resolver** (residual fleet58). Exact production grep exits 1; fresh runtime probe returns the no-store error.
8. **F60-PIR-D8 — blocker — post-activation tool/command registrations remain local to the JS worker and never mirror into native registries** (residual fleet58). Captures serialize once at activation completion; exact grep finds no `tools/register`/`commands/register` hostServiceCall, unlike the web-route live post-commit path.
9. **F60-PIR-D9 — major — session/create does not activate/mount the live Agent preset before returning, so the first command catalog omits compact, goal, and plan** (residual fleet58). Fresh runtime evidence directly shows the first catalog incomplete and the post-execute catalog exact.

## Pass/fail matrix and fixed/narrowed sub-surfaces

`pass-fail-matrix.json` contains 18 lane surfaces. Passing/retained surfaces include production command endpoint registration, booted-profile registry extraction, mirrored-tool live-Agent projection, `presentationMeta` projection, typed sandbox rejection propagation, plugin-manager model-tool registration, and exact pluginManager UI remote method ordering. These passes do not close the nine residual defects.

## Exact evidence index

- `defects.json` — nine detailed defects with reproduction and classification.
- `pass-fail-matrix.json` — 18 lane surfaces with pass/fail/partial outcomes.
- `static-analysis.json` / `supplemental-static-analysis.json` — exact static facts and line refs.
- `mechanical-grep.txt` — exact `git grep` commands and output at the candidate commit.
- `candidate-vs-fleet58-file-hashes.json` — byte/snippet equality proof against fleet58.
- `relevant-candidate-diff.txt` — focused fleet58→candidate lane diff.
- `runtime-summary.json`, `runtime-evidence.jsonl`, `session-create-response.json`, `commands-list-*.json`, `commands-execute-*.json` — fresh exact-binary runtime evidence.
- `excerpts/` — small exact candidate and oracle source excerpts with line numbers.
- `standard-patch-oracle.diff` — mechanical apply_patch drift.
- `logs/binary-verification.json` and `build-manifest-copy.json` — binary freshness evidence.
- `runtime-lock-outcome.json` — serialization ownership/release evidence.
- `COMMANDS_AND_TIMESTAMPS.txt` — canonical command/timestamp log.

Artifacts are small JSON/text/log excerpts only (about 456 KB). No binaries, payload caches, node_modules, target directories, extraction trees, or large runtime state were copied here.
