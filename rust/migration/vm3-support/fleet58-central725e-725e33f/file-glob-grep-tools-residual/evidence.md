# fleet58 glob/grep validation — file-glob-grep-tools-residual

- Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (exact `git show` object reads only; no branch switching).
- Immediate baseline: fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`; oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Generated: `2026-11-29T15:02:22.946973Z`.
- Binary manifest built at `2026-11-29T14:26:27.184922+00:00`; hashes/sizes verified in `binary-verification.json`.
- Runtime: `pass-runtime-contact` — see `runtime-summary.json` and `runtime-evidence.jsonl`.

## Verdict

Exact static revalidation at 725e33f2 shows one material repair and ten residual defect surfaces: worker presentationMeta capture/projection now exists, but production glob/grep still cannot execute because ctx.subprocess is methodless/unprojected; presenters/concurrency, post-execute spill bridging, native registration, all native algorithmic divergences, GPUI search-card interactions/counts, and worktree access/cancellation remain residual. GPUI/native algorithm files are byte-identical to fleet57. Fresh runtime serialized under the lock launched the exact manifest binary and live-confirmed D9: glob tool/call reached the worker, then tool/result was JS_TOOL_INVOCATION_FAILED / ripgrep launch failed, with no result meta.

## What changed since fleet57

- `node_worker.rs` and `js_mirror.rs` changed. `hasPresentationMeta` is now captured at worker registration (`node_worker.rs:3198`), the bridge has a `presentationMeta` invoke kind (`node_worker.rs:1271-1291,6528-6529`), and the native mirror wires `output.presentation_meta` (`js_mirror.rs:308-329`). This fixes the fleet57 metadata-projection half of D1 statically.

- The same mirror still hard-codes `is_concurrency_safe`, `present_call`, and `present_result` to `None` (`js_mirror.rs:331-335`), so D1 is narrowed, not fixed.

- `tool-fs-search`, GPUI search rendering/narrowing, core pipeline, and working-directory service blobs are byte-identical to fleet57; see `source-identity-and-hashes.json` and `changed-relevant-files.txt`.


## Mechanical oracle comparison

`probe-oracle.ts` executed against the TypeScript oracle with the repository-managed `tsx`; `probe-rust-static-model.py` is a line-level transcription of unchanged candidate `u110a` blob `071b0beaf00a7d29a86fc021cf8fe7856546860f`. Full output is in `oracle-probe-output.json`, `rust-static-model-output.json`, and `mechanical-comparison.json`.

- Over-cap glob sample: oracle `a/1,a/2,b/1`; candidate `a/1,b/1,a/2` — mismatch.

- Unicode `é/*.ts`: oracle no pruning; candidate inserts `--glob=!**`, `--glob={é}/` — mismatch.

- rg JSON scalar `42`: oracle error; candidate silently skips — mismatch.

- rg JSON line numbers `1.5`/`-2`: oracle accepts as JSON numbers; candidate rejects through `as_u64` — mismatch.


## Pass/fail matrix

- **fail** — trivial glob/grep through production hybrid/GPUI runtime: native subprocess exists but no functional worker projection/host invocation; fresh runtime glob call failed with "ripgrep launch failed" (residual D9).
- **pass-static/latent** — tool/result.meta projection for glob: post-fleet57 capture/project bridge exists and is exact for a successful result, but production success is blocked by D9 (fixed subdefect within changed/residual D1).
- **pass-static/latent** — tool/result.meta projection for grep: post-fleet57 capture/project bridge exists and is exact for a successful result, but production success is blocked by D9 (fixed subdefect within changed/residual D1).
- **fail** — presenters/concurrency: capture/mirror still omit them and hard-code None (residual D1).
- **pass-static** — wire envelope if meta exists: candidate batch preserves existing meta (batch.rs:505-507; oracle batch.ts:256-260); composer also preserves result.meta (composer.rs:2216-2218,2260) (unchanged; end-to-end still blocked by D9).
- **fail** — over-cap glob recovery: post-execute isolated; spillStore not projected (residual D2).
- **fail** — over-cap grep recovery: post-execute isolated; spillStore not projected (residual D2).
- **fail** — production native registration/config/prompt: legacy admission; no production execute_glob/execute_grep caller (residual D3).
- **fail** — over-cap glob sample order: interleaved round-robin order (residual D4).
- **fail** — timeout/cancellation: blocking .output(), no signal/timeout/grace in native port; worker invocation outer signal exists but cannot make subprocess projection exist (residual D5/D9).
- **fail** — ripgrep binary: host rg/DSH_RG_PATH in native port; oracle worker closure cannot reach subprocess (residual D5/D9).
- **fail** — Unicode literal argv: Unicode alphanumeric pruning predicate (residual D6).
- **fail** — malformed JSON scalar / non-u64 lines: scalar skipped; fractional/negative rejected (residual D7).
- **partial/static** — basic cwd/worktree-relative display: native service primitive exists and mirror projects session cwd, but private service/signal/worktree composition remain defective (changed/residual D10).
- **fail** — worktree cleanup access lock: no worker/native listener composition reaches the private mirror service; signal dropped (changed/residual D10).
- **pass-static** — search metadata narrowing: cards.rs narrowing remains close/oracle-equivalent (unchanged).
- **fail** — search card visuals/interactions: simple list; wrong grep shown count; missing interactions (residual D8).
- **runtime-confirm-fail** — fresh runtime session events: exact binary launched under the lock; tool/call and tool/result wire events observed; execution failed as statically predicted, so no presentationMeta (runtime serialization).

## Defects and reproduction


### D1 — JS tool mirror still drops presenters and concurrency metadata; presentationMeta capture is fixed [changed/residual; major]

Impact: post-fleet57 worker metadata work now projects output.presentationMeta, but presentCall/presentResult and isConcurrencySafe are still hard-coded away; oracle concurrent execution classification and Host-local search presentations are not equivalent

Reproduction: Inspect a captured oracle glob/grep registration. At the exact candidate the worker records hasPresentationMeta (node_worker.rs:3198) and invokes it through kind presentationMeta (6528-6529), and js_mirror wires that closure (308-329). The same ToolDefinition still sets is_concurrency_safe, present_call, and present_result to None (331-335), even though oracle glob sets isConcurrencySafe/presentCall/presentResult at glob.ts:337-369 and grep sets presentCall/presentResult at grep.ts:342-343. Because D9 prevents successful production glob/grep execution, the fixed metadata path remains latent end-to-end.

Candidate refs: `rust/crates/cordis/src/js_bridge/node_worker.rs:3188-3199`, `rust/crates/cordis/src/js_bridge/node_worker.rs:6528-6529`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:336-369`, `packages/fs/tool-fs-search/src/grep.ts:319-343`, `packages/core/tools/src/pipeline.ts:557-588`


### D2 — worker tools/post-execute listeners isolated from native waterfall [residual; critical]

Impact: over-cap glob/grep cannot write oracle spill files or recovery locators

Reproduction: Create more than 100 glob paths or more than 250 grep matches and invoke through the worker mirror. The oracle plugin spill listener remains a JavaScript ctx.on registration inside the worker; the native pipeline executes only its native post_execute_listeners vector. Exact candidate grep finds no tools/post-execute or spillStore bridge in the worker/mirror; desktop_remote installs only the user-questions/request waterfall bridge.

Candidate refs: `rust/crates/core/tools/src/units/u022b/pipeline.rs:160-176`, `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471`, `rust/crates/cordis/src/js_bridge/node_worker.rs:2364-2468`, `rust/apps/dsh/src/desktop_remote.rs:957-997`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:373-385`, `packages/fs/tool-fs-search/src/grep.ts:347-370`, `packages/core/tools/src/pipeline.ts:497-515`


### D3 — native glob/grep remains outside production registry [residual; major]

Impact: production depends on the defective legacy mirror; the native implementation has no production caller

Reproduction: Exact candidate git grep finds execute_glob and execute_grep only at their definitions, while @deepseek-ai/dsh-tool-fs-search remains an explicit legacy compatibility admission and register_builtin_factories has no tool-fs-search native factory.

Candidate refs: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:618-621`, `rust/crates/boot/app-boot/src/units/u093a/mod.rs:97-108`, `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660-709`

Oracle refs: `packages/fs/tool-fs-search/src/index.ts:67-101`


### D4 — native over-cap glob sample order contradicts oracle [residual; major]

Impact: sample ordering is interleaved rather than grouped by top-level entry

Reproduction: Run the exact probe input ['a/1','a/2','a/3','b/1'] with max 3. Oracle yields ['a/1','a/2','b/1']; the exact Rust transcription yields ['a/1','b/1','a/2'] (mechanical-comparison.json). The u110a blob is byte-identical to fleet57.

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-242`, `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:292-300`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:185-216`


### D5 — native process execution drops timeout/abort/capture/package-binary semantics [residual; critical]

Impact: blocking unbounded host-rg execution; no SEARCH_ABORTED or packaged binary seam

Reproduction: Run a search exceeding the 30-second budget or cancel after spawn. Oracle uses ctx.subprocess.spawn with bounded pipes, graceMs, signal, packaged ripgrep resolution, and SEARCH_ABORTED. Candidate native port uses host rg/DSH_RG_PATH and blocking Command::output() with no signal input and checks the raw-output cap only after process exit.

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652`

Oracle refs: `packages/fs/tool-fs-search/src/search-core.ts:203-258`, `packages/util/ripgrep/src/index.ts:14-40`


### D6 — Unicode literal directory prefixes produce different rg argv [residual; minor]

Impact: é/*.ts receives directory pruning in Rust but not oracle

Reproduction: Compare buildGlobCommand/probe output for é/*.ts. Oracle JavaScript ASCII-only \w rejects the literal prefix and emits no pruning argv; Rust Unicode char::is_alphanumeric accepts it and emits --glob=!** plus --glob={é}/ (mechanical-comparison.json).

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:93-103`


### D7 — malformed rg --json edge behavior differs [residual; minor]

Impact: scalar records skipped; fractional/negative line numbers rejected contrary to oracle parser

Reproduction: Feed scalar JSON 42, line_number 1.5, and line_number -2. Oracle errors on the scalar as a non-object but accepts JSON numbers 1.5/-2; the Rust transcription silently skips the scalar and rejects both non-u64 numbers (mechanical-comparison.json).

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`

Oracle refs: `packages/fs/tool-fs-search/src/grep.ts:136-156`


### D8 — GPUI search-card presentation lacks oracle interactions and counts [residual; critical]

Impact: missing copy/collapse/expand/head-tail/summary behavior and grep shown count is wrong

Reproduction: Hand-construct valid grep metadata with two files and multiple matches per file. Oracle shows a summary using matched-line count, copy control, collapsible file groups, head/tail expansion and hidden-row count. GPUI renders a fixed-height flat list with no controls and passes files.len() as shown for truncated grep (render.rs:843). Both GPUI files are byte-identical to fleet57.

Candidate refs: `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912`, `rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509`

Oracle refs: `packages/client/ui-primitives/src/SearchBlock.tsx:98-272`


### D9 — legacy worker has no functional subprocess projection [residual; critical]

Impact: oracle glob/grep execute closure cannot call subprocess.spawn and cannot spawn ripgrep

Reproduction: Activate the hybrid profile and invoke glob with pattern *.txt. The native subprocess service exists, but installBridgeProjections has no subprocess projection. A declared service name falls back to methodless {} in the worker context, and the mirrored invocation host returns unsupported native service projection for anything except filesystem captureIntent/waterfall/workingDirectory, so ctx.subprocess.spawn is unavailable. Fresh runtime confirmation at 15:00Z: model emitted tool/call glob {"pattern":"*.txt"}; tool/result was JS_TOOL_INVOCATION_FAILED / "glob could not start its search command (ripgrep launch failed)", with no result meta.

Candidate refs: `rust/crates/cordis/src/js_bridge/node_worker.rs:5254-5301`, `rust/crates/cordis/src/js_bridge/node_worker.rs:5374-5397`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:195-225`

Oracle refs: `packages/fs/tool-fs-search/src/index.ts:7-19,67-72`, `packages/fs/tool-fs-search/src/search-core.ts:203-232`, `packages/util/ripgrep/src/index.ts:38-40`


### D10 — working-directory access bypasses worktree coordination and cancellation [changed/residual; major]

Impact: private mirror service cannot include worker-local worktree access listener and drops cancellation signal; exact native worktree crate also has no on_access integration

Reproduction: While archive cleanup is inside exclusiveCheckout for a session worktree, invoke glob/grep or otherwise call workingDirectory.ensure/set through the legacy mirror. Oracle access is serialized behind working-directory/access and remains cancellable. Candidate worker prechecks but does not forward the signal; the mirror calls ensure/set with None on a private WorkingDirectoryService, and exact grep finds no working-directory/access/on_access integration in native worktree crates.

Candidate refs: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:57-77`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141`, `rust/crates/cordis/src/js_bridge/node_worker.rs:3960-3981`, `rust/crates/session/working-directory/src/units/u030c/service.rs:227-252,296-318,331-363,486-512`

Oracle refs: `packages/session/working-directory/src/index.ts:160-212`, `packages/experimental/worktree/src/archive.ts:83-93`


## Fresh runtime evidence

- Exact binary `/tmp/dshcentralrel-target/release/dsh` matched the manifest sha256/size; lock acquired `2026-11-29T15:00:37.361204Z`, host launched `15:00:37.362150Z`, ready `15:00:48.369051Z`, final event page `15:00:50.418605Z`, shutdown rc 0. No GUI screenshot: headless desktop-host probe.

- Provider setup used NVIDIA NIM because the org DeepSeek key returned HTTP 401 in the first attempt; no plaintext key is in artifacts. The final model was `nvidia/nemotron-3.5-lightning-30b-a3b`. Earlier catalog attempts and EOL/timeout outcomes are summarized in `runtime-summary-*-attempt.json` and `runtime-lock-attempts.log`.

- Final events include `tool/call` seq 16 with glob arguments `{"pattern":"*.txt"}` and `tool/result` seq 17: `JS_TOOL_INVOCATION_FAILED`, text `glob could not start its search command (ripgrep launch failed)`, `meta` absent. Turn then completed after the model answered DONE. This is live confirmation of residual D9, not a passing glob execution.

- Cross-cutting note: failed model attempts expose `INVALID_RETRY_POLICY: retryPolicy: unknown key "initialDelayMs"` after the original provider failure. That belongs to the model-turn/retry lane; it is evidence here only as runtime context and is not counted in this lane's ten glob/grep defects.


## Evidence inventory

- `binary-verification.json`
- `candidate-excerpts.txt`
- `candidate-file-hashes.txt`
- `changed-relevant-files.txt`
- `commands.log`
- `evidence.md`
- `exact-candidate-reference-lines.json`
- `extract-static.stderr.log`
- `extract-static.stdout.log`
- `extract_static.py`
- `host.stderr.log`
- `host.stdout.log`
- `js-mirror-meta-test-excerpt.txt`
- `mechanical-comparison.json`
- `oracle-excerpts.txt`
- `oracle-probe-output.json`
- `oracle-probe-stderr.txt`
- `post-fleet57-relevant-diff.txt`
- `probe-oracle.ts`
- `probe-rust-static-model.py`
- `runtime-event-analysis-first-deepseek-attempt.json`
- `runtime-event-analysis.json`
- `runtime-evidence.jsonl`
- `runtime-lock-attempts.log`
- `runtime-probe.stderr.log`
- `runtime-probe.stdout.log`
- `runtime-provider-setup.json`
- `runtime-summary-first-deepseek-attempt.json`
- `runtime-summary-nvidia-empty-path-attempt.json`
- `runtime-summary-nvidia-eol-attempt.json`
- `runtime-summary-nvidia-glm-timeout-attempt.json`
- `runtime-summary-nvidia-kimi-eol-attempt.json`
- `runtime-summary-nvidia-llama-eol-attempt.json`
- `runtime-summary-nvidia-low-attempt.json`
- `runtime-summary.json`
- `runtime_probe.py`
- `rust-static-model-output.json`
- `rust-static-probe-stderr.txt`
- `session-create-response.json`
- `session-events-all-pages.json`
- `session-events-final-response.json`
- `session-prompt-response.json`
- `source-identity-and-hashes.json`
- `static-grep-proofs.txt`
- `subprocess-excerpts.txt`
- `wire-meta-excerpts.txt`
- `write_reports.py`

## Runtime serialization

The probe never stole `/tmp/dsh58-runtime-lock`; each attempt used atomic `os.mkdir` inside `runtime_probe.py` and wrote owner/pid only after acquisition. No product source files were edited; no binaries, node_modules, target directories, or payload caches were copied into artifacts.

