# Fleet58 validation evidence — plugin invocation / registry residual

Lane: `plugin-invoke-registry-residual`  
Exact central candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Immediate baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f` (evidence only, not assumed current proof)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean)  
Artifact finalized: `2026-11-29T14:43:00.049807Z`  
Status: **FAIL — 9 open defects** (exact-static validation; fresh-runtime probe blocked by mandated serialization lock contention)

## Scope and discipline

Validation/evidence only. No product source was edited, no commits/pushes/PRs were made, no parent checkout branch was switched, no cargo build/test/dependency installation was run, and no extra worktree was created. Static Rust reads used exact `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` / exact `git grep 725e33f29b3c3e336fa9aade145c7de68d95701b` output, not mutable parent HEAD. Oracle comparison used the oracle checkout recorded above.

## Binary freshness and runtime serialization

`/Users/devin/dsh-fleet58-runtime/build-manifest.json` is exact for candidate `725e33f29b3c3e336fa9aade145c7de68d95701b` and was copied to `build-manifest-copy.json`. Verification in `logs/binary-verification.json` and `static-analysis.json`:

- manifest built_at: `2026-11-29T14:26:27.184922+00:00`
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, expected match `true`, size `62089632`, manifest mtime `2026-11-29T14:26:26.971022+00:00`
- `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, expected match `true`, size `60798768`, manifest mtime `2026-11-29T14:26:27.045220+00:00`
- runtime source root `/Users/devin/dsh-central-baea` was separately observed at exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b` and clean before the serialized attempt.

The lane started `run_when_locked.sh` at `2026-11-29T14:30:45Z`. It attempted `mkdir /tmp/dsh58-runtime-lock` 2,279 times over 480 seconds and never acquired the lock; sampled concurrent owners are in `runtime-lock-attempts.json`. The wrapper timed out at `2026-11-29T14:38:45Z`. **No `dsh`, `dsh-gpui`, or app process was launched**, no runtime measurement was taken, no GUI was driven, and no screenshot exists. Launch time and screenshot time are therefore absent by design. This runtime limitation does not weaken the exact-static defects: several relevant files/snippets are byte-identical to fleet57, and the changed tool worker/mirror files were re-read at the exact candidate rather than inheriting fleet57 conclusions.

## Mechanical candidate-vs-fleet57 comparison

Byte-identical lane-relevant files:
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs`
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`
- `rust/crates/client/ui-chat/src/units/u126a/commands.rs`
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml`
- `rust/apps/dsh/src/desktop.rs`
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs`
- `rust/apps/dsh-gpui/src/remote.rs`

Changed lane-relevant files:
- `rust/crates/cordis/src/js_bridge/node_worker.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
- `rust/apps/web/src/backend.rs`
- `rust/apps/web/src/command_plane.rs`
- `rust/apps/dsh-gpui/src/main.rs`

Snippet-level revalidation in `candidate-vs-fleet57-file-hashes.json` is decisive for the enclosing changed files:

- `worker_handle_invoke_command` byte-identical: `True` → D2 mechanism unchanged.
- `worker_activation_result_capture_copy` byte-identical: `True` → D8 one-shot capture mechanism unchanged.
- `backend_session_create` byte-identical: `True` → D9 lazy-create mechanism unchanged even though backend.rs changed elsewhere.
- `transcript_render_command_status_row` byte-identical: `True` → D3 chat-visible renderer unchanged.
- `worker_tool_capture_registration` changed → presentationMeta capture added, but `options.when` is still absent and most facets are not captured.
- `tool_mirror_execute_outcome` changed → typed sandbox rejection/presentation metadata work added, but the success path still returns only `outcome.value` and drops deferred/conclusion effects.

`relevant-candidate-diff.txt` preserves the exact fleet57→candidate diff for all lane-relevant files. The post-fleet57 changes include live model session composition, permission/workspace work, worker auth/readiness/metadata/typed sandbox rejection, and transcript streaming updates. They do not close the command live-Agent authority, command attachment wiring, post-activation mirroring, lazy first catalog, apply_patch composition, or command-row disclosure gaps.

## Open defects at exact candidate

1. **F58-PIR-D1 — blocker — plugin_manager authorization/approval adapter is absent** (residual F57-PIR-D1; rust/crates/boot/plugin-manager/src/units/u094c/tools.rs is byte-identical to fleet57; residual fleet45 PIR-D4, still unmasked).
2. **F58-PIR-D2 — blocker — mirrored command invocation passes a plain identity object instead of the exact live Agent** (residual F57-PIR-D2; command mirror file is byte-identical and worker handleInvokeCommand snippet is byte-identical; changed fleet45 PIR-D1; mirror exists but invocation authority remains incompatible).
3. **F58-PIR-D3 — major — chat-visible multiline command bodies remain expanded without oracle disclosure/visual semantics** (residual F57-PIR-D3; render_command_status_row snippet is byte-identical even though transcript.rs changed elsewhere; residual fleet45 PIR-D5).
4. **F58-PIR-D4 — major — Standard preset enables apply_patch unlike the oracle composition** (residual F57-PIR-D4; standard.patch.yml is byte-identical to fleet57; new oracle-composition drift introduced after fleet45 and still present).
5. **F58-PIR-D5 — blocker — mirrored tool deferContext/concludeTurn effects are collected then discarded** (residual F57-PIR-D5; enclosing files changed for metadata/sandbox work but the effect-drop path remains; newly identified in fleet53; still present).
6. **F58-PIR-D6 — major — mirrored tool registration still drops options.when and most function facets required for scheduling, post-processing, and chat cards** (residual F57-PIR-D6 but narrowed: output.presentationMeta capture/projection is now implemented; newly identified in fleet53; still present).
7. **F58-PIR-D7 — major — command attachment admission is not connected to the production attachment store or file receipt resolver** (residual F57-PIR-D7; command runtime file is byte-identical and production wiring grep remains empty; newly unmasked in the fleet56 wave; still present).
8. **F58-PIR-D8 — blocker — post-activation tool/command registrations remain local to the JS worker and never mirror into the native registries** (residual F57-PIR-D8; activation result capture-copy snippet is byte-identical and live registration grep remains empty; newly identified in fleet56 wave; still present).
9. **F58-PIR-D9 — major — session/create does not activate/mount the live Agent preset before returning, so the first command catalog omits compact, goal, and plan** (residual F57-PIR-D9; backend.rs changed for model/permission/workspace work but the lazy-create mechanism remains exact; new/changed at fleet56 exact candidate; mechanism clarified at fleet56).

Machine-readable details, exact reproduction steps, candidate refs, oracle refs, and evidence paths are in `defects.json`; the pass/fail matrix is in `pass-fail-matrix.json`.

## Important fixed/changed sub-surfaces verified at 725e33f2

Not every fleet57 observation remained unchanged:

1. **presentationMeta mirroring is now present (partial narrowing of old D6).** Worker capture records `hasPresentationMeta` at `rust/crates/cordis/src/js_bridge/node_worker.rs:3198`; bridge invocation handles `presentationMeta` at `node_worker.rs:6528-6529`; native mirror projects it at `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-328`. This is a genuine post-fleet57 improvement.
2. **typed sandbox rejection propagation is now present.** Worker catches `SandboxEscalationError` into `sandboxRejection` (`node_worker.rs:6597-6600`) and the mirror maps it to `SANDBOX_ESCALATION_REJECTED` (`js_mirror.rs:273-276`).
3. **Production command endpoint/catalog composition passes static inspection.** `commands/execute` is registered cancellably at `rust/apps/web/src/backend.rs:5828-5848`; the desktop/backend command runtime comes from the booted profile (`backend.rs:2704,2787`, `desktop.rs:203`).
4. **pluginManager UI remote namespace remains exact.** Fifteen Rust methods match the oracle `@Remote` order exactly (`static-analysis.json`).

These improvements do not close the nine defects above.

## Exact evidence index

- `defects.json` — nine detailed defects with reproduction and classification.
- `pass-fail-matrix.json` — 18 lane surfaces with pass/fail/partial-static outcomes.
- `static-analysis.json` / `supplemental-static-analysis.json` — exact static facts and line refs.
- `mechanical-grep.txt` — exact `git grep` commands and output at the candidate commit.
- `candidate-vs-fleet57-file-hashes.json` — byte/snippet equality proof against fleet57.
- `relevant-candidate-diff.txt` — exact fleet57→candidate lane diff.
- `excerpts/` — small exact candidate and oracle source excerpts with line numbers.
- `standard-patch-oracle.diff` — mechanical apply_patch drift.
- `logs/binary-verification.json` — manifest hash/mtime verification.
- `runtime-lock-attempts.json` and `runtime-lock-outcome.json` — serialization evidence; no runtime process launched.
- `COMMANDS_AND_TIMESTAMPS.txt` — canonical command/timestamp log.

Artifacts are small JSON/text/log excerpts only. No binaries, payload caches, node_modules, target directories, extraction trees, or large runtime state were copied here. Temporary runtime state was not created because the serialized lock was never acquired; the accidental `/tmp/f57-bm-copy-not-needed` scratch file was removed immediately.
