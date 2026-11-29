# fleet44 lane `file-glob-grep-tools-residual`

Candidate under validation: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`central26c6` integration). TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged from fleet40 for the files used here). Rust source was read only through `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:path`; no product file, branch, commit, PR, or worktree was modified.

## Verdict

**Fail.** All eight fleet40 glob/grep defects that remain applicable are still residual at the exact candidate. Two additional static wire/worktree defects were identified. Runtime interaction was blocked by the mandatory fleet runtime lock, but runtime evidence is not necessary to prove the failures: the candidate source mechanically lacks the service and event wiring required for successful oracle-equivalent `glob`/`grep` execution, metadata, recovery, and presentation.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet44-runtime/build-manifest.json` is present and exact: `candidate_commit=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`, `central_commit=26c6a2164e6d1a6b3c4324738349bd3e89f5338b`, `built_at=2026-11-29T05:19:43.209565+00:00`.
- Verified hashes exactly match the manifest (`binary-verification.txt`): `dsh` sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, `dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`.
- Verification timestamp: `2026-11-29T05:20:59Z`.
- `/tmp/dsh44-runtime-lock` remained owned by other lanes during the measurement window (`runtime-lock-log.txt`). This lane never stole the lock and never launched a `dsh`/GUI process. Consequently no launch time, screenshot time, runtime session events, or screenshots are claimed, and the structured `binary_built_at` field is empty as required for a static-only/blocked runtime lane.

## What changed since fleet40

`candidate-fleet40-file-hashes.txt` compares exact file hashes. Important unchanged files:

- `rust/crates/core/tools/src/units/u022a/js_mirror.rs` — byte-identical to fleet40.
- `rust/crates/core/tools/src/units/u022b/pipeline.rs` — byte-identical.
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` — byte-identical.
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs` — byte-identical.

`node_worker.rs`, `render.rs`, `inventory.rs`, and `u093a/mod.rs` did change, but inspection of the exact candidate shows the relevant defects remain: no `presentationMeta` capture/projection, no subprocess or spillStore projection, no post-execute bridge, no native `tool-fs-search` factory, and no oracle-equivalent search card interactions. The render diff is unrelated shimmer work; `search_card` remains materially the same.

## Mechanical probes

Artifacts:

- `probe-oracle.ts`, `oracle-probe-output.json`, empty `oracle-probe-stderr.txt`
- `probe-rust-static-model.py`, `rust-static-model-output.json`
- exact source excerpts: `candidate-excerpts.txt`, `candidate-bridge-service-excerpts.txt`, `oracle-inject-excerpt.txt`, `oracle-worktree-archive-excerpt.txt`

Key mechanical mismatches reproduced at this candidate:

1. Over-cap sample `['a/1','a/2','a/3','b/1']`, cap 3:
   - oracle `sampleAcrossTopLevel`: `['a/1','a/2','b/1']`
   - Rust transcription: `['a/1','b/1','a/2']`
2. Unicode glob `é/*.ts`:
   - oracle argv starts `['--files','--glob=é/*.ts', ...]` with no pruning pair because JS `\w` is ASCII-only.
   - Rust model starts `['--files','--glob=!**','--glob={é}/','--glob=é/*.ts', ...]` because `char::is_alphanumeric` includes Unicode.
3. malformed `rg --json` scalar `42`:
   - oracle error: `grep received malformed ripgrep --json output (a record is not an object)`
   - Rust model: successful empty match list.
4. line number `1.5` or `-2`:
   - oracle accepts the JSON number.
   - Rust rejects it because `as_u64()` accepts only nonnegative integers.

## Defect register at exact candidate

### D1 — residual, critical: JS tool mirror drops `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:348-352` projects `{ shape:'paths', paths, truncated, total }` through `output.presentationMeta`; `glob.ts:338` declares `isConcurrencySafe: () => true`; `glob.ts:368-369` registers presenters.
- `packages/fs/tool-fs-search/src/grep.ts:323-324` projects `{ shape:'matches', files, truncated, total }`; `grep.ts:342-343` registers presenters.
- `packages/fs/tool-fs-search/src/presentation.ts:46-62` defines the persisted meta payload; `presentation.ts:196-210` is the replay narrowing source.

Candidate refs:

- Worker capture serializes only `callbackId`, `name`, `description`, `parameters`, `outputSchema`, `timeoutMs`, `deferLoading`, and `hasRender`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2243-2251`.
- `JsToolCapture` has no presentation-meta/presenter/concurrency fields: `rust/crates/cordis/src/js_bridge/mod.rs:397-408`.
- The mirror constructs `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:279-289`.
- The native pipeline can populate `tool/result.meta` only from `tool.output.presentation_meta`: `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919`.

Impact: even a successful legacy-JS `glob`/`grep` result cannot carry the oracle search metadata; replay/UI derivation necessarily loses the search card. Concurrency also fails closed to exclusive scheduling.

Reproduction: invoke a successful `glob` or `grep` through the hybrid registry and inspect the settled `tool/result` event; `meta` is absent rather than the oracle shape.

### D2 — residual, critical: `tools/post-execute` listeners in the JS worker are isolated from the native waterfall

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:373-385` saves complete over-cap paths as `glob-results.txt` and rewrites the footer.
- `packages/fs/tool-fs-search/src/grep.ts:347-370` saves complete over-cap matches as `grep-results.txt` and rewrites the footer.

Candidate refs:

- Worker `ctx.on` listeners are stored only in worker-local `lifecycleListeners`: `rust/crates/cordis/src/js_bridge/node_worker.rs:1689`, `1717-1734`.
- Worker `ctx.waterfall` invokes only `workerEvents.waterfall`: `node_worker.rs:4762-4764`.
- Host push events recognize only `agents/snapshot`, `subagents/snapshot`, and `webUpgradeSocket`: `node_worker.rs:2027-2032`.
- `git grep` found no bridge path that invokes worker `tools/post-execute` listeners from `rust/crates/core/tools/src/units/u022b/pipeline.rs`.

Impact: over-cap searches cannot produce the oracle spill file or recovery locator even if execution otherwise works.

### D3 — residual, critical: native `tool-fs-search` is still dead code and the runtime is explicitly legacy-admitted

Candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains an explicit `LegacyAdmission`: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:450-453`.
- `register_builtin_factories` registers preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:99-107`.
- Exact-candidate grep finds `execute_glob`/`execute_grep` only inside `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs`, not in production registration.

Impact: the native port is not the production surface; production depends on the incomplete JS bridge.

### D4 — residual, major: native over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` groups round-robin selections by top-level entry before returning (`packages/fs/tool-fs-search/src/glob.ts:185-216`). Rust returns `(key,path)` pairs in round-robin traversal order (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242`, especially `239`). Mechanical outputs above differ byte-for-byte.

### D5 — residual, critical in the native port: process execution drops timeout/abort/capture/package-binary semantics

Oracle refs:

- `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-231`, `248-250` classify cancellation as `SEARCH_ABORTED`.
- `search-core.ts:211-221` passes `exec.signal`, bounded stdout/stderr capture, and grace to the subprocess seam.
- `packages/util/ripgrep/src/index.ts:14-26`, `38-40` resolve and launch the packaged `@vscode/ripgrep` binary.

Candidate refs:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- `u110a/mod.rs:625-634` applies the raw-output cap only after unbounded process completion.
- `caps.timeout_ms`/`grace_ms` are stored but not used by `run_ripgrep`; there is no execution signal parameter and no `SEARCH_ABORTED` path.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`). Mechanical probe confirms `é/*.ts` differs.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Candidate `parse_record` checks `type` before validating that the record is an object and requires `line_number.as_u64()`: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`. Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected, unlike the oracle.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent even with hand-supplied metadata

Oracle refs:

- copy text and copy button: `packages/client/ui-primitives/src/SearchBlock.tsx:91-103`, `243-250`.
- grep shown count is matched-line count: `SearchBlock.tsx:105-116`.
- collapsible per-file groups: `SearchBlock.tsx:136-155`, `230-240`.
- head/tail expansion and hidden-row controls: `SearchBlock.tsx:177-220`, `260-275`.
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`.

Candidate refs:

- `rust/crates/client/ui-tool/src/units/u127a/render.rs:771-909` renders only a simple boxed flat list plus truncation/recovery text; there is no copy control, uncapped summary header, per-file collapse button, head/tail expansion control, hidden-row count, or aria-equivalent interaction.
- For grep it passes `files.len()` as `shown` (`render.rs:838-846`) while the oracle uses total matched-line count.
- The narrowing layer itself is close (`rust/crates/client/ui-tool/src/units/u127a/cards.rs:461-510`), but cannot compensate for missing metadata (D1) or the simplified renderer.

### D9 — new lane finding, critical: the legacy worker has no functional `subprocess` projection, so oracle `glob`/`grep` execution cannot spawn ripgrep

Oracle refs:

- `packages/fs/tool-fs-search/src/index.ts:70-71` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']`.
- `packages/fs/tool-fs-search/src/search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`.
- `packages/util/ripgrep/src/index.ts:38-40` requires `subprocess.spawn`.

Candidate refs:

- `installBridgeProjections` installs projections for tools, systemPrompt, sessionProjections, workingDirectory, connection, webServer, llm, approval, loader, agents, and subagents, but not `subprocess`: `rust/crates/cordis/src/js_bridge/node_worker.rs:3952-4005`.
- If `subprocess` is present only as a native service name, lookup returns an empty object (`{}`), not a spawn-capable service: `node_worker.rs:4030-4042`. If the name is absent, lookup is `undefined`. Either way `subprocess.spawn` is not a function.
- No `makeSubprocessProjection` or host invocation support exists in the exact candidate (`git grep subprocess` in the JS bridge finds no projection).

Impact: the production legacy-admitted `glob`/`grep` tool body cannot successfully execute a search through the oracle closure. This is more fundamental than D1/D2 and would produce a launch-failure tool result even for trivial `*.txt` searches. Fleet40 did not isolate this defect because runtime never reached tool execution; it pre-existed but is classified here as **new** relative to the fleet40 register.

Reproduction: activate the hybrid headless profile and ask for `glob`/`grep` (or invoke the mirrored tool directly). The legacy execute closure reaches `spawnRipgrep` with an empty/undefined subprocess object and fails before spawning `rg`.

### D10 — new lane finding, major: mirror working-directory access is a private service instance, so worktree cleanup/access coordination is bypassed

Oracle refs:

- `packages/experimental/worktree/src/archive.ts:85` registers a `working-directory/access` listener; the package README states this blocks `ensure`/`set` into a checkout while cleanup holds the path lock.
- `packages/session/working-directory/src/index.ts:169`, `205` route `ensure`/`set` through that waterfall.

Candidate refs:

- The JS mirror constructs its own `WorkingDirectoryService` in `ToolRegistryMirror::new`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:49-64`.
- Invocation supports only that private service's `ensure`/`set`: `js_mirror.rs:91-112`.
- Worker `workingDirectory.ensure` host-invokes that mirror path: `rust/crates/cordis/src/js_bridge/node_worker.rs:2808-2814`.
- Exact-candidate `git grep` finds no production `.on_access` registration outside tests, and worker `ctx.on('working-directory/access')` listeners are worker-local (`node_worker.rs:1689-1734`).

Impact: basic cwd projection can still follow session events because the mirror adapts the live agent/session, so this is not a simple cwd-display failure. The defect is coordination/cancellation: a glob/grep `ensure` can enter a worktree while the oracle worktree cleanup path lock should hold or reject that access, and the invocation does not propagate the tool's cancellation signal into `ensure`/`set` (`None` is passed at `js_mirror.rs:97`, `106`).

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding | Status | fleet40 overlap |
|---|---|---|---|---|
| trivial glob/grep execution through production hybrid runtime | packaged ripgrep spawn through `ctx.subprocess.spawn` | no functional subprocess bridge/projection | **fail** | new D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror hard-codes `presentation_meta: None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | hard-coded `None` in native mirror | **fail** | residual D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; no spillStore projection either | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; no spillStore projection either | **fail** | residual D2 |
| native registration/config/prompt | unconditional native product registration | explicit legacy admission; no native factory | **fail** | residual D3 |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | **fail** | residual D4 |
| timeout/cancellation | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep` | host `rg`/`DSH_RG_PATH` in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| basic cwd/worktree-relative display | live session cwd and `toWorkdirRelative` display | live-session facade makes basic path projection plausible, but runtime unproven; coordination defective | **partial/static** | new D10 |
| worktree cleanup access lock | `working-directory/access` listener coordinates `ensure`/`set` | private mirror service and worker-local listeners cannot coordinate | **fail** | new D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` narrowing close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| runtime screenshots/session events | fresh exact binary under lock | lock never acquired; no launch/screenshot claimed | **blocked** | runtime blocked in this lane |

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small text/JSON/probe excerpts only. Temporary `/tmp/candidate-u110a.rs` and `/tmp/candidate-*.txt` files are outside the artifact scope and may be removed; no lane temp home/workspace was created because no runtime launch occurred.
