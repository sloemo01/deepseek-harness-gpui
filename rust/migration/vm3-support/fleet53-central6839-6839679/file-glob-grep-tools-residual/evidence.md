# fleet53 `file-glob-grep-tools-residual` evidence

Validation lane: `file-glob-grep-tools-residual`  
Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (`gpui-rust-rewrite` direct central snapshot)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/file-glob-grep-tools-residual`

## Freshness, mutation discipline, and runtime serialization

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`
- Manifest candidate: exactly `6839679c8d6163bd9a392e397c242a1b385b661f`; build time `2026-11-29T10:56:56.692688+00:00`, build exit `0`.
- Verified `/Users/devin/dsh-fleet53-runtime/dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size `59119360`, mtime `2026-11-29T10:56:56+00:00` — exact manifest match.
- Verified `/Users/devin/dsh-fleet53-runtime/dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size `59335328`, mtime `2026-11-29T10:56:56+00:00` — exact manifest match.
- Static inspection used only `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path`; no branch was switched and no product source was edited.
- First runtime-serialization attempt at `2026-11-29T11:05:05Z` did **not** launch because `/tmp/dsh53-runtime-lock` was held by `right-sidebar-start-cards-residual` pid `50074`. The probe exited `3` before spawning any `dsh` process (`runtime-summary-blocked-first-attempt.json`, `runtime-evidence-blocked-first-attempt.jsonl`). The lock was not stolen.
- A fair retry watcher (`runtime_lock_retry.sh`) inspects the lock at most once per minute and launches only if the directory is absent. Final runtime disposition is amended below if a retry acquired the lock.
- No cargo build, broad test suite, dependency installation, commit, push, PR, or extra worktree was performed.

## Exact-candidate change screen relative to fleet45

`candidate-file-hashes.txt` compares fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` with exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f`:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` is byte-identical (`1fd502c523d80bed1108e505a33b746fee25888ecc9bc8081e109fe578c71ace` in both). Therefore the native search algorithm defects D4-D7 did not receive a candidate fix.
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs` is byte-identical; `render.rs` changed only outside the search-card body (diff adds focus/keyboard handling elsewhere and removes shimmer), so D8 remains unchanged in substance.
- `js_mirror.rs`, `node_worker.rs`, inventory, and web backend changed materially. The important behavioral deltas are: a scoped waterfall host path exists only for `user-questions/request`; native subprocess and working-directory implementations are more complete; the narrow web-backend glob/grep hand registration disappeared. None of those changes repairs the search-tool mirror defects below.

## Mechanical oracle comparison

Commands and raw outputs: `commands.log`, `probe-oracle.ts`, `probe-rust-static-model.py`, `oracle-probe-output.json`, `rust-static-model-output.json`, `mechanical-comparison.json`. The Rust static model is a faithful small transcription of byte-identical exact-candidate `u110a`; no cargo build was run.

| case | oracle | exact-candidate Rust behavior | equal? |
|---|---|---|---|
| over-cap sample `['a/1','a/2','a/3','b/1']`, max 3 | `['a/1','a/2','b/1']` | `['a/1','b/1','a/2']` | no |
| glob `é/*.ts` argv | no directory-pruning pair | adds `--glob=!** --glob={é}/` | no |
| malformed scalar NDJSON `42` | error `a record is not an object` | silently successful empty match list | no |
| line number `1.5` | accepted as JSON number | rejected: no line number | no |
| line number `-2` | accepted as JSON number | rejected: no line number | no |

## Defect register at exact candidate

### D1 — residual, critical: the JS tool mirror drops `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:338` declares `isConcurrencySafe`; `glob.ts:349-352` projects `presentationMeta`; `glob.ts:368-369` installs call/result presenters.
- `packages/fs/tool-fs-search/src/grep.ts:298` declares `isConcurrencySafe`; `grep.ts:323-324` projects `presentationMeta`; `grep.ts:342-343` installs presenters.
- `packages/fs/tool-fs-search/src/presentation.ts:130-164` creates the `matches`/`paths` metadata shapes.

Candidate refs:

- The worker capture only serializes name/description/parameters/output schema/timeout/defer/render presence: `rust/crates/cordis/src/js_bridge/node_worker.rs:2979-2989`. It does not capture `presentationMeta`, `isConcurrencySafe`, `presentCall`, or `presentResult` even as facts/callback capabilities.
- The mirror definition hard-codes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313`.
- Native result construction only emits metadata when that field exists: `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919`.
- The wire composer would preserve an existing meta object at root `data.meta` (`rust/crates/api/session-controller/src/units/u002/composer.rs:197-267`, especially `263-265`), but the mirrored definition never supplies one.

Impact: successful glob/grep results cannot carry the oracle search-card metadata or presenter behavior in the production hybrid/GPUI path. This is a wire/results/presentation defect independent of UI rendering.

### D2 — residual, critical: `tools/post-execute` listeners in the JS worker remain isolated from the native waterfall

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:373-385` saves complete over-cap paths as `glob-results.txt` and rewrites the footer.
- `packages/fs/tool-fs-search/src/grep.ts:347-370` saves complete over-cap matches as `grep-results.txt` and rewrites the footer.

Candidate refs:

- Worker event listeners are worker-local (`node_worker.rs:2285-2302`). Worker waterfalls execute local listeners and only special-case `user-questions/request` for a host call (`node_worker.rs:2337-2398`).
- The desktop mirrored-event handler accepts only `user-questions/request` and returns null for every other event: `rust/apps/dsh/src/desktop_remote.rs:853-898`, especially `858-866`.
- Exact-candidate grep finds no `tools/post-execute` bridge path in `rust/crates/cordis/src/js_bridge` or the core pipeline (`static-grep-proofs.txt`).
- `spillStore` has no bridge projection in `installBridgeProjections` (`node_worker.rs:4973-5060`); exact grep finds no `spillStore` in the JS bridge. Native spill exists, but cannot be invoked by the oracle closure through the worker.

Impact: over-cap searches cannot produce oracle spill files or recovery locators even if execution otherwise works.

### D3 — changed but residual, major: native glob/grep remains outside the production registry; the former narrow web hand-registration is gone

Candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains an explicit legacy compatibility admission: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`.
- Built-in factories register preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:95-104`.
- Exact-candidate `git grep execute_glob\|execute_grep` finds only their definitions in `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660` and `692` — no production caller or registration (`static-grep-proofs.txt`).

Fleet45 overlap: changed/residual. Fleet45 found a narrow hand registration in `rust/apps/web/src/backend.rs`; at this candidate that hand registration is gone, so the native implementation is now completely unreferenced by application code. Production still depends on the legacy JS mirror, making D1/D2/D9/D10 the user-visible execution path. This is not a fix.

### D4 — residual, major in the native port: over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` groups round-robin selections by top-level entry before returning (`packages/fs/tool-fs-search/src/glob.ts:185-216`, especially `216`). Exact-candidate Rust returns `(key,path)` pairs in round-robin traversal order (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242`, especially `239`). Mechanical outputs differ byte-for-byte. The file is byte-identical to fleet45, so this is conclusively residual.

### D5 — residual, critical in the native port: process execution drops timeout/abort/capture/package-binary semantics

Oracle refs:

- `packages/fs/tool-fs-search/src/search-core.ts:203-205` and `248-250` classify cancellation as `SEARCH_ABORTED`.
- `search-core.ts:211-221` passes `exec.signal`, bounded stdout/stderr capture, and grace to the subprocess seam.
- `packages/util/ripgrep/src/index.ts:14-26` resolves the packaged `@vscode/ripgrep`/sidecar; `index.ts:38-40` launches through `subprocess.spawn`.

Candidate refs:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- `u110a/mod.rs:625-634` applies the raw-output cap only after unbounded process completion.
- `caps.timeout_ms`/`grace_ms` are stored but unused; there is no execution-signal parameter and no `SEARCH_ABORTED` path.

The file is byte-identical to fleet45. The defect is latent while the native implementation is unregistered (D3), but remains a direct oracle parity defect in the Rust port.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`u110a/mod.rs:118-125`). The mechanical probe confirms `é/*.ts` differs.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates objectness before inspecting `type` and accepts any JSON number for `line_number` (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate `parse_record` checks `type` before object validation and requires `line_number.as_u64()` (`u110a/mod.rs:385-403`). Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent even with hand-supplied metadata

Oracle refs:

- copy text/copy button: `packages/client/ui-primitives/src/SearchBlock.tsx:98-103`, `243-250`.
- grep shown count is matched-line count: `SearchBlock.tsx:105-116`.
- collapsible per-file groups: `SearchBlock.tsx:136-155`, `230-240`.
- head/tail expansion and hidden-row controls: `SearchBlock.tsx:177-280`.
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`.

Candidate refs:

- `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912` renders a simple boxed flat list plus truncation/recovery text. There is no copy control, uncapped summary header, per-file collapse button, head/tail expansion control, hidden-row count, or aria-equivalent interaction.
- For grep it passes `files.len()` as `shown` (`render.rs:837-847`) while the oracle uses total matched-line count.
- Metadata narrowing in `rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509` remains close, but cannot compensate for missing metadata (D1) or the simplified renderer.

`render.rs` changed after fleet45 only outside this search-card body; the search-card defect is residual.

### D9 — residual, critical: the legacy worker has no functional `subprocess` projection, so oracle glob/grep execution cannot spawn ripgrep

Oracle refs:

- `packages/fs/tool-fs-search/src/index.ts:70-71` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']`.
- `packages/fs/tool-fs-search/src/search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`.
- `packages/util/ripgrep/src/index.ts:38-40` requires `subprocess.spawn`.

Candidate refs:

- Native `subprocess` does exist now: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:208-210` provides `subprocess` and `659-663` registers the factory.
- But `installBridgeProjections` still installs no `subprocess` projection (`node_worker.rs:4973-5060`). If the native service name is present, worker lookup returns a methodless empty object `{}` (`node_worker.rs:5084-5087`).
- The mirrored-tool host service callback supports only `waterfall` and `workingDirectory`; every other service returns `unsupported native service projection` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:93-132`, especially `99-110`).
- Exact grep finds no subprocess projection or host invocation support in the JS bridge (`static-grep-proofs.txt`).

Impact/reproduction: activate the hybrid profile and invoke `glob` or `grep` with a trivial query such as pattern `*.txt` in a workspace containing a text file. The oracle execute closure reaches `spawnRipgrep` with `ctx.subprocess` either undefined or `{}` and fails before spawning ripgrep because `subprocess.spawn` is not a function. This is the primary production execution blocker.

### D10 — changed but residual, major: mirror/native working-directory access still bypasses worktree cleanup coordination and cancellation

Oracle refs:

- `packages/experimental/worktree/src/archive.ts:85-93` registers a `working-directory/access` listener that serializes access into a checkout being reclaimed.
- `packages/session/working-directory/src/index.ts:168-188` routes `ensure` through that waterfall with the caller signal; `index.ts:204-210` does the same for `set`.

Candidate refs:

- Native `WorkingDirectoryService` now does contain an access-waterfall primitive (`rust/crates/session/working-directory/src/units/u030c/service.rs:227-252`, `296-318`). That is new infrastructure since fleet45, but it is not integrated into the legacy worker path.
- The JS mirror still constructs its own private `WorkingDirectoryService` in `ToolRegistryMirror::new` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:55-74`).
- Invocation calls that private service with `None` instead of the tool cancellation signal for both ensure and set (`js_mirror.rs:111-127`).
- The worker projection checks a local signal before dispatch but does not pass it across `hostInvoke` (`node_worker.rs:3754-3767`).
- The oracle worktree listener would be a worker-local `ctx.on` listener; it is never inserted into the private native service's listener list. Exact grep finds no production `on_access` registration outside the native unit tests (`static-grep-proofs.txt`).

Impact: basic cwd projection may work, but glob/grep directory access can enter a checkout while oracle worktree cleanup should hold the path lock, and cancellation is not propagated through the mirror path. Fleet45 overlap is therefore changed but residual, not fixed.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding at `6839679c` | Status | fleet45 overlap |
|---|---|---|---|---|
| trivial glob/grep execution through production hybrid/GPUI runtime | packaged ripgrep spawn through `ctx.subprocess.spawn` | native subprocess exists but no functional worker projection/host invocation | **fail** | residual D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | mirror hard-codes all to `None`; capture omits them | **fail** | residual D1 |
| session wire envelope if meta exists | root `data.meta` preserved in `tool/result` | composer preserves existing meta correctly | **pass-static** | unchanged, but end-to-end still fails due D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; spillStore not projected | **fail** | residual D2 |
| production native registration/config/prompt | product registration with oracle behavior | still legacy admission; native execute functions have no production caller; narrow web hand registration removed | **fail** | changed/residual D3 |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | **fail** | residual D4 |
| timeout/cancellation | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep`/sidecar | host `rg`/`DSH_RG_PATH` in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| basic cwd/worktree-relative display | live session cwd and `toWorkdirRelative` display | live-session facade remains plausible statically, but runtime unproven and coordination defective | **partial/static** | changed/residual D10 |
| worktree cleanup access lock | `working-directory/access` listener coordinates `ensure`/`set` | private mirror service + worker-local listener cannot coordinate; signal dropped | **fail** | changed/residual D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` narrowing close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| fresh runtime screenshots/session events | exact binary under `/tmp/dsh53-runtime-lock` | never launched; serialized lock continuously owned by other lanes | **blocked** | runtime lock contention |

## Runtime disposition

Runtime evidence is **blocked by fleet serialization**, not by a product measurement. The first attempt exited before launch because the serialized lock was owned by another lane. The fair retry watcher inspected once per minute at `11:08:44Z`, `11:09:44Z`, and `11:10:44Z` and found continuous ownership by other lanes; an additional inspection at `11:11:10Z` also found it held. The watcher was stopped deliberately at `11:11:15Z` to avoid unbounded waiting (`runtime-lock-retry.log`). No `dsh` product process was launched, no screenshot exists, no lock was stolen, and no stale binary was used. Binary freshness is nevertheless established from the exact-candidate manifest hashes above; `binary_built_at` is the fresh build time `2026-11-29T10:56:56.692688+00:00`.

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small source excerpts, text logs, scripts, and JSON only. The runtime probe deletes its temporary workspace/home tree in `finally` whenever it actually launches. No product source was edited; no branch was switched; no commit/push/PR occurred.
