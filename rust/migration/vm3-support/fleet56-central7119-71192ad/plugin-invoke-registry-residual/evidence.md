# Fleet56 validation evidence — plugin invocation / registry residual

Lane: `plugin-invoke-registry-residual`  
Exact central candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Immediate baseline: fleet55 `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (evidence only, not assumed current proof)  
Artifact generated: `2026-11-29T13:24:09.623923Z`  
Status: **FAIL — 9 open defects**

## Scope and discipline

Validation/evidence only. No product source was edited, no commits/pushes/PRs were made, no parent checkout branch was switched, no cargo build/test/dependency installation was run, and no extra worktree was created. Static Rust reads used exact `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` / `git grep 71192adb8480ad4c6102f808a241edc620829e61` output, not mutable parent HEAD. Oracle comparison used `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

Relevant-file delta from fleet55 is limited to `rust/apps/web/src/backend.rs` and `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` (`relevant-candidate-diff.txt`). The transcript delta is QuestionReply copy behavior and does not alter command-row rendering; the backend delta is model/profile-settings composition and does not wire command attachment storage. The central candidate's post-fleet55 Plugins artwork/copy, Think-row, Models, preset-persistence, transcript-action, and system-prompt edits therefore do not repair the lane defects, except that this lane independently revalidated all runtime-visible command outcomes.

## Binary freshness and serialized runtime

Fresh manifest facts are copied in `build-manifest-copy.json` and `logs/binary-verification.json`:

- binary: `/tmp/dshcentralrel-target/release/dsh`
- manifest built_at: `2026-11-29T13:05:31.842708+00:00`
- manifest candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- expected/actual sha256: `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`
- size: `60550000`
- runtime source root `/Users/devin/dsh-central-baea`: exact candidate, clean
- launch time: `2026-11-29T13:10:07.707642Z`
- host ready time: `2026-11-29T13:10:10.629432Z`
- first catalog query: `2026-11-29T13:10:10.676070Z` → `2026-11-29T13:10:10.676441Z`
- `/goal` execute query: `2026-11-29T13:10:10.676893Z` → `2026-11-29T13:10:10.678834Z`
- attachment execute query: `2026-11-29T13:10:10.679231Z` → `2026-11-29T13:10:10.679679Z`
- after-execute catalog query: `2026-11-29T13:10:10.831951Z` → `2026-11-29T13:10:10.832398Z`
- shutdown return code: `0`

Runtime was serialized with `/tmp/dsh56-runtime-lock` by `run_when_locked.sh`; acquisition/release entries are in `lock.log`. The temporary isolated home used symlinks to the existing shared legacy payload plus a path-rewritten small marker; the whole lane temp tree was removed after measurement (`ls -ld /tmp/dsh56-plugin-invoke-registry-*` now reports no match). No GUI screenshot was captured: this lane used serialized desktop-host production HTTP probes for invocation/catalog behavior and exact static renderer comparison for chat-visible presentation.

## Runtime findings

### First `commands/list` after `session/create`

`session/create` returned HTTP 200 with `agentPreset: "standard"`. The immediate `commands/list` returned HTTP 200/result ok but only:

```json
["export", "feedback", "permission"]
```

The oracle Standard catalog is:

```json
["compact", "export", "feedback", "goal", "permission", "plan"]
```

Evidence: `commands-list-comparison.json`, `commands-list-response.json`, `runtime-evidence.jsonl`.

The exact candidate backend creates/flushed the persisted session header in `rust/apps/web/src/backend.rs:4484-4494` and returns at `4517-4520` without creating/resuming a live Agent. `commands/list` at `5685-5697` only reads the current live registry/preset scope. In contrast, oracle remote `packages/api/session-controller/src/index.ts:279-282` delegates session/create to `commands.create`; `packages/api/session-controller/src/commands.ts:136-142` awaits `agents.createSession`; `agent.ts:230-233` awaits the created Agent; `agent.ts:262-273` mounts the preset in composition setup; `agent.ts:437-451` passes that setup into `agents.create` before returning. This is **F56-PIR-D9**.

### `commands/execute` bare `/goal`

`commands/execute` returned HTTP 200/result ok, so the production route remains fixed. The command result was:

```json
{"kind": "error", "text": "The goal command is not valid for the current state. Run /goal to view available commands."}
```

Oracle bare `/goal` with no goal is success text `No goal is currently set.
USAGE` (`packages/goal/command-goal/src/index.ts:135-141`). The Rust mirror passes a synthesized plain identity object rather than the exact live Agent (`rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6475`), while oracle goal state rejects non-identical live agents (`packages/goal/goal/src/index.ts:471-475`). Runtime confirms **F56-PIR-D2**.

The execute path first calls `resolve_agent` (`rust/apps/web/src/backend.rs:2912`), which resumes/activates the session and binds the preset. After that execute and a 150 ms settle window, `commands/list` exactly equaled the oracle catalog:

```json
["compact", "export", "feedback", "goal", "permission", "plan"]
```

Evidence: `commands-list-after-execute-comparison.json`. This clarifies F55-PIR-D9 as a pre-activation/lazy-create defect rather than a persistent registry loss; it does **not** fix the first user-visible catalog mismatch.

### `commands/execute` `/goal` with image attachment

The image attachment probe returned HTTP 200/result ok but error text:

```text
/goal: attachments are unavailable because no attachment store is composed
```

Evidence: `commands-execute-attachment-response.json`. This confirms **F56-PIR-D7** at runtime. Exact candidate production grep for `set_attachment_store` / `register_file_receipt_resolver` under `rust/apps`, `rust/crates/boot`, and `rust/crates/bundle` exits 1; the opened attachment store at `rust/apps/web/src/backend.rs:2619` is passed to command-plane upload services, not installed into `CommandRuntime`.

## Fixed or clarified baseline items

- **F54-PIR-D1 fixed/retained:** production `commands/execute` exists, is cancellable, accepts attachments, and runtime probes return HTTP 200 rather than 404.
- **F54-PIR-D2 architecture fixed/retained:** desktop extracts the booted profile command runtime (`rust/apps/dsh/src/desktop.rs:198`) and backend consumes profile/injected command runtime (`rust/apps/web/src/backend.rs:2677`, `2759-2762`).
- **F55-PIR-D9 clarified, not fixed:** the catalog after execute-triggered activation is exact; the first post-create catalog remains oracle-incomplete for the lazy-create reason above.

## Open defects

1. **F56-PIR-D1 — blocker — plugin_manager authorization/approval adapter absent.** Exact grep confines `PluginManagerAuthorization` references to `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`; missing service returns `APPROVAL_UNAVAILABLE` before even read-only list actions. Oracle: `packages/boot/plugin-manager/src/tools.ts:105-112`. Fleet55/fleet45: residual.
2. **F56-PIR-D2 — blocker — mirrored command invocation loses exact live Agent identity.** Runtime-confirmed as above. Fleet55: residual.
3. **F56-PIR-D3 — major — chat-visible multiline command bodies lack oracle disclosure/visual semantics.** Live renderer `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1232-1284` always emits the body in a plain indented block; oracle-shaped `render_command_node_view` at `rust/crates/client/ui-chat/src/units/u126a/commands.rs:372` has no references beyond its definition. Fleet55: residual; post-fleet55 Think-row parity did not wire command rows.
4. **F56-PIR-D4 — major — Standard preset enables apply_patch unlike oracle.** Exact diff in `standard-patch-oracle.diff`: candidate line 30 `applyPatch: true`; oracle line 31 false. Fleet55: residual.
5. **F56-PIR-D5 — blocker — mirrored tool deferContext/concludeTurn effects are collected then discarded.** Worker returns `deferredContexts`/`concludesTurn` (`node_worker.rs:6385-6438`); native mirror returns only `outcome.value` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237`). Fleet55: residual.
6. **F56-PIR-D6 — major — mirrored tool registration drops options/function facets.** Capture omits `options.when`; mirror hard-codes presentation/project/finalize/concurrency/present facets `None` (`js_mirror.rs:296-313`). Fleet55: residual.
7. **F56-PIR-D7 — major — command attachment admission is unwired.** Runtime-confirmed as above. Fleet55: residual.
8. **F56-PIR-D8 — blocker — post-activation JS tool/command registrations never mirror.** Capture arrays serialize once at activation completion (`node_worker.rs:6310-6320`); exact grep finds no `tools/register`/`commands/register` live host call. Fleet55: residual.
9. **F56-PIR-D9 — major — first post-create command catalog omits preset-scoped compact/goal/plan because session/create is lazy.** Runtime evidence above. Fleet55: changed residual, mechanism clarified.

Full machine-readable details are in `defects.json`; pass/fail matrix is in `pass-fail-matrix.json`; static facts are in `static-analysis.json` and `supplemental-static-analysis.json`.

## Exact commands and artifact inventory

Canonical exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`. The runtime driver was serialized by:

```sh
/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/plugin-invoke-registry-residual/run_when_locked.sh
```

Artifacts are small JSON/text/log excerpts only. No binaries, payload caches, node_modules, target directories, or extraction trees were copied here. `host.stderr.log` is bounded by the driver copy cap and contains runtime boot diagnostics; no payload bytes or large runtime state are present.
