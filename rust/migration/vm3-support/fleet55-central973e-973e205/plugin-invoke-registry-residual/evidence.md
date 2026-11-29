# Fleet55 validation evidence — plugin invocation / registry residual

Lane: `plugin-invoke-registry-residual`  
Exact central candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Artifact generated: `2026-11-29T12:40:28.182508+00:00`  
Status: **FAIL — 9 open defects**

## Scope and discipline

Validation/evidence only. No product source was edited, no commits/pushes/PRs were made, no parent checkout branch was switched, no cargo build/test/dependency installation was run, and no extra worktree was created. Static Rust reads used exact `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` output, not mutable parent HEAD. Oracle comparisons used `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

The previous-candidate fleet54 lane was used only as a baseline to classify fixed/residual/changed behavior; conclusions below were rechecked against the exact candidate.

## Binary freshness and serialized runtime

Fresh manifest facts copied in `build-manifest-copy.json` and verified in `probe1-runtime-summary.json`:

- binary: `/tmp/dshcentralrel-target/release/dsh`
- manifest built_at: `2026-11-29T12:16:25.255056+00:00`
- manifest candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- expected/actual sha256: `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`
- size: `60532864`
- runtime source root `/Users/devin/dsh-central-baea`: exact candidate and clean
- launch time: `2026-11-29T12:32:03.778787Z`
- host ready time: `2026-11-29T12:32:07.024302Z`
- first catalog query: `2026-11-29T12:32:07.030857Z` → `2026-11-29T12:32:07.031238Z`
- `/goal` execute query: `2026-11-29T12:32:07.031726Z` → `2026-11-29T12:32:07.033457Z`
- attachment execute query: `2026-11-29T12:32:07.033883Z` → `2026-11-29T12:32:07.034311Z`
- shutdown return code: `0`

Runtime was serialized with `/tmp/dsh55-runtime-lock` by `run_when_locked.sh`; owner/pid/acquisition entries are in `lock.log`. The first attempt failed environmentally because the shared payload completion marker pointed to a deleted prior-lane payload. The driver was corrected to use a lane-private temporary home seeded from the existing shared payload, and the successful exact-candidate probe is preserved under `runtime-probe-1/` with key copied summaries prefixed `probe1-`. Lane temporary runtime directories were removed; `ls -d /tmp/dsh55-plugin-invoke-registry-*` currently reports none.

No GUI screenshot was captured: the lane used serialized desktop-host HTTP probes for exact invocation/catalog behavior, while the chat-visible conclusion is exact static renderer/oracle comparison. A planned second settle/re-list runtime probe was terminated before it acquired the lock because another lane retained it; this affects only classification of the catalog gap as persistent versus activation-race, not the existence of the first-read mismatch.

## Runtime findings (exact candidate)

### `commands/list`

Production `commands/list` returned HTTP 200/result ok, so the endpoint and booted-registry path are live. The catalog was nevertheless oracle-incomplete:

- actual names: `['export', 'feedback', 'permission']`
- expected oracle names: `['compact', 'export', 'feedback', 'goal', 'permission', 'plan']`
- exact oracle catalog equal: `False`

Evidence: `probe1-commands-list-comparison.json`, `runtime-probe-1/commands-list-response.json`.

This is **F55-PIR-D9**. The missing rows are exactly the preset-scoped Standard commands: `compact`, `goal`, and `plan`. The immediate following `/goal` execution reached a goal command handler, so the gap is not simply total absence of registration. It may be activation timing or scoped catalog projection; either way, the first production catalog read after `session/create` does not mirror the oracle composition.

### `commands/execute` bare `/goal`

Production `commands/execute` returned HTTP 200/result ok, confirming F54-PIR-D1's missing route is fixed. However the command result was:

```json
{"commandId": "cmd-12febf24-1", "result": {"kind": "error", "text": "The goal command is not valid for the current state. Run /goal to view available commands."}}
```

Oracle behavior for bare `/goal` with no goal is success text `No goal is currently set.
USAGE` (`packages/goal/command-goal/src/index.ts:135-141`). The Rust mirror passes a synthesized plain identity object rather than the exact live Agent (`rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99`; `rust/crates/cordis/src/js_bridge/node_worker.rs:6449-6475`). The oracle goal registry rejects non-live/non-identical agents (`packages/goal/goal/src/index.ts:471-475`). The runtime result is therefore direct user-visible confirmation of **F55-PIR-D2** even though the wire hides the underlying `GOAL_AGENT_NOT_LIVE` code behind the command's generic invalid-state error.

### `commands/execute` `/goal` with image attachment

The attachment probe returned HTTP 200/result ok but error text:

```text
/goal: attachments are unavailable because no attachment store is composed
```

Evidence: `probe1-commands-execute-attachment-response.json`. This confirms **F55-PIR-D7** at runtime. Exact candidate construction still has `attachment_store: None` and the no-store branch in `rust/crates/interaction/commands/src/units/u007c/runtime.rs`; no production desktop/web composition wires the store or file-receipt resolver.

## Fixed or improved fleet54 defects

- **F54-PIR-D1 fixed:** `commands/execute` production endpoint exists, is cancellable, accepts `agentId`, `line`, and `submittedAttachments`, and runtime probes return HTTP 200 rather than 404. Candidate refs: `rust/apps/web/src/backend.rs:2896-2939` and `5682-5705`.
- **F54-PIR-D2 architecture fixed:** desktop extracts the booted profile command runtime (`rust/apps/dsh/src/desktop.rs:197-199`) and backend consumes profile/injected command runtime (`rust/apps/web/src/backend.rs:2668`, `2750-2753`). The user-visible catalog outcome remains incomplete as F55-PIR-D9, so the old defect is architecturally fixed but its visible symptom is changed rather than clean.
- Tool registration mirroring into the production registry remains implemented and is not regressed statically.

## Open defect inventory

1. **F55-PIR-D1 — blocker — plugin_manager authorization/approval adapter absent.** Exact grep confines `PluginManagerAuthorization` implementation references to `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`; missing service returns authorization unavailable before even read-only list actions. Oracle: `packages/boot/plugin-manager/src/tools.ts:105-112` resolves sandboxPolicy/approval. Fleet54 overlap: residual F54-PIR-D3 / fleet45 PIR-D4.
2. **F55-PIR-D2 — critical — mirrored command invocation loses exact live Agent identity.** Runtime-confirmed as above. Fleet54 overlap: residual, now unmasked.
3. **F55-PIR-D3 — major — chat-visible multiline command bodies lack oracle disclosure/visual semantics.** Live renderer `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1227-1279` always emits body text in a plain indented block; oracle-shaped `render_command_node_view` at `rust/crates/client/ui-chat/src/units/u126a/commands.rs:372` is unreferenced. Oracle refs: `packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx`, `CommandStatusRow.tsx`, `DisclosureRow.tsx`. Fleet54 overlap: residual.
4. **F55-PIR-D4 — major — Standard preset enables apply_patch unlike oracle.** Exact diff in `standard-patch-oracle.diff`: candidate `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:30` `applyPatch: true`; oracle line 31 false. Fleet54 overlap: residual.
5. **F55-PIR-D5 — critical — mirrored tool deferContext/concludeTurn effects are collected then discarded.** Worker returns `deferredContexts`/`concludesTurn` (`node_worker.rs:6385-6438`); native mirror returns only `outcome.value` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:223-237`). Fleet54 overlap: residual.
6. **F55-PIR-D6 — major — mirrored tool registration drops options/function facets.** Capture omits `options.when`; mirror hard-codes presentation/project/finalize/concurrency/present facets `None` (`js_mirror.rs:296-313`). Fleet54 overlap: residual.
7. **F55-PIR-D7 — major — command attachment admission is unwired.** Runtime-confirmed as above. Fleet54 overlap: newly unmasked downstream gap.
8. **F55-PIR-D8 — critical — post-activation JS tool/command registrations never mirror.** Worker copies capture arrays once at activation completion (`node_worker.rs:6319-6320`); registrations after that point remain JS-local. Fleet54 overlap: newly identified.
9. **F55-PIR-D9 — major — first runtime command catalog omits preset-scoped compact/goal/plan.** Runtime evidence above. Fleet54 overlap: changed residual manifestation of the old empty-catalog problem, not the same detached-registry mechanism.

Full machine-readable details are in `defects.json`; pass/fail matrix is in `pass-fail-matrix.json`; resolved baseline items are in `resolved-fleet54-defects.json`.

## Exact commands

Canonical exact commands are recorded in `COMMANDS_AND_TIMESTAMPS.txt`. Additional runtime driver invocation was serialized by:

```sh
/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/plugin-invoke-registry-residual/run_when_locked.sh
```

The driver executed exact binary `/tmp/dshcentralrel-target/release/dsh desktop-host --headless --no-open` with a lane-private temporary `DSH_HOME`; requests and timestamps are in `runtime-probe-1/runtime-evidence.jsonl`.

## Artifact inventory note

Artifacts are small JSON/text/log excerpts only. No binaries, payload caches, node_modules, target directories, or extraction trees were copied here. GUI screenshot absent for the reason stated above; no binary bytes or large runtime state are present.
