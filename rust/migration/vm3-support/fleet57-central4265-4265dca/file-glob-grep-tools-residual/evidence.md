# fleet57 file-glob-grep-tools-residual evidence

- Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (`4265dcaee0524760e053106a80a1dab890e3831f 2026-11-29T05:34:36-08:00 Expect the shipped session title projection`)
- Immediate baseline rechecked, not copied blindly: fleet56 candidate `71192adb8480ad4c6102f808a241edc620829e61`.
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`4b399c39a6d1479cd84ca591b4d7c88e24d38a96 2026-11-22T16:50:28+08:00 Merge pull request #8961 from deepseek-harness/worktree-release-dsh-0.2.3-alpha.2`)
- Report generation: `2026-11-29T13:51:29.505792Z`.
- Runtime binary: `/Users/devin/dsh-fleet57-runtime/dsh`, manifest built_at `2026-11-29T13:44:49.602918+00:00`, sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`; exact manifest hash/size match: `True` (`binary-verification.json`).
- Static inspection used `git show 4265dcaee0524760e053106a80a1dab890e3831f:path` and oracle `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`; mutable parent checkout state was not used as evidence and no branch was switched.
- Relevant post-fleet56 delta: `node_worker.rs` adds a per-call sandboxPolicy snapshot/projection; `inventory.rs` removes only the remote-connection legacy admission; `desktop_remote.rs` adds remote-connection endpoints; sandbox factory edits are shell/file-sandbox adjacent. The glob/grep implementation, JS mirror, pipeline, UI search card, and working-directory files are byte-identical to fleet56 where shown in `source-identity-and-hashes.json`. No delta repairs subprocess, presentationMeta, post-execute, native registration, or worktree access behavior.
- Runtime status: `blocked`; binary verified before launch attempt. Launch time: none (lock blocked); screenshot time: none (headless probe did not launch). Details in `runtime-summary.json` and `runtime-evidence.jsonl`; first blocked attempt preserved in `runtime-summary-blocked-first-attempt.json`.

## Mechanical algorithm probes

| probe | oracle | candidate static transcription | equal |
|---|---|---|---|
| over-cap glob sample order | `{"items": ["a/1", "a/2", "b/1"], "shown": 2, "total": 2}` | `{"items": ["a/1", "b/1", "a/2"], "shown": 2, "total": 2}` | False |
| Unicode literal pruning argv | `["--files", "--glob=é/*.ts", "--sort=modified", "--no-ignore", "--hidden", "--glob=!**/.git", "--glob=!**/.git/**", "--glob=!**/.svn", "--glob=!**/.svn/**", "--glob=!**/.hg", "--glob=!**/.hg/**", "--glob=!**/.bzr", "--glob=!**/.bzr/**", "--glob=!**/.jj", "--glob=!**/.jj/**", "--glob=!**/.sl", "--glob=!**/.sl/**"]` | `["--files", "--glob=!**", "--glob={é}/", "--glob=é/*.ts", "--sort=modified", "--no-ignore", "--hidden", "--glob=!**/.git", "--glob=!**/.git/**", "--glob=!**/.svn", "--glob=!**/.svn/**", "--glob=!**/.hg", "--glob=!**/.hg/**", "--glob=!**/.bzr", "--glob=!**/.bzr/**", "--glob=!**/.jj", "--glob=!**/.jj/**", "--glob=!**/.sl", "--glob=!**/.sl/**"]` | False |
| scalar JSON record behavior | `{"ok": false, "error": "grep received malformed ripgrep --json output (a record is not an object)"}` | `{"ok": true, "value": []}` | False |
| fractional line-number behavior | `{"ok": true, "value": [{"path": "a", "lineNumber": 1.5, "line": "x"}]}` | `{"ok": false, "error": "grep received malformed ripgrep --json output (a match record has no line number)"}` | False |
| negative line-number behavior | `{"ok": true, "value": [{"path": "a", "lineNumber": -2, "line": "x"}]}` | `{"ok": false, "error": "grep received malformed ripgrep --json output (a match record has no line number)"}` | False |

All five probes mismatch; see `mechanical-comparison.json`, `oracle-probe-output.json`, and `rust-static-model-output.json`. The native `u110a` source blob is byte-identical to fleet56, so the transcription remains exact.

## Defects at exact candidate

### D1 — residual, critical: JS tool mirror drops presentationMeta, presenters, and concurrency metadata

Candidate refs:
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3144-3154`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313`
- `rust/crates/core/tools/src/units/u022b/pipeline.rs:911-919`

Oracle refs:
- `packages/fs/tool-fs-search/src/glob.ts:336-369`
- `packages/fs/tool-fs-search/src/grep.ts:319-343`
- `packages/core/tools/src/pipeline.ts:557-588`

Impact: glob/grep results cannot carry oracle search-card metadata or presenter/concurrency behavior

Reproduction: Register oracle glob or grep through the hybrid worker and inspect the captured native ToolDefinition. The worker capture records only output.schema and a hasRender boolean (node_worker.rs:3150-3153); js_mirror then hard-codes output.presentation_meta, present_call, present_result, and is_concurrency_safe to None (js_mirror.rs:305-312). Consequently tool/result data.meta is absent before the otherwise correct wire composer runs.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D2 — residual, critical: worker tools/post-execute listeners isolated from native waterfall

Candidate refs:
- `rust/crates/core/tools/src/units/u022b/pipeline.rs:160-176`
- `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471`
- `rust/crates/core/tools/src/units/u022a/mod.rs:418-437`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:2385-2398`
- `rust/apps/dsh/src/desktop_remote.rs:960-999`

Oracle refs:
- `packages/fs/tool-fs-search/src/glob.ts:373-385`
- `packages/fs/tool-fs-search/src/grep.ts:347-370`
- `packages/core/tool-executor-native/src/index.ts:7-35`
- `packages/core/tools/src/pipeline.ts:507-511`

Impact: over-cap glob/grep cannot write oracle spill files or recovery locators

Reproduction: Create more than 100 glob paths or more than 250 grep matches and invoke through the worker mirror. The oracle plugin spill listener remains a JavaScript ctx.on registration inside the worker; the native pipeline executes its own post_execute_listeners vector. Exact grep evidence shows the only special worker/host waterfall bridge is user-questions/request; there is no tools/post-execute or spillStore bridge, so no glob-results.txt/grep-results.txt recovery footer is produced.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D3 — residual, major: native glob/grep remains outside production registry

Candidate refs:
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:618-621`
- `rust/crates/boot/app-boot/src/units/u093a/mod.rs:96-107`
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660`
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:692`

Impact: production depends on the defective legacy mirror; the native implementation has no production caller

Reproduction: Exact candidate grep finds execute_glob and execute_grep only at their definitions, while @deepseek-ai/dsh-tool-fs-search remains an explicit legacy compatibility admission and register_builtin_factories has no tool-fs-search native factory. No production registration path invokes the native port.

Fleet overlap classification: fleet45 `changed/residual`, fleet56 `residual`, fleet57 `residual`.

### D4 — residual, major: native over-cap glob sample order contradicts oracle

Candidate refs:
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-242`
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:292-300`

Oracle refs:
- `packages/fs/tool-fs-search/src/glob.ts:185-216`

Impact: sample ordering is interleaved rather than grouped by top-level entry

Reproduction: Run the exact probe input ['a/1','a/2','a/3','b/1'] with max 3. Oracle yields ['a/1','a/2','b/1']; the exact Rust transcription yields ['a/1','b/1','a/2'] (mechanical-comparison.json).

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D5 — residual, critical: native process execution drops timeout/abort/capture/package-binary semantics

Candidate refs:
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652`

Oracle refs:
- `packages/fs/tool-fs-search/src/search-core.ts:203-258`
- `packages/util/ripgrep/src/index.ts:14-40`

Impact: blocking unbounded host-rg execution; no SEARCH_ABORTED or packaged binary seam

Reproduction: Run a search exceeding the 30-second budget or cancel after spawn. Oracle uses ctx.subprocess.spawn with bounded pipes, graceMs, signal, packaged ripgrep resolution, and SEARCH_ABORTED. Candidate uses host rg/DSH_RG_PATH and blocking Command::output() with no signal input and checks the raw-output cap only after process exit.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D6 — residual, minor: Unicode literal directory prefixes produce different rg argv

Candidate refs:
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`

Oracle refs:
- `packages/fs/tool-fs-search/src/glob.ts:93-103`

Impact: é/*.ts receives directory pruning in Rust but not oracle

Reproduction: Compare buildGlobCommand/probe output for é/*.ts. Oracle JavaScript ASCII-only \w rejects the literal prefix and emits no pruning argv; Rust Unicode char::is_alphanumeric accepts it and emits --glob=!** plus --glob={é}/.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D7 — residual, minor: malformed rg --json edge behavior differs

Candidate refs:
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`

Oracle refs:
- `packages/fs/tool-fs-search/src/grep.ts:136-153`

Impact: scalar records skipped; fractional/negative line numbers rejected contrary to oracle parser

Reproduction: Feed scalar JSON 42, line_number 1.5, and line_number -2. Oracle errors on the scalar as a non-object but accepts JSON numbers 1.5/-2; the Rust transcription silently skips the scalar and rejects both non-u64 numbers.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D8 — residual, critical: GPUI search-card presentation lacks oracle interactions and counts

Candidate refs:
- `rust/crates/client/ui-tool/src/units/u127a/render.rs:770-912`
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs:461-509`

Oracle refs:
- `packages/client/ui-primitives/src/SearchBlock.tsx:98-280`

Impact: missing copy/collapse/expand/head-tail/summary behavior and grep shown count is wrong

Reproduction: Hand-construct valid grep metadata with two files and multiple matches per file. Oracle shows a summary using matched-line count, copy control, collapsible file groups, head/tail expansion and hidden-row count. GPUI renders a fixed-height flat list with no controls and passes files.len() as shown for truncated grep (render.rs:843).

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D9 — residual, critical: legacy worker has no functional subprocess projection

Candidate refs:
- `rust/crates/cordis/src/js_bridge/node_worker.rs:5142-5254`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:5271-5281`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:93-132`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:200-223`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:664-696`

Oracle refs:
- `packages/fs/tool-fs-search/src/index.ts:7-19`
- `packages/fs/tool-fs-search/src/index.ts:70-71`
- `packages/fs/tool-fs-search/src/search-core.ts:203-258`
- `packages/util/ripgrep/src/index.ts:14-40`

Impact: oracle glob/grep execute closure cannot call subprocess.spawn and cannot spawn ripgrep

Reproduction: Activate the hybrid profile and invoke glob with pattern *.txt. The native subprocess service exists, but installBridgeProjections has no subprocess projection (the fleet57 addition is sandboxPolicy only). A declared service name falls back to methodless {} in the worker context, and the mirrored invocation host returns unsupported native service projection for anything except waterfall/workingDirectory, so ctx.subprocess.spawn is unavailable.

Fleet overlap classification: fleet45 `residual`, fleet56 `residual`, fleet57 `residual`.

### D10 — changed/residual, major: working-directory access bypasses worktree coordination and cancellation

Candidate refs:
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:55-74`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:108-129`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:3915-3936`
- `rust/crates/session/working-directory/src/units/u030c/service.rs:227-252`
- `rust/crates/session/working-directory/src/units/u030c/service.rs:296-318`
- `rust/crates/session/working-directory/src/units/u030c/service.rs:331-363`
- `rust/crates/session/working-directory/src/units/u030c/service.rs:486-512`
- `rust/crates/experimental/worktree/src/units/u079b/mod.rs:899-949`

Oracle refs:
- `packages/experimental/worktree/src/archive.ts:85-93`
- `packages/session/working-directory/src/index.ts:168-210`

Impact: private mirror service cannot include worker-local worktree access listener and drops cancellation signal; exact native worktree crate also has no on_access integration

Reproduction: While archive cleanup is inside exclusiveCheckout for a session worktree, invoke glob/grep or otherwise call workingDirectory.ensure/set through the legacy mirror. Oracle access is serialized behind working-directory/access and remains cancellable. Candidate mirror constructs a private WorkingDirectoryService, calls ensure/set with None rather than the tool signal, and exact grep finds no working-directory/access/on_access integration in the native worktree crates.

Fleet overlap classification: fleet45 `changed/residual`, fleet56 `changed/residual`, fleet57 `changed/residual`.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding | Verdict | Classification |
|---|---|---|---|---|
| trivial glob/grep through production hybrid/GPUI runtime | packaged ripgrep spawn through ctx.subprocess.spawn | native subprocess exists but no functional worker projection/host invocation | **fail** | residual D9 |
| tool/result.meta for glob | shape:'paths', paths/truncated/total | mirror hard-codes presentation_meta: None | **fail** | residual D1 |
| tool/result.meta for grep | shape:'matches', files/truncated/total | mirror hard-codes presentation_meta: None | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and isConcurrencySafe survive registration | capture/mirror omit them and hard-code None | **fail** | residual D1 |
| wire envelope if meta exists | root data.meta preserved in tool/result | candidate batch preserves existing meta (batch.rs:505-507; oracle batch.ts:256-260); composer also preserves result.meta (composer.rs:2205-2207,2249) | **pass-static** | unchanged; end-to-end still blocked by D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| production native registration/config/prompt | product registration with oracle behavior | legacy admission; no production execute_glob/execute_grep caller | **fail** | residual D3 |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | **fail** | residual D4 |
| timeout/cancellation | SEARCH_ABORTED, signal-aware bounded subprocess | blocking .output(), no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged @vscode/ripgrep/sidecar | host rg/DSH_RG_PATH in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| basic cwd/worktree-relative display | live session cwd and toWorkdirRelative display | native service primitive exists, but mirror-private service and dropped signal leave coordination defective | **partial/static** | changed/residual D10 |
| worktree cleanup access lock | working-directory/access listener coordinates ensure/set | no worker/native listener composition reaches the private mirror service; signal dropped | **fail** | changed/residual D10 |
| search metadata narrowing | strict shape narrowing | cards.rs narrowing remains close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| fresh runtime session events | exact binary under /tmp/dsh57-runtime-lock | blocked | **blocked** | runtime serialization |

## Runtime serialization and freshness

The probe verifies `/Users/devin/dsh-fleet57-runtime/dsh` byte-for-byte against `/Users/devin/dsh-fleet57-runtime/build-manifest.json` before any launch and then uses atomic `mkdir /tmp/dsh57-runtime-lock`. The first attempt at fleet57 validation did not launch because the lock was legitimately held by `file-rwe-tools-residual` pid 91684; ownership was not stolen. No stale binary was used.

## Artifact discipline

Artifacts are scripts, excerpts, JSON, and text logs only. No binaries, node_modules, isolated-home payload caches, target directories, extraction trees, or large runtime state were copied. The runtime probe removes its temporary workspace/home tree whenever it launches. No product source was edited, no branch switched, no commit/push/PR performed.
