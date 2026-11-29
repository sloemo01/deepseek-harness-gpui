# Fleet57 validation evidence — plugin invocation / registry residual

Lane: `plugin-invoke-registry-residual`  
Exact central candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate baseline: fleet56 `71192adb8480ad4c6102f808a241edc620829e61` (evidence only, not assumed current proof)  
Artifact generated: `2026-11-29T13:54:01.702073Z`  
Status: **FAIL — 9 open defects** (static-exact; runtime probe serialized but lock-contended at this writing)

## Scope and discipline

Validation/evidence only. No product source was edited, no commits/pushes/PRs were made, no parent checkout branch was switched, no cargo build/test/dependency installation was run, and no extra worktree was created. Static Rust reads used exact `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` / exact `git grep 4265dcaee0524760e053106a80a1dab890e3831f` output, not mutable parent HEAD. Oracle comparison used `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Binary freshness

`/Users/devin/dsh-fleet57-runtime/build-manifest.json` is exact for candidate `4265dcaee0524760e053106a80a1dab890e3831f` and was copied to `build-manifest-copy.json`. Verification in `logs/binary-verification.json`:

- manifest built_at: `2026-11-29T13:44:49.602918+00:00`
- `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, expected match `True`, size `60634464`
- `dsh-gpui` sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, expected match `True`, size `60595840`
- runtime source root `/Users/devin/dsh-central-baea` is at the exact candidate (verified separately with `git rev-parse HEAD`).

No lane process was launched outside `/tmp/dsh57-runtime-lock`. Serialized wrapper attempts were made, but the lock was continuously owned by other fleet57 lanes (`file-rwe-tools-residual`, then `memory-payload-node-attribution`, then `double-escape-cancel-residual`); the lane never acquired the lock and terminated its waiting wrapper without launching any runtime process. Details are in `runtime-lock-attempts.json`. Consequently there is no fresh fleet57 runtime probe in this artifact. This does not weaken the source-level defects whose relevant files are byte-identical or mechanically unchanged; D2/D7/D9 are exact-static confirmations rather than runtime reconfirmations.

## Mechanical candidate-vs-fleet56 comparison

Byte-identical lane-relevant files:
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs`
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
- `rust/crates/client/ui-chat/src/units/u126a/commands.rs`
- `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml`
- `rust/apps/web/src/backend.rs`

Changed lane-adjacent files:
- `rust/crates/cordis/src/js_bridge/node_worker.rs`
- `rust/apps/dsh/src/desktop.rs`
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs`

`relevant-candidate-diff.txt` shows the changes are remote-connection composition plus sandbox-policy projection/tool invocation context. They do not touch command attachment wiring, command catalog lazy activation, command live-Agent projection, mirrored registration capture semantics, command-row rendering, apply_patch composition, plugin-manager authorization, or the native mirror's dropped tool effects/facets. `node-worker-relevant-snippet-hashes.json` additionally proves the exact `handleInvokeCommand`, tool-registration capture, command-registration capture, one-shot activation capture serialization, and deferred-effect return snippets are byte-identical between fleet56 and fleet57 even though the containing file changed for sandbox policy.

## Open defects at exact candidate

1. **F57-PIR-D1 — blocker — plugin_manager authorization/approval adapter absent.** Exact grep confines `PluginManagerAuthorization` references to `rust/crates/boot/plugin-manager/src/units/u094c/tools.rs`; missing service returns `APPROVAL_UNAVAILABLE` before even read-only list actions. Oracle: `packages/boot/plugin-manager/src/tools.ts:105-112`. Classification: residual from fleet56/fleet45.
2. **F57-PIR-D2 — blocker — mirrored command invocation loses exact live Agent identity.** `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:71-99` synthesizes an identity-only object; `rust/crates/cordis/src/js_bridge/node_worker.rs:6483-6509` passes it directly, while oracle goal state requires identical live-agent identity. Classification: residual; not runtime-reprobed because the serialized lock stayed contended; exact static evidence is current.
3. **F57-PIR-D3 — major — chat-visible multiline command bodies lack oracle disclosure/visual semantics.** Live renderer `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1232-1284` always emits body in a plain indented block; oracle-shaped `render_command_node_view` at `rust/crates/client/ui-chat/src/units/u126a/commands.rs:372` has only its definition as a reference. Classification: residual.
4. **F57-PIR-D4 — major — Standard preset enables apply_patch unlike oracle.** Candidate line 30 `applyPatch: true`; oracle line 31 false; hashes differ and `standard-patch-oracle.diff` preserves exact drift. Classification: residual.
5. **F57-PIR-D5 — blocker — mirrored tool deferContext/concludeTurn effects collected then discarded.** Worker returns `deferredContexts`/`concludesTurn` (`node_worker.rs:6419-6473`; bridge outcome type `mod.rs:528-536`), but native mirror returns only `outcome.value` (`js_mirror.rs:223-237`). Classification: residual.
6. **F57-PIR-D6 — major — mirrored tool registration drops options/function facets.** Capture omits `options.when`; mirror hard-codes presentation/project/finalize/concurrency/present facets `None` (`js_mirror.rs:296-313`). Classification: residual.
7. **F57-PIR-D7 — major — command attachment admission is unwired.** Production grep for `set_attachment_store`/`register_file_receipt_resolver` under `rust/apps`, `rust/crates/boot`, and `rust/crates/bundle` exits 1; runtime default remains `attachment_store: None` and the no-store error remains at `runtime.rs:834`. Classification: residual; not runtime-reprobed because the serialized lock stayed contended; exact static evidence is current.
8. **F57-PIR-D8 — blocker — post-activation JS tool/command registrations never mirror.** Capture arrays serialize once at activation completion (`node_worker.rs:6353-6354`); exact grep finds no `tools/register` or `commands/register` host call, while web routes do have post-commit live host calls. Classification: residual.
9. **F57-PIR-D9 — major — first post-create command catalog omits preset-scoped compact/goal/plan because session/create is lazy.** Exact candidate backend creates/flushes only the persisted session header in `rust/apps/web/src/backend.rs:4484-4494` and returns at `4517-4520` without creating/resuming a live Agent; `commands/list` at `5685-5697` reads only current live registry/preset scope. Oracle `createSession` awaits live Agent creation with preset mount before returning. Classification: residual; not runtime-reprobed because the serialized lock stayed contended; exact static evidence is current.

Machine-readable details are in `defects.json`; pass/fail matrix is in `pass-fail-matrix.json`; static facts are in `static-analysis.json`, `supplemental-static-analysis.json`, and `candidate-vs-fleet56-file-hashes.json`.

## Exact commands and artifact inventory

Canonical exact commands and timestamps are in `COMMANDS_AND_TIMESTAMPS.txt`. Artifacts are small JSON/text/log excerpts only. No binaries, payload caches, node_modules, target directories, or extraction trees were copied here.
