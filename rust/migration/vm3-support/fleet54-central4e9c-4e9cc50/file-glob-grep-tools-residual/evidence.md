# fleet54 lane `file-glob-grep-tools-residual`

- Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`Render the native model catalog in browser settings`, commit time `2026-11-29T03:21:25-08:00`)
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: `2026-11-29T11:45Z` UTC
- Verdict: **fail**. All ten fleet53 glob/grep defects remain residual at the exact candidate; none is fixed by the post-fleet53 agent-plane/sharing work.
- Runtime: **blocked without launch** by the fleet serialization lock. Static and mechanical oracle evidence is nevertheless decisive.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet54-runtime/build-manifest.json` names the exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, build exit `0`, built at `2026-11-29T11:33:17.537254+00:00`. Before the attempted launch both runtime binaries matched the manifest exactly (`binary-verification.json`):

- `dsh`: sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`, manifest mtime `2026-11-29T11:33:17.313430+00:00`
- `dsh-gpui`: sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`, manifest mtime `2026-11-29T11:33:17.409582+00:00`

The first runtime attempt at `2026-11-29T11:38:31Z` exited before launch with code 3 because `/tmp/dsh54-runtime-lock` was owned by `lane=stop-click-cancel-residual pid=8681 acquired=2026-11-29T11:38:02.008348Z` (`runtime-summary-blocked-first-attempt.json`). Later inspections at `2026-11-29T11:41:01Z`, `2026-11-29T11:43:11Z`, and `2026-11-29T11:46:18Z` found the lock owned first by `lane=runtime-smoke-version-preview pid=33910` and then continuously by `lane=bash-jobs-lifecycle-residual fleet54 pid=29721` (`runtime-lock-observations.json`). No lock was stolen, no `dsh`/GUI process launched, no screenshot exists, and no stale binary was used. `binary_built_at` is still recorded as the verified exact-candidate build time above.

## What changed since fleet53 — and why it does not close this lane

Lane-relevant blob comparison (`candidate-file-hashes.txt`) shows these files are byte-identical between fleet53 `6839679c` and fleet54 `4e9cc501`:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs`
- `rust/crates/client/ui-tool/src/units/u127a/render.rs`
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/apps/dsh/src/desktop_remote.rs`
- `rust/crates/session/working-directory/src/units/u030c/service.rs`
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`

`node_worker.rs` did change, but the relevant capture, waterfall, working-directory, and service-projection bodies are still present with the same behavior at the new line numbers. The new `agent_plane_bridge.rs` handles only `mirror/snapshot`, `credentials/*`, `agents`, and `subagents` (`rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs:43-68`, `330-377`); exact grep finds no `subprocess`, `workingDirectory`, `working-directory/access`, `tools/post-execute`, or `spillStore` handling there. The `assembly.rs` UI change is specific to running `ask_user_question` rows and does not alter the search card renderer.

## Defects at exact candidate `4e9cc501`

### D1 — residual, critical: JS tool mirror drops `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- glob declares `isConcurrencySafe`, `output.presentationMeta`, `presentCall`, and `presentResult`: `packages/fs/tool-fs-search/src/glob.ts:336-369`.
- grep declares `output.presentationMeta`, `presentCall`, and `presentResult`: `packages/fs/tool-fs-search/src/grep.ts:319-343`.
- oracle pipeline invokes `presentationMeta` and puts `meta` on successful results: `packages/core/tools/src/pipeline.ts:557-588`.

Candidate refs:

- worker capture stores only schema/render facts and has no metadata/presenter/concurrency capture field: `rust/crates/cordis/src/js_bridge/node_worker.rs:3132-3142`.
- mirrored definitions hard-code `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313`.
- the native pipeline would project metadata only when `tool.output.presentation_meta` exists: `rust/crates/core/tools/src/units/u022b/pipeline.rs:899-919`.

Impact: glob/grep results cannot carry oracle search-card metadata or presenter/concurrency behavior. The wire composer can preserve meta when it exists, but the production mirror never produces it.

### D2 — residual, critical: worker `tools/post-execute` listeners are isolated from the native waterfall

Oracle refs:

- glob over-cap recovery saves `glob-results.txt` and rewrites the footer in `tools/post-execute`: `packages/fs/tool-fs-search/src/glob.ts:373-385`.
- grep over-cap recovery does the same for `grep-results.txt`: `packages/fs/tool-fs-search/src/grep.ts:347-370`.
- the oracle native executor composes `new ToolExecutionPipeline(ctx)`, whose post-execute stage dispatches the Cordis waterfall: `packages/core/tool-executor-native/src/index.ts:7-35`, `packages/core/tools/src/pipeline.ts:507-511`.

Candidate refs:

- native pipeline listener vectors start empty: `rust/crates/core/tools/src/units/u022b/pipeline.rs:168-176`; post-execute dispatches only those native listeners: `pipeline.rs:462-471`.
- the native executor uses `registry.execution_pipeline()` directly: `rust/crates/core/tool-executor-native/src/units/u024a/mod.rs:46-52`; that constructor is explicitly policy-empty and returns no shared Cordis listener bridge: `rust/crates/core/tools/src/units/u022a/mod.rs:418-437`.
- worker waterfalls execute worker-local listeners and special-case only `user-questions/request` for host invocation: `rust/crates/cordis/src/js_bridge/node_worker.rs:2367-2398`.
- the desktop mirrored-event handler returns null for every non-`user-questions/request` event: `rust/apps/dsh/src/desktop_remote.rs:853-898`, especially `858-866`.
- exact targeted grep finds no production `tools/post-execute` or `spillStore` bridge in the JS bridge/mirror path (`static-grep-proofs.txt`).

Impact: even if a search executes, over-cap glob/grep cannot write oracle spill files or recovery locators.

### D3 — residual, major: native glob/grep remains outside the production registry

Candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains a legacy compatibility admission: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`.
- built-in factories register preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:94-105`.
- exact-candidate `git grep execute_glob|execute_grep` under production `rust/crates`/`rust/apps` finds only their definitions in `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660` and `692`, not a production registration/caller (`static-grep-proofs.txt`).

Impact: production still depends on the defective legacy JS mirror. The native Rust implementation is dead product code, so D4-D7 are latent parity defects rather than the production execution path.

### D4 — residual, major in the native port: over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` returns `[...taken.values()].flat()`, grouping selected items by top-level entry: `packages/fs/tool-fs-search/src/glob.ts:185-216`, especially `216`. Candidate Rust returns items in round-robin traversal order: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-242`, especially `239`.

Mechanical probe (`mechanical-comparison.json`) for `['a/1','a/2','a/3','b/1']`, max 3:

- oracle items: `['a/1','a/2','b/1']`
- candidate static model: `['a/1','b/1','a/2']`

The candidate file is byte-identical to fleet53, so this is conclusively residual.

### D5 — residual, critical in the native port: process execution drops timeout/abort/capture/package-binary semantics

Oracle refs:

- cancellation is `SEARCH_ABORTED` before/after spawn: `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-230`, `248-250`.
- the subprocess spec carries bounded stdout/stderr capture, `graceMs`, and `signal`: `search-core.ts:211-221`.
- the packaged `@vscode/ripgrep`/sidecar binary is resolved and launched through `subprocess.spawn`: `packages/util/ripgrep/src/index.ts:14-26`, `38-40`.

Candidate refs:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- the raw cap is checked only after unbounded process completion: `u110a/mod.rs:625-634`.
- there is no execution-signal parameter, no timeout/grace application, and no `SEARCH_ABORTED` path in `u110a/mod.rs:599-652`.

The file is byte-identical to fleet53. Latent while D3 keeps the native implementation unregistered, but still a direct oracle parity defect.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`). Mechanical probe confirms `é/*.ts` differs: oracle has no pruning argv; candidate static model adds `--glob=!**` and `--glob={é}/`.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates objectness before inspecting `type` and accepts any JSON number for `line_number` (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate `parse_record` checks `type` before object validation and requires `line_number.as_u64()` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`). Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected, contrary to the oracle.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent even with hand-supplied metadata

Oracle refs:

- copy text/copy button: `packages/client/ui-primitives/src/SearchBlock.tsx:98-103`, `177-188`, `243-250`.
- grep shown count is matched-line count: `SearchBlock.tsx:105-116`.
- collapsible per-file groups: `SearchBlock.tsx:136-155`, `177-198`, `230-240`.
- head/tail expansion and hidden-row controls: `SearchBlock.tsx:200-280`.
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`.

Candidate refs:

- `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912` renders a simple boxed flat list plus truncation/recovery text. There is no copy control, uncapped summary header, per-file collapse button, head/tail expansion control, hidden-row count, or aria-equivalent interaction.
- for grep it passes `files.len()` as `shown` (`render.rs:837-847`) while the oracle uses total matched-line count.
- metadata narrowing in `rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509` remains close, but cannot compensate for missing metadata (D1) or the simplified renderer.

`render.rs` and `cards.rs` are byte-identical to fleet53; the only nearby candidate diff is an ask-question assembly change unrelated to search cards.

### D9 — residual, critical: the legacy worker has no functional `subprocess` projection, so oracle glob/grep cannot spawn ripgrep

Oracle refs:

- `packages/fs/tool-fs-search/src/index.ts:70-71` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']`.
- `packages/fs/tool-fs-search/src/search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`.
- `packages/util/ripgrep/src/index.ts:38-40` requires `subprocess.spawn`.

Candidate refs:

- a native `subprocess` service exists: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:200-223` provides it and `659-663` registers the factory.
- `installBridgeProjections` still installs no `subprocess` projection (`rust/crates/cordis/src/js_bridge/node_worker.rs:5148-5220`). If the native service name is present, worker lookup returns a methodless empty object `{}` (`node_worker.rs:5237-5248`, especially `5246`).
- the mirrored-tool host service callback supports only `waterfall` and `workingDirectory`; every other service returns `unsupported native service projection` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:93-132`, especially `99-110`).
- exact targeted grep finds no subprocess projection or host invocation support in the JS bridge (`static-grep-proofs.txt`).

Impact/reproduction: activate the hybrid profile and invoke `glob` or `grep` with a trivial query such as pattern `*.txt` in a workspace containing a text file. There is no functional `ctx.subprocess.spawn` crossing into the oracle execute closure: depending on activation/service visibility the tool is unavailable or the execute closure receives `{}` and fails before spawning ripgrep. This remains the primary production execution blocker. The post-fleet53 agent-plane bridge does not handle `subprocess`.

### D10 — changed but residual, major: mirror/native working-directory access still bypasses worktree cleanup coordination and cancellation

Oracle refs:

- `packages/experimental/worktree/src/archive.ts:85-93` registers a `working-directory/access` listener that serializes access into a checkout being reclaimed.
- `packages/session/working-directory/src/index.ts:168-188` routes `ensure` through that waterfall with the caller signal; `index.ts:204-210` does the same for `set`.

Candidate refs:

- native `WorkingDirectoryService` has an access-waterfall primitive (`rust/crates/session/working-directory/src/units/u030c/service.rs:227-252`, `296-318`), but the legacy mirror does not use the shared service.
- the JS mirror constructs its own private `WorkingDirectoryService` in `ToolRegistryMirror::new` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:55-74`).
- invocation calls that private service with `None` instead of the tool cancellation signal for both ensure and set (`js_mirror.rs:111-127`).
- the worker projection checks a local signal before dispatch but does not pass it across `hostInvoke` (`rust/crates/cordis/src/js_bridge/node_worker.rs:3903-3925`).
- exact grep finds no production `on_access` registration outside native unit tests, and the new agent-plane bridge contains no working-directory or worktree bridge (`static-grep-proofs.txt`; `agent_plane_bridge.rs:43-68`).

Impact: basic cwd projection may work, but glob/grep directory access can enter a checkout while oracle worktree cleanup should hold the path lock, and cancellation is not propagated through the mirror path. Fleet45/fleet53 overlap is therefore changed but residual, not fixed.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding at `4e9cc501` | Status | fleet45/fleet53 overlap |
|---|---|---|---|---|
| trivial glob/grep execution through production hybrid/GPUI runtime | packaged ripgrep spawn through `ctx.subprocess.spawn` | native subprocess exists but no functional worker projection/host invocation | **fail** | residual D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | capture/mirror omit them and hard-code `None` | **fail** | residual D1 |
| session wire envelope if meta exists | root `data.meta` preserved in `tool/result` | composer preserves existing meta (`composer.rs:178-185`, `263-265`) | **pass-static** | unchanged, but end-to-end still fails due D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| production native registration/config/prompt | product registration with oracle behavior | still legacy admission; native execute functions have no production caller | **fail** | residual D3 |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | **fail** | residual D4 |
| timeout/cancellation | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep`/sidecar | host `rg`/`DSH_RG_PATH` in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| basic cwd/worktree-relative display | live session cwd and `toWorkdirRelative` display | live-session facade remains plausible statically, but runtime unproven and coordination defective | **partial/static** | changed/residual D10 |
| worktree cleanup access lock | `working-directory/access` listener coordinates `ensure`/`set` | private mirror service + worker-local listener cannot coordinate; signal dropped | **fail** | changed/residual D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` narrowing close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| fresh runtime screenshots/session events | exact binary under `/tmp/dsh54-runtime-lock` | never launched; serialized lock continuously owned by other lanes | **blocked** | runtime lock contention |

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small source excerpts, text logs, scripts, and JSON only. The runtime probe deletes its temporary workspace/home tree in `finally` whenever it actually launches; because it never launched, no product runtime payload existed here. No product source was edited; no branch was switched; no commit/push/PR occurred.
