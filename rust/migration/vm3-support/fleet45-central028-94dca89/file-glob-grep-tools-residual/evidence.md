# fleet45 `file-glob-grep-tools-residual` evidence

Validation lane: `file-glob-grep-tools-residual`  
Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`central028` integration validation head)  
Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/file-glob-grep-tools-residual`

## Freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Manifest `candidate_commit` and `validation_head`: exact candidate `94dca89161d346718661593dcac0d0b06be36273`
- Manifest built at: `2026-11-29T06:01:22.763363+00:00`
- Verified `/Users/devin/dsh-fleet45-runtime/dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size `59586688`, mtime `2026-11-29T06:01:22` local; exact manifest match.
- Verified `/Users/devin/dsh-fleet45-runtime/dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size `58362464`, mtime `2026-11-29T06:01:22` local; exact manifest match.
- First serialized-runtime probe attempt at `2026-11-29T06:06:14Z` did **not** launch because `/tmp/dsh45-runtime-lock` was already owned by `memory-payload-node-attribution` pid `8597`.
- Recheck at `2026-11-29T06:08:52Z`: lock owned by `memory-base-light` pid `13468`.
- Recheck at `2026-11-29T06:11:07Z`: lock owned by `right-sidebar-start-cards-residual` pid `13688`.
- The lock was never stolen. Unless a later section supersedes this, no lane runtime events or screenshots are claimed: `launch_at=null`, `screenshot_at=null`.
- Harness procedure note: `dsh --help` was invoked once outside the lock while identifying CLI shape. It exited after printing usage and did not start desktop-host/GPUI/workspace/model state; no evidence depends on it. This is recorded in `commands.log` as a lane harness error, not product evidence.

## Exact-candidate change screen relative to fleet44

Relevant-file hashes are in `candidate-file-hashes.txt`. These files are byte-identical between fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and fleet45 exact candidate `94dca89161d346718661593dcac0d0b06be36273`:

- `rust/crates/cordis/src/js_bridge/node_worker.rs`
- `rust/crates/cordis/src/js_bridge/mod.rs`
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/core/tools/src/units/u022b/pipeline.rs`
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs`
- `rust/crates/client/ui-tool/src/units/u127a/render.rs`
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs`
- `rust/apps/web/src/backend.rs` (fleet44/fleet45 hash equality recorded in `web-backend-native-search-excerpts.txt`)

Only `rust/crates/boot/app-boot/src/units/u093a/mod.rs` changed among the originally relevant files, and the diff is test-only additions around remote approval; `register_builtin_factories` at exact candidate lines 99-108 still registers no `tool-fs-search` factory. Therefore the wave26/central028 visual-parity landing did **not** repair this lane's search-card or bridge defects.

## Mechanical oracle comparison

`probe-oracle.ts` was executed against the TypeScript oracle with tsx. `probe-rust-static-model.py` is a small faithful transcription of exact candidate `u110a` only (no cargo build, per constraint). Combined output is `mechanical-comparison.json`; raw outputs are `oracle-probe-output.json` and `rust-static-model-output.json`.

| case | oracle | exact-candidate Rust behavior | equal? |
|---|---|---|---|
| over-cap sample `['a/1','a/2','a/3','b/1']`, max 3 | `['a/1','a/2','b/1']` | `['a/1','b/1','a/2']` | no |
| glob `é/*.ts` argv prefix | `['--files','--glob=é/*.ts', ...]` (no directory-pruning pair) | `['--files','--glob=!**','--glob={é}/','--glob=é/*.ts', ...]` | no |
| malformed scalar NDJSON `42` | error `a record is not an object` | silently successful empty match list | no |
| line number `1.5` | accepted as JSON number | rejected: no line number | no |
| line number `-2` | accepted as JSON number | rejected: no line number | no |

## Defect register at exact candidate

### D1 — residual, critical: JS tool mirror drops `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:338` declares `isConcurrencySafe: () => true`.
- `packages/fs/tool-fs-search/src/glob.ts:349-352` projects `{ shape:'paths', paths, truncated, total }` through `output.presentationMeta`.
- `packages/fs/tool-fs-search/src/glob.ts:368-369` registers `presentCall`/`presentResult`.
- `packages/fs/tool-fs-search/src/grep.ts:323-324` projects `{ shape:'matches', files, truncated, total }`; `grep.ts:342-343` registers presenters.
- `packages/fs/tool-fs-search/src/presentation.ts:46-62` defines the persisted meta payload; `presentation.ts:196-210` is the replay narrowing source.
- `packages/core/session/src/types.ts:378-400` puts optional tool-private `meta` at the root of durable `tool/result` event data.

Candidate refs (`candidate-excerpts.txt`):

- Worker capture serializes only `callbackId`, `name`, `description`, `parameters`, `outputSchema`, `timeoutMs`, `deferLoading`, and `hasRender`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2243-2251`.
- `JsToolCapture` has no presentation-meta/presenter/concurrency fields: `rust/crates/cordis/src/js_bridge/mod.rs:397-408`.
- Mirror construction hard-codes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:279-289`.
- The native pipeline can populate `tool/result.meta` only from `tool.output.presentation_meta`: `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919`.

Impact: even a successful legacy-JS `glob`/`grep` result cannot carry oracle search metadata in the settled durable/wire `tool/result`; replay/UI derivation loses the search card. Concurrency fails closed to exclusive scheduling.

Reproduction: invoke successful `glob` or `grep` through the hybrid registry and inspect the settled `tool/result` event; root `data.meta` is absent rather than the oracle shape.

Wire note: the Rust session composer itself preserves meta correctly when one exists (`rust/crates/api/session-controller/src/units/u002/composer.rs:174-181`, `200-204`, `259-260`, `422-431`). The end-to-end wire failure is caused by production of `None` upstream, not by the envelope dropping an existing field.

### D2 — residual, critical: `tools/post-execute` listeners in the JS worker are isolated from the native waterfall

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:373-385` saves complete over-cap paths as `glob-results.txt` and rewrites the footer.
- `packages/fs/tool-fs-search/src/grep.ts:347-370` saves complete over-cap matches as `grep-results.txt` and rewrites the footer.

Candidate refs:

- Worker `ctx.on` listeners are stored only in worker-local `lifecycleListeners`: `rust/crates/cordis/src/js_bridge/node_worker.rs:1689`, `1717-1734`.
- Worker `ctx.waterfall` invokes only `workerEvents.waterfall`: `node_worker.rs:4762-4764`.
- Host push events recognize only `agents/snapshot`, `subagents/snapshot`, and `webUpgradeSocket`: `node_worker.rs:2027-2032`.
- Exact-candidate `git grep tools/post-execute` finds no JS-bridge path that invokes worker listeners from `rust/crates/core/tools/src/units/u022b/pipeline.rs`.

Impact: over-cap searches cannot produce oracle spill files or recovery locators even if execution otherwise works. Independently, `installBridgeProjections` has no functional `spillStore` projection (`node_worker.rs:3952-4005`); if the listener were invoked, `ctx.get('spillStore')` would be absent or an empty native-service placeholder rather than a `saveText`-capable store.

### D3 — residual for the production GPUI/plugin surface, scope-corrected: the oracle native plugin remains unregistered; only the narrow browser backend hand-registers a simplified native pair

Candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains an explicit `LegacyAdmission`: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:450-453`.
- `register_builtin_factories` registers preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:99-108`.
- Exact-candidate grep finds `execute_glob`/`execute_grep` only in `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` and in the narrow `rust/apps/web/src/backend.rs` integration.

Scope correction to fleet44: the statement “native implementation is not registered or invoked anywhere” was too broad. Exact candidate `rust/apps/web/src/backend.rs:1948-2050` hand-registers native `glob`/`grep` in the browser backend, and `backend.rs:3116` installs them in that backend's deliberately narrow smoke registry. This file is byte-identical to fleet44, so this is not a fleet45 fix. The backend README explicitly says this is a narrow composition, not the complete production tool/preset/provider catalog. It does not repair the production GPUI/plugin surface, and the hand registration itself hard-codes `presentation_meta: None` and `present_call/present_result: None` (`backend.rs:1969`, `1993-1994`, `2015`, `2040-2041`).

### D4 — residual, major: native over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` groups round-robin selections by top-level entry before returning (`packages/fs/tool-fs-search/src/glob.ts:185-216`, especially `216`). Rust returns `(key,path)` pairs in round-robin traversal order (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242`, especially `239`). Mechanical outputs differ byte-for-byte as shown above.

### D5 — residual, critical in the native port: process execution drops timeout/abort/capture/package-binary semantics

Oracle refs:

- `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-231`, `248-250` classify cancellation as `SEARCH_ABORTED`.
- `search-core.ts:211-221` passes `exec.signal`, bounded stdout/stderr capture, and grace to the subprocess seam.
- `packages/util/ripgrep/src/index.ts:14-26`, `38-40` resolve and launch the packaged `@vscode/ripgrep` binary.

Candidate refs:

- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- `u110a/mod.rs:625-634` applies the raw-output cap only after unbounded process completion.
- `caps.timeout_ms`/`grace_ms` are stored but not used by `run_ripgrep`; there is no execution-signal parameter and no `SEARCH_ABORTED` path.
- The narrow web backend only checks abort before spawn-like blocking work starts (`rust/apps/web/src/backend.rs:1980-1987`, `2027-2034`); it does not wire cancellation into the child.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`). Mechanical probe confirms `é/*.ts` differs.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates that every NDJSON record is an object before inspecting `type` and accepts any JSON number for `line_number` (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate `parse_record` checks `type` before validating objectness and requires `line_number.as_u64()` (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`). Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected, unlike the oracle.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent even with hand-supplied metadata

Oracle refs:

- copy text/copy button: `packages/client/ui-primitives/src/SearchBlock.tsx:91-103`, `243-250`.
- grep shown count is matched-line count: `SearchBlock.tsx:105-116`.
- collapsible per-file groups: `SearchBlock.tsx:136-155`, `230-240`.
- head/tail expansion and hidden-row controls: `SearchBlock.tsx:177-220`, `260-275`.
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`.

Candidate refs:

- `rust/crates/client/ui-tool/src/units/u127a/render.rs:771-909` renders only a simple boxed flat list plus truncation/recovery text; there is no copy control, uncapped summary header, per-file collapse button, head/tail expansion control, hidden-row count, or aria-equivalent interaction.
- For grep it passes `files.len()` as `shown` (`render.rs:838-847`) while the oracle uses total matched-line count.
- The narrowing layer itself is close (`rust/crates/client/ui-tool/src/units/u127a/cards.rs:461-509`), but cannot compensate for missing metadata (D1) or the simplified renderer.

### D9 — residual, critical: the legacy worker has no functional `subprocess` projection, so oracle `glob`/`grep` execution cannot spawn ripgrep

Oracle refs:

- `packages/fs/tool-fs-search/src/index.ts:70-71` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']`.
- `packages/fs/tool-fs-search/src/search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`.
- `packages/util/ripgrep/src/index.ts:38-40` requires `subprocess.spawn`.

Candidate refs:

- `installBridgeProjections` installs projections for tools, systemPrompt, sessionProjections, workingDirectory, connection, webServer, llm, approval, loader, agents, and subagents, but not `subprocess`: `rust/crates/cordis/src/js_bridge/node_worker.rs:3952-4005`.
- If `subprocess` is present only as a native service name, lookup returns an empty object `{}` rather than a spawn-capable service: `node_worker.rs:4030-4042`; otherwise it is `undefined`.
- Exact-candidate `git grep subprocess -- rust/crates/cordis/src/js_bridge` finds no subprocess projection or host invocation support.

Impact: the production legacy-admitted `glob`/`grep` tool body cannot successfully execute a search through the oracle closure. This is more fundamental than D1/D2 and should produce a tool failure even for trivial `*.txt` searches.

Reproduction: activate the hybrid profile and ask for `glob`/`grep` (or invoke the mirrored tool directly). The legacy execute closure reaches `spawnRipgrep` with an empty/undefined subprocess object and fails before spawning `rg` because `subprocess.spawn` is not a function.

### D10 — residual, major: mirror/native working-directory access bypasses worktree cleanup/access coordination and cancellation

Oracle refs:

- `packages/experimental/worktree/src/archive.ts:85-93` registers a `working-directory/access` listener that serializes access into a checkout being reclaimed.
- `packages/session/working-directory/src/index.ts:168-188` routes `ensure` through that waterfall with the caller signal; `index.ts:204-210` does the same for `set`.

Candidate refs:

- The JS mirror constructs its own `WorkingDirectoryService` in `ToolRegistryMirror::new`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:49-64`.
- Invocation supports only that private service's `ensure`/`set`: `js_mirror.rs:91-112`; both pass `None` instead of the tool cancellation signal (`js_mirror.rs:97`, `106`).
- Worker `workingDirectory.ensure` host-invokes that mirror path: `rust/crates/cordis/src/js_bridge/node_worker.rs:2808-2814` (same exact-candidate file; excerpted in fleet44 and verified unchanged by hash here).
- Exact-candidate `git grep .on_access` finds no production registration outside the native working-directory unit tests.
- The narrow web backend does not call a working-directory service at all: it derives cwd directly from the agent header or fallback (`rust/apps/web/src/backend.rs:1708-1714`) and uses it for glob/grep (`backend.rs:1983-1984`, `2030-2031`).

Impact: basic cwd display may often work, but worktree reclamation coordination does not. A glob/grep `ensure` or direct native cwd use can enter a checkout while oracle cleanup holds/should hold the path lock, and cancellation is not propagated through the mirror path.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding at `94dca89` | Status | fleet44 overlap |
|---|---|---|---|---|
| trivial glob/grep execution through production hybrid/GPUI runtime | packaged ripgrep spawn through `ctx.subprocess.spawn` | no functional subprocess bridge/projection | **fail** | residual D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror hard-codes `presentation_meta: None`; narrow web native registration also `None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror hard-codes `presentation_meta: None`; narrow web native registration also `None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | mirror hard-codes `None`; narrow web registration has concurrency but no presenters/meta | **fail** | residual D1 |
| session wire envelope if meta exists | root `data.meta` preserved in `tool/result` | composer preserves existing output meta correctly | **pass-static** | unchanged, but end-to-end still fails due D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; no equivalent native listener | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; no equivalent native listener | **fail** | residual D2 |
| production native registration/config/prompt | unconditional native product registration | explicit legacy admission and no native factory; narrow web smoke backend is not the production plugin surface | **fail** | residual D3, scope corrected |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | **fail** | residual D4 |
| timeout/cancellation | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep` | host `rg`/`DSH_RG_PATH` in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| basic cwd/worktree-relative display | live session cwd and `toWorkdirRelative` display | live-session facade makes basic path projection plausible, but runtime unproven and coordination defective | **partial/static** | residual D10 |
| worktree cleanup access lock | `working-directory/access` listener coordinates `ensure`/`set` | private mirror service/worker-local listeners/no web-backend service cannot coordinate | **fail** | residual D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` narrowing close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| fresh runtime screenshots/session events | exact binary under `/tmp/dsh45-runtime-lock` | lock never acquired during this evidence window; no launch/screenshot claimed | **blocked** | runtime blocked in this lane |

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small text/JSON/probe excerpts only. The runtime probe deletes its temporary project/workspace tree in `finally` when it is able to launch; the blocked first attempt created no such tree. No branch was switched, no product source edited, no commit/push/PR performed.

## Final runtime-lock disposition

A fair watchdog (`runtime_lock_watchdog.sh`) waited for a free instant without deleting or stealing another lane's lock. It never acquired the lock during the lane evidence window and was terminated before completion; `ps` confirmed no lane `runtime_probe.py`/watchdog process remained. Final observed owners included `tool-rows-residual` at `2026-11-29T06:17:08Z` and `stop-click-cancel-residual` at `2026-11-29T06:19:20Z`. Therefore this lane's verdict is static-plus-mechanical, with runtime event evidence blocked rather than failed/passing.
