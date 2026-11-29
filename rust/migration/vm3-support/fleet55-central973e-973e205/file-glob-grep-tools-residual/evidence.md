# fleet55 lane `file-glob-grep-tools-residual`

- Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`Render answered Ask questions in a separate native reply bubble`, commit time `2026-11-29T04:09:52-08:00`)
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: `2026-11-29T12:24Z` UTC
- Verdict: **fail**. The ten fleet54 glob/grep defects are still residual at the exact candidate. The post-fleet54 permission/model/plugin/browser/ask-question work does not repair the search-tool execution, event/wire metadata, spill recovery, worktree coordination, or GPUI search-card surfaces.
- Runtime: **blocked without launch** by the fleet serialization lock. Static and mechanical oracle evidence is decisive; no stale binary was used.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet55-runtime/build-manifest.json` names exact candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, build exit `0`, built at `2026-11-29T12:16:25.255056+00:00`. Both binaries matched the manifest exactly before launch was attempted (`binary-verification.json`):

- `dsh`: sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size `60532864`, manifest mtime `2026-11-29T12:16:25.071842+00:00`
- `dsh-gpui`: sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size `60422256`, manifest mtime `2026-11-29T12:16:25.150272+00:00`

At `2026-11-29T12:21:15Z` `/tmp/dsh55-runtime-lock` was owned by `lane=memory-base-light pid=48601 acquired=2026-11-29T12:20:13Z` (`runtime-lock-observations.json`). The exact-candidate probe was attempted at `2026-11-29T12:23:16Z` and exited with code 3 before launch because the lock was then owned by `lane=stop-click-cancel-residual pid=60989 acquired_at=2026-11-29T12:23:09.939727Z` (`runtime-summary-blocked-first-attempt.json`). A later inspection at `2026-11-29T12:24:03Z` found `lane=workspace-relaunch-autoselect-rpc pid=77843 acquired=2026-11-29T12:23:46.143239Z`; the final inspection at `2026-11-29T12:27:12Z` found `lane=memory-payload-node-attribution pid=37017 acquired=2026-11-29T12:26:09Z`. No lock was stolen, no `dsh`/GUI process launched, and no screenshot exists. `binary_built_at` is still the verified exact-candidate build time above.

## What changed since fleet54 — and why it does not close this lane

Lane-relevant blob comparison (`candidate-file-hashes.txt`, `source-identity-and-hashes.json`) shows these files are byte-identical between fleet54 `4e9cc501` and exact fleet55 candidate `973e2052`:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs`
- `rust/crates/client/ui-tool/src/units/u127a/render.rs`
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs`
- `rust/crates/client/ui-tool/src/units/u127b/cards.rs`
- `rust/crates/client/ui-tool/src/units/u127d/rows.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/cordis/src/js_bridge/node_worker.rs`
- `rust/crates/session/working-directory/src/units/u030c/service.rs`
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`
- `rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs`
- `rust/crates/core/tools/src/units/u022b/pipeline.rs`
- `rust/crates/core/tool-executor-native/src/units/u024a/mod.rs`
- `rust/crates/core/tools/src/units/u022a/mod.rs`
- `rust/crates/api/session-controller/src/units/u002/composer.rs`

Only two files in the lane-relevant set changed:

1. `rust/apps/dsh/src/desktop_remote.rs` — changed for live desktop permission presets, model provider settings, approval, and the profile event broker. The search-relevant mirrored-event body still handles only `user-questions/request` and returns null for every other event at exact candidate lines `902-946`.
2. `rust/crates/client/ui-tool/src/units/u127a/assembly.rs` — changed only for answered `ask_user_question` rows/cards. It does not alter `search_card_model` or `search_card`.

The post-fleet54 live-profile event broker therefore changes user-question plumbing, but it still does not bridge `tools/post-execute`, `subprocess`, `spillStore`, or `working-directory/access`. The browser/model/plugin/theme changes do not touch the glob/grep implementation or search-card renderer.

## Defects at exact candidate `973e2052`

### D1 — residual, critical: JS tool mirror drops `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- glob declares `isConcurrencySafe`, `output.presentationMeta`, `presentCall`, and `presentResult`: `packages/fs/tool-fs-search/src/glob.ts:336-369`.
- grep declares `output.presentationMeta`, `presentCall`, and `presentResult`: `packages/fs/tool-fs-search/src/grep.ts:319-343`.
- oracle pipeline invokes `presentationMeta` and puts `meta` on successful results: `packages/core/tools/src/pipeline.ts:557-588`.

Candidate refs:

- worker capture stores only schema/render facts and has no metadata/presenter/concurrency capture field: `rust/crates/cordis/src/js_bridge/node_worker.rs:3132-3142`.
- mirrored definitions hard-code `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313`.
- the native pipeline would project metadata only when `tool.output.presentation_meta` exists: `rust/crates/core/tools/src/units/u022b/pipeline.rs:911-919` (extracted in `candidate-excerpts.txt`).

Impact: glob/grep results cannot carry oracle search-card metadata or presenter/concurrency behavior. The session wire composer preserves root `data.meta` when a result already has it (`rust/crates/api/session-controller/src/units/u002/composer.rs:178-195`, `197-266`), but the production mirror never produces it.

Reproduction: activate a shipped profile, run one `glob` or `grep` call, then inspect the durable `tool/result`/`session/events` payload. Oracle expectation is a `meta` object with `shape: "paths"` or `shape: "matches"`; the mirrored definition has no projector, so that field cannot be produced.

### D2 — residual, critical: worker `tools/post-execute` listeners are isolated from the native waterfall

Oracle refs:

- glob over-cap recovery saves `glob-results.txt` and rewrites the footer in `tools/post-execute`: `packages/fs/tool-fs-search/src/glob.ts:373-385`.
- grep over-cap recovery does the same for `grep-results.txt`: `packages/fs/tool-fs-search/src/grep.ts:347-370`.
- the oracle native executor composes `new ToolExecutionPipeline(ctx)`, whose post-execute stage dispatches the Cordis waterfall: `packages/core/tool-executor-native/src/index.ts:7-35`, `packages/core/tools/src/pipeline.ts:507-511`.

Candidate refs:

- native pipeline listener vectors start empty: `rust/crates/core/tools/src/units/u022b/pipeline.rs:168-176`; post-execute dispatches only those native listeners: `pipeline.rs:462-471`.
- the native executor uses `registry.execution_pipeline()` directly: `rust/crates/core/tool-executor-native/src/units/u024a/mod.rs:46-52`; that constructor is policy-empty and returns no shared Cordis listener bridge: `rust/crates/core/tools/src/units/u022a/mod.rs:418-437`.
- worker waterfalls execute worker-local listeners and special-case only `user-questions/request` for host invocation: `rust/crates/cordis/src/js_bridge/node_worker.rs:2367-2398`.
- even after the fleet55 event-broker/profile changes, the desktop mirrored-event handler returns null for every non-`user-questions/request` event: `rust/apps/dsh/src/desktop_remote.rs:902-946`, especially `914-916`.
- exact targeted grep finds no production `tools/post-execute` or `spillStore` bridge in the JS bridge/mirror path (`static-grep-proofs.txt`).

Impact: even if a search executes, over-cap glob/grep cannot write oracle spill files or recovery locators.

Reproduction: create more than 100 files for glob (or more than 250 matching lines for grep), invoke the tool with an over-cap query, and compare the model-facing footer. Oracle expectation is a complete formatted result saved as `glob-results.txt`/`grep-results.txt` plus a retrieval locator; the candidate listener chain cannot reach the worker listener that performs that save.

### D3 — residual, major: native glob/grep remains outside the production registry

Candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains a legacy compatibility admission: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`.
- built-in factories register preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:94-105`.
- exact-candidate `git grep execute_glob|execute_grep` under production `rust/crates`/`rust/apps` finds only their definitions in `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660` and `692`, not a production registration/caller (`static-grep-proofs.txt`).
- exact-candidate dependency/reference grep finds `dsh-fs-tool-fs-search` only in its own `Cargo.toml`, not in another production crate dependency list (`static-grep-proofs.txt`).

Impact: production still depends on the defective legacy JS mirror. The native Rust implementation is dead product code, so D4-D7 are latent parity defects rather than the production execution path.

### D4 — residual, major in the native port: over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` returns `[...taken.values()].flat()`, grouping selected items by top-level entry: `packages/fs/tool-fs-search/src/glob.ts:185-216`, especially `216`. Candidate Rust returns items in round-robin traversal order: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-242`, especially `239`.

Mechanical probe (`mechanical-comparison.json`) for `['a/1','a/2','a/3','b/1']`, max 3:

- oracle items: `['a/1','a/2','b/1']`
- candidate static model: `['a/1','b/1','a/2']`

Reproduction: enable over-cap sampling and run the oracle/candidate algorithms on that skewed input, or create a workspace whose modification-time ordering has many `a/` files before `b/`; oracle page ordering groups selected paths by entry while the Rust port interleaves them.

### D5 — residual, critical in the native port: process execution drops timeout/abort/capture/package-binary semantics

Oracle refs:

- cancellation is `SEARCH_ABORTED` before/after spawn: `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-230`, `248-250`.
- the subprocess spec carries bounded stdout/stderr capture, `graceMs`, and `signal`: `search-core.ts:211-221`.
- the packaged `@vscode/ripgrep`/sidecar binary is resolved and launched through `subprocess.spawn`: `packages/util/ripgrep/src/index.ts:14-26`, `38-40`.

Candidate refs:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- the raw cap is checked only after unbounded process completion: `u110a/mod.rs:625-634`.
- there is no execution-signal parameter, no timeout/grace application, and no `SEARCH_ABORTED` path in `u110a/mod.rs:599-652`.

Reproduction: point the native executor at a search tree/command that runs longer than the 30-second tool budget or emits more than the raw-output cap, then cancel the call. Oracle terminates through the subprocess seam with bounded capture and `SEARCH_ABORTED`; the Rust port blocks in `.output()` until process exit and cannot observe the caller signal.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`). Mechanical probe confirms `é/*.ts` differs: oracle has no pruning argv; candidate static model adds `--glob=!**` and `--glob={é}/`.

Reproduction: compare `buildGlobCommand({ pattern: 'é/*.ts' })` with the candidate transcription in `rust-static-model-output.json`; the argv vectors differ exactly as above.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates objectness before inspecting `type` and accepts any JSON number for `line_number` (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate `parse_record` checks `type` before object validation and requires `line_number.as_u64()` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`). Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected, contrary to the oracle parser.

Reproduction: feed `42\n`, a match with `line_number: 1.5`, and a match with `line_number: -2` to the oracle parser and the exact Rust transcription. `mechanical-comparison.json` records three mismatches.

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

Reproduction: hand-construct valid grep metadata with two files and multiple matches per file, then compare the oracle card and GPUI card. Oracle shows a summary with matched-line count, copy control, collapsible file groups, and head/tail expansion; the candidate shows only a fixed-height flat list and reports file count as the grep shown count.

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

Impact/reproduction: activate the hybrid profile and invoke `glob` or `grep` with a trivial query such as pattern `*.txt` in a workspace containing a text file. There is no functional `ctx.subprocess.spawn` crossing into the oracle execute closure: depending on activation/service visibility the tool is unavailable or the execute closure receives `{}` and fails before spawning ripgrep. This remains the primary production execution blocker. The post-fleet54 agent-plane/event-broker work does not handle `subprocess`.

### D10 — changed but residual, major: mirror/native working-directory access still bypasses worktree cleanup coordination and cancellation

Oracle refs:

- `packages/experimental/worktree/src/archive.ts:85-93` registers a `working-directory/access` listener that serializes access into a checkout being reclaimed.
- `packages/session/working-directory/src/index.ts:168-188` routes `ensure` through that waterfall with the caller signal; `index.ts:204-210` does the same for `set`.

Candidate refs:

- native `WorkingDirectoryService` has an access-waterfall primitive (`rust/crates/session/working-directory/src/units/u030c/service.rs:227-252`, `296-318`, `331-363`, `486-512`), but the legacy mirror does not use the shared service.
- the JS mirror constructs its own private `WorkingDirectoryService` in `ToolRegistryMirror::new` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:55-74`).
- invocation calls that private service with `None` instead of the tool cancellation signal for both ensure and set (`js_mirror.rs:111-127`).
- the worker projection checks a local signal before dispatch but does not pass it across `hostInvoke` (`rust/crates/cordis/src/js_bridge/node_worker.rs:3903-3925`).
- exact grep finds no production `working-directory/access` bridge in the worker/agent-plane path; the agent-plane bridge handles `mirror/snapshot`, `credentials/*`, `agents`, and `subagents` only (`agent_plane_bridge.rs:43-68`, `326-377`; `static-grep-proofs.txt`).

Impact: basic cwd projection may work, but glob/grep directory access can enter a checkout while oracle worktree cleanup should hold the path lock, and cancellation is not propagated through the mirror path. Fleet45/fleet53/fleet54 overlap is therefore changed but residual, not fixed.

Reproduction: archive a session whose worktree is being reclaimed, then invoke glob/grep or otherwise call `workingDirectory.ensure`/`set` through the legacy mirror while cleanup is inside `exclusiveCheckout`. Oracle access is held behind the worktree listener and remains cancellable; candidate access goes to the private mirror service with no worker listener composition and no propagated signal.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding | Verdict | Classification |
|---|---|---|---|---|
| trivial glob/grep execution through production hybrid/GPUI runtime | packaged ripgrep spawn through `ctx.subprocess.spawn` | native subprocess exists but no functional worker projection/host invocation | **fail** | residual D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | capture/mirror omit them and hard-code `None` | **fail** | residual D1 |
| session wire envelope if meta exists | root `data.meta` preserved in `tool/result` | composer preserves existing meta (`composer.rs:178-195`, `263-265`) | **pass-static** | unchanged, but end-to-end still fails due D1 |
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
| fresh runtime screenshots/session events | exact binary under `/tmp/dsh55-runtime-lock` | never launched; serialized lock continuously owned by other lanes | **blocked** | runtime lock contention |

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small source excerpts, text logs, scripts, and JSON only. The runtime probe deletes its temporary workspace/home tree in `finally` whenever it actually launches; because it never launched, no product runtime payload existed here. No product source was edited; no branch was switched; no commit/push/PR occurred.
