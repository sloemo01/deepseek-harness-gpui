# file-glob-grep-tools-residual — fleet60 exact-candidate validation

- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`docs: readme progress — fusion wave-2`; exact source reads through `git show`)
- Fleet58 baseline: `725e33f29b3c3e336fa9aade145c7de68d95701b`; oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T15:50:44.884962Z`
- Verdict: **fail**, `10` defect surfaces; no fleet45/fleet58 glob/grep defect is fixed at this candidate.

## Runtime freshness and serialization

- Manifest built at `2026-11-29T15:20:18.665153+00:00`; exact candidate match yes; dsh/dsh-gpui sha256 and size match. Actual binary mtimes are `15:09:53Z`/`15:10:09Z`, while manifest mtime fields are `15:20:18Z`; this is recorded in `binary-verification.json` as a manifest timestamp discrepancy, with hashes authoritative.
- Runtime summary: `pass-runtime-contact`; lock path `/tmp/dsh60-runtime-lock`. Lock acquired `2026-11-29T15:43:53.391202Z`; launch `2026-11-29T15:43:53.397240Z`; ready `2026-11-29T15:44:04.783559Z`; finished `2026-11-29T15:44:07.471167Z`. This lane uses a headless desktop-host probe, so no GUI screenshot is applicable (`screenshot_at=null`).
- Runtime tool wire facts: `tool/call` seq 15 arguments `{"pattern":"*.txt"}`; `tool/result` seq 16 error `JS_TOOL_INVOCATION_FAILED` with text `Error: JS bridge transport error: tool invocation failed: glob could not start its search command (ripgrep launch failed)`; `meta` absent. Compact extract: `runtime-tool-events.json`.

## Static delta review

- Relevant exact-source blobs byte-identical to fleet58: `u022a/js_mirror.rs`, `u022b/pipeline.rs`, `u022b/batch.rs`, `inventory.rs`, `u093a/mod.rs`, `u110a/mod.rs`, `u127a/render.rs`, `u127a/cards.rs`, and `u030c/service.rs` (`candidate-file-hashes.txt`).
- Changed relevant files (`node_worker.rs`, `composer.rs`, `desktop_remote.rs`, `agent_plane_bridge.rs`, `sandbox_factories.rs`) were diff-reviewed. The node-worker diff hunks do not touch `presentationMeta`, `subprocess`, `workingDirectory`, or service fallback behavior (`node-worker-diff-relevant-hits.txt`); composer adds pre-step scope-key plumbing only; desktop remote changes are tests/provider catalog behavior rather than mirrored tool-event bridging.
- The native worktree port now exists, but exact object grep finds no `access`/`working-directory/access` integration in `rust/crates/experimental/worktree` or `tool-worktree`; see `native-worktree-excerpts.txt` and `static-grep-proofs.txt`.
- Mechanical oracle comparison executed oracle helpers with tsx and exact small-scale Rust transcriptions: all five compared edge behaviors mismatch (`mechanical-comparison.json`).

## Pass/fail matrix

- **fail** — trivial glob/grep through production hybrid/GPUI runtime: native subprocess exists in host composition but no functional worker projection/host invocation; fresh runtime confirmed JS_TOOL_INVOCATION_FAILED / ripgrep launch failed (residual D9).
- **pass-static/latent** — tool/result.meta projection for glob: capture/project bridge exists and is exact for a successful result, but production success is blocked by D9 (fixed subdefect within changed/residual D1).
- **pass-static/latent** — tool/result.meta projection for grep: capture/project bridge exists and is exact for a successful result, but production success is blocked by D9 (fixed subdefect within changed/residual D1).
- **fail** — presenters/concurrency: capture/mirror still omit them and hard-code None (residual D1).
- **pass-static** — wire envelope if meta exists: candidate batch preserves existing meta (batch.rs:505-507; oracle batch.ts:256-260); composer also preserves result.meta (composer.rs:2217-2218,2261) (unchanged; end-to-end still blocked by D9).
- **fail** — over-cap glob recovery: post-execute isolated; spillStore not projected (residual D2).
- **fail** — over-cap grep recovery: post-execute isolated; spillStore not projected (residual D2).
- **fail** — production native registration/config/prompt: legacy admission; no production execute_glob/execute_grep caller (residual D3).
- **fail** — over-cap glob sample order: interleaved round-robin order (residual D4).
- **fail** — timeout/cancellation: blocking .output(), no signal/timeout/grace in native port; worker invocation outer signal exists but cannot make subprocess projection exist (residual D5/D9).
- **fail** — ripgrep binary: host rg/DSH_RG_PATH in native port; oracle worker closure cannot reach subprocess (residual D5/D9).
- **fail** — Unicode literal argv: Unicode alphanumeric pruning predicate (residual D6).
- **fail** — malformed JSON scalar / non-u64 lines: scalar skipped; fractional/negative rejected (residual D7).
- **partial/static** — basic cwd/worktree-relative display: native service primitive exists and mirror projects session cwd, but private service/signal/worktree composition remain defective (changed/residual D10).
- **fail** — worktree cleanup access lock: native service supports on_access, but no worker/native production listener composition reaches the private mirror service; signal dropped (changed/residual D10).
- **pass-static** — search metadata narrowing: cards.rs narrowing remains close/oracle-equivalent (unchanged).
- **fail** — search card visuals/interactions: simple list; wrong grep shown count; missing interactions (residual D8).
- **runtime-confirm-fail** — fresh runtime session events: exact binary launched under the lock; tool/call glob seq 15 and tool/result seq 16 observed; result error=JS_TOOL_INVOCATION_FAILED; text='Error: JS bridge transport error: tool invocation failed: glob could not start its search command (ripgrep launch failed)'; presentationMeta present=False (runtime serialization).

## Defects and reproduction

### D1 — JS tool mirror still drops presenters and concurrency metadata; presentationMeta capture remains fixed but latent [changed/residual; major]

Impact: output.presentationMeta is captured and projected, but presentCall/presentResult and isConcurrencySafe are still hard-coded away; oracle concurrent execution classification and Host-local search presentations are not equivalent

Reproduction: Inspect a captured oracle glob/grep registration. At the exact candidate the worker records hasPresentationMeta (node_worker.rs:3208) and invokes it through kind presentationMeta (6540-6542), and js_mirror wires that closure (308-329). The same ToolDefinition still sets is_concurrency_safe, present_call, and present_result to None (331-335), even though oracle glob sets isConcurrencySafe/presentCall/presentResult at glob.ts:338,368-369 and grep sets presentCall/presentResult at grep.ts:342-343. D9 prevents successful production execution, so the fixed metadata path remains latent end-to-end.

Candidate refs: `rust/crates/cordis/src/js_bridge/node_worker.rs:3204-3209`, `rust/crates/cordis/src/js_bridge/node_worker.rs:6540-6542`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:336-369`, `packages/fs/tool-fs-search/src/grep.ts:319-343`, `packages/fs/tool-fs-search/src/presentation.ts:60-70,130-170`, `packages/core/tools/src/pipeline.ts:557-588`

### D2 — worker tools/post-execute listeners isolated from native waterfall [residual; critical]

Impact: over-cap glob/grep cannot write oracle spill files or recovery locators

Reproduction: Create more than 100 glob paths or more than 250 grep matches and invoke through the worker mirror. The oracle plugin spill listener remains a JavaScript ctx.on registration inside the worker; the native pipeline executes only its native post_execute_listeners vector. Exact candidate grep finds no tools/post-execute or spillStore bridge in the worker/mirror; desktop_remote installs only the user-questions/request waterfall bridge.

Candidate refs: `rust/crates/core/tools/src/units/u022b/pipeline.rs:160-176`, `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471`, `rust/apps/dsh/src/desktop_remote.rs:957-997`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:373-385`, `packages/fs/tool-fs-search/src/grep.ts:347-370`, `packages/core/tools/src/pipeline.ts:497-515`

### D3 — native glob/grep remains outside production registry [residual; major]

Impact: production depends on the defective legacy mirror; the native implementation has no production caller

Reproduction: Exact candidate git grep finds execute_glob and execute_grep only at their definitions, while @deepseek-ai/dsh-tool-fs-search remains an explicit legacy compatibility admission and register_builtin_factories has no tool-fs-search native factory.

Candidate refs: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:618-621`, `rust/crates/boot/app-boot/src/units/u093a/mod.rs:97-108`, `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660-709`

Oracle refs: `packages/fs/tool-fs-search/src/index.ts:67-101,121-160`

### D4 — native over-cap glob sample order contradicts oracle [residual; major]

Impact: sample ordering is interleaved rather than grouped by top-level entry

Reproduction: Run the exact probe input [a/1,a/2,a/3,b/1] with max 3. Oracle yields [a/1,a/2,b/1]; the exact Rust transcription yields [a/1,b/1,a/2] (mechanical-comparison.json). The u110a blob is byte-identical to fleet58.

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242`, `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:292-300`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:185-216`

### D5 — native process execution drops timeout/abort/capture/package-binary semantics [residual; critical]

Impact: blocking unbounded host-rg execution; no SEARCH_ABORTED or packaged binary seam

Reproduction: Run a search exceeding the 30-second budget or cancel after spawn. Oracle uses ctx.subprocess.spawn with bounded pipes, graceMs, signal, packaged ripgrep resolution, and SEARCH_ABORTED. Candidate native port uses host rg/DSH_RG_PATH and blocking Command::output() with no signal input and checks the raw-output cap only after process exit.

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652`

Oracle refs: `packages/fs/tool-fs-search/src/search-core.ts:203-258`, `packages/util/ripgrep/src/index.ts:14-40`

### D6 — Unicode literal directory prefixes produce different rg argv [residual; minor]

Impact: é/*.ts receives directory pruning in Rust but not oracle

Reproduction: Compare buildGlobCommand/probe output for é/*.ts. Oracle JavaScript ASCII-only \w rejects the literal prefix and emits no pruning argv; Rust Unicode char::is_alphanumeric accepts it and emits --glob=!** plus --glob={é}/ (mechanical-comparison.json).

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:109-125`

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:93-103`

### D7 — malformed rg --json edge behavior differs [residual; minor]

Impact: scalar records skipped; fractional/negative line numbers rejected contrary to oracle parser

Reproduction: Feed scalar JSON 42, line_number 1.5, and line_number -2. Oracle errors on the scalar as a non-object but accepts JSON numbers 1.5/-2; the Rust transcription silently skips the scalar and rejects both non-u64 numbers (mechanical-comparison.json).

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:435-456`

Oracle refs: `packages/fs/tool-fs-search/src/grep.ts:136-156`

### D8 — GPUI search-card presentation lacks oracle interactions and counts [residual; critical]

Impact: missing copy/collapse/expand/head-tail/summary behavior and grep shown count is wrong

Reproduction: Hand-construct valid grep metadata with two files and multiple matches per file. Oracle shows a summary using matched-line count, copy control, collapsible file groups, head/tail expansion and hidden-row count. GPUI renders a fixed-height flat list with no controls and passes files.len() as shown for truncated grep (render.rs:843). Both GPUI files are byte-identical to fleet58.

Candidate refs: `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912`, `rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509`

Oracle refs: `packages/client/ui-primitives/src/SearchBlock.tsx:98-272`

### D9 — legacy worker has no functional subprocess projection [residual; critical]

Impact: oracle glob/grep execute closure cannot call subprocess.spawn and cannot spawn packaged ripgrep

Reproduction: Activate the hybrid profile and invoke glob with pattern *.txt. The native subprocess service exists in the host composition, but installBridgeProjections has no subprocess projection. A declared service name falls back to methodless {} in the worker context, and the mirrored invocation host returns unsupported native service projection for anything except filesystem captureIntent/waterfall/workingDirectory, so ctx.subprocess.spawn is unavailable.

Candidate refs: `rust/crates/cordis/src/js_bridge/node_worker.rs:5266-5315`, `rust/crates/cordis/src/js_bridge/node_worker.rs:5386-5410`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:195-225`

Oracle refs: `packages/fs/tool-fs-search/src/index.ts:7-19,67-72`, `packages/fs/tool-fs-search/src/search-core.ts:203-232`, `packages/util/ripgrep/src/index.ts:38-40`

### D10 — working-directory access bypasses worktree coordination and cancellation [changed/residual; major]

Impact: private mirror service cannot include worker-local worktree access listeners and drops cancellation signal; no production composition connects native on_access support to worktree cleanup

Reproduction: While archive cleanup is inside exclusiveCheckout for a session worktree, invoke glob/grep or otherwise call workingDirectory.ensure/set through the legacy mirror. Oracle access is serialized behind working-directory/access and remains cancellable. Candidate tool invocation deliberately substitutes the invocation workingDirectory projection whenever one exists (node_worker.rs:5830-5837,6597-6601). That projection prechecks but does not forward the signal; the mirror calls ensure/set with None on a private WorkingDirectoryService, and exact grep finds no working-directory/access/on_access integration in native worktree/production composition.

Candidate refs: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:57-77`, `rust/crates/core/tools/src/units/u022a/js_mirror.rs:118-141`, `rust/crates/cordis/src/js_bridge/node_worker.rs:3975-3992,5830-5837,6597-6601`, `rust/crates/session/working-directory/src/units/u030c/service.rs:227-252,296-318,331-363,486-512`

Oracle refs: `packages/session/working-directory/src/index.ts:160-212`, `packages/experimental/worktree/src/archive.ts:83-93`

## Evidence inventory

- `assemble_mechanical.py`
- `binary-verification.json`
- `candidate-excerpts.txt`
- `candidate-file-hashes.txt`
- `commands.log`
- `composer-post-fleet58-diff.txt`
- `evidence.md`
- `exact-candidate-reference-lines.json`
- `extract-static.stderr.log`
- `extract-static.stdout.log`
- `extract_static.py`
- `host.stderr.log`
- `host.stdout.log`
- `js-mirror-meta-test-excerpt.txt`
- `key-static-grep.txt`
- `mechanical-comparison.json`
- `native-worktree-excerpts.txt`
- `node-worker-diff-relevant-hits.txt`
- `oracle-excerpts.txt`
- `oracle-line-scan.txt`
- `oracle-probe-output.json`
- `oracle-probe-stderr.txt`
- `pattern-line-scan.txt`
- `post-fleet58-relevant-diff.txt`
- `probe-oracle.ts`
- `probe-rust-static-model.py`
- `registration-and-ui-excerpts.txt`
- `relevant-diff-name-status.txt`
- `result.json`
- `runtime-event-analysis.json`
- `runtime-evidence.jsonl`
- `runtime-probe.exitcode.txt`
- `runtime-probe.stderr.log`
- `runtime-probe.stdout.log`
- `runtime-provider-setup.json`
- `runtime-summary.json`
- `runtime-tool-events.json`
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
- `worktree-access-excerpts.txt`
- `write_reports.py`
