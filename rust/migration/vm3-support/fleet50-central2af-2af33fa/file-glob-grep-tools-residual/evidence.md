# fleet50 file-glob-grep-tools-residual evidence

Lane: `file-glob-grep-tools-residual`  
Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`2026-11-29T00:37:51-08:00 Keep browser resize observers safe across session navigation`)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Evidence generated: 2026-11-29T08:45Z

## Verdict

**Fail.** All ten fleet45 defect families remain residual at the exact candidate; none is fixed. D3 is **residual-changed** because the narrow web-backend hand registration observed in fleet45 is gone at this candidate: exact-candidate `execute_glob`/`execute_grep` references exist only in `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` itself. Runtime evidence is **blocked** because `/Users/devin/dsh-fleet50-runtime/build-manifest.json` and the runtime directory are absent; no old binary was used.

## Runtime freshness / serialization

- `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at 2026-11-29T08:42:11Z at 2026-11-29T08:45:05Z and again at 2026-11-29T08:47:37Z; `/Users/devin/dsh-fleet50-runtime` itself was absent.
- `binary_built_at`, launch time, and screenshot time are therefore empty. No `dsh`, `dsh-gpui`, or app process was launched, so no `/tmp/dsh50-runtime-lock` acquisition was required or claimed. The lock was absent at 08:42:11Z.
- Details: `runtime-status.json`.

## Exact-source and oracle evidence

- Candidate excerpts with exact line numbers: `candidate-excerpts.txt`; hashes: `candidate-file-hashes.txt`.
- Oracle excerpts with exact line numbers: `oracle-excerpts.txt`.
- Exact static grep evidence: `static-grep-evidence.txt`.
- Mechanical oracle/candidate comparison: `mechanical-comparison.json`, with raw outputs in `oracle-probe-output.json` and `rust-static-model-output.json`.
- Exact commands: `commands.log`.

## Defects revalidated at 2af33fae

### D1 — residual, critical: the JS tool mirror drops `presentationMeta`, presenters, and concurrency

Oracle `glob` declares `isConcurrencySafe: () => true`, `output.presentationMeta`, `presentCall`, and `presentResult` at `packages/fs/tool-fs-search/src/glob.ts:322-370`; `grep` does the same at `packages/fs/tool-fs-search/src/grep.ts:287-344`.

At the exact candidate:

- The worker capture records only `callbackId`, name, description, parameters, output schema, timeout/deferLoading, and `hasRender`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2788-2797`; the transport struct has no behavior metadata fields at `rust/crates/cordis/src/js_bridge/mod.rs:419-431`.
- The native mirrored `ToolDefinition` hard-codes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:273-289`.

Impact: even a perfectly successful legacy glob/grep result cannot produce oracle `shape:'paths'`/`shape:'matches'` metadata or presenter behavior. The batch logger would preserve meta if one existed (`rust/crates/core/tools/src/units/u022b/batch.rs:505-507`), and the native pipeline projects it when a definition supplies it (`pipeline.rs:911-919`), but the mirror prevents it from ever existing.

Reproduction: register oracle `tool-fs-search` through the hybrid legacy bridge and inspect the mirrored native `ToolDefinition` or the durable `tool/result` after a search. `output.presentationMeta`, presenter callbacks, and concurrency classification are absent before execution.

Fleet45 overlap: **residual**.

### D2 — residual, critical: legacy-worker `tools/post-execute` listeners remain isolated from the native waterfall

Oracle over-cap recovery depends on plugin listeners:

- glob spill/recovery rewrite: `packages/fs/tool-fs-search/src/glob.ts:373-385`
- grep spill/recovery rewrite: `packages/fs/tool-fs-search/src/grep.ts:347-370`
- the listener reads `ctx.get('spillStore')` and saves the complete formatted result: `packages/fs/tool-fs-search/src/search-core.ts:355-379`

At the exact candidate:

- Native `run_post_execute` dispatches only the native `post_execute_listeners` vector: `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471`.
- Worker listeners are stored in worker-local `lifecycleListeners` and dispatched only by worker-local `workerEvents.waterfall`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2169-2185`, `2221-2236`.
- Host `pushEvent` application still recognizes only `agents/snapshot`, `subagents/snapshot`, and `webUpgradeSocket`: `node_worker.rs:2554-2559`.
- Exact `git grep "tools/post-execute" <commit> -- rust/crates/cordis/src/js_bridge rust/crates/core/tools/src/units/u022a` has no matches.
- Exact `git grep "spillStore" ...` has no matches in the JS bridge/mirror. `installBridgeProjections` at `node_worker.rs:4708-4786` has no `spillStore` projection.

Impact: over-cap glob/grep cannot produce the oracle complete-result spill file or recovery locator even if execution otherwise succeeds. Reproduction: produce more paths/matches than the inline cap through the legacy oracle plugin; the post-execute listener is not invoked by the native pipeline, and no `glob-results.txt`/`grep-results.txt` spill reference appears.

Fleet45 overlap: **residual**.

### D3 — residual-changed, critical: production still legacy-admits `tool-fs-search`; the narrow web hand registration is gone

At the exact candidate:

- `@deepseek-ai/dsh-tool-fs-search` remains an explicit `LegacyAdmission`: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`.
- `register_builtin_factories` registers preset/persistence/core/jobs/host/app startup factories only; no tool-fs-search factory appears: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:93-104`.
- Exact `git grep -i -E 'fs-search|tool_fs_search' <commit> -- rust/crates/boot/app-boot/src/units/u093a` finds only the legacy admission.
- Exact `git grep -E 'execute_glob|execute_grep' <commit> -- rust` finds only the definitions at `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:660` and `692`; the fleet45-era narrow `rust/apps/web/src/backend.rs` hand registration no longer exists.

Impact: production GPUI still depends on the incomplete legacy JS mirror rather than an oracle-equivalent native factory with config, prompt section, metadata, presenters, subprocess semantics, and over-cap recovery. The removal of the narrow web smoke registration does not fix production; it changes the scope of the defect by eliminating even that non-production caller.

Fleet45 overlap: **residual-changed**.

### D4 — residual, major: native over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` groups the round-robin selections by top-level entry before flattening: `packages/fs/tool-fs-search/src/glob.ts:185-216`, especially line 216. Candidate Rust returns `(key,path)` selections in traversal/interleaving order: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:201-243`, especially line 239.

Fresh mechanical probe at the oracle HEAD and exact candidate source:

```json
{
  "oracle": ["a/1", "a/2", "b/1"],
  "rust_static_model": ["a/1", "b/1", "a/2"],
  "equal": false
}
```

Input: complete paths `['a/1','a/2','a/3','b/1']`, max items 3. Reproduction: run `sampleAcrossTopLevel`/the transcribed exact Rust algorithm on that input. See `mechanical-comparison.json`.

Fleet45 overlap: **residual** (`u110a` sha256 is unchanged from fleet45: `1fd502c523d80bed1108e505a33b746fee25888ecc9bc8081e109fe578c71ace`).

### D5 — residual, critical in the native port: process execution drops signal/timeout/grace/capture/package-binary semantics

Oracle behavior:

- pre/post abort classification as `SEARCH_ABORTED`: `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-231`, `248-250`
- passes `exec.signal`, stdout/stderr capture budgets, and `graceMs` to the subprocess service: `search-core.ts:211-221`
- resolves the packaged `@vscode/ripgrep`/sidecar binary rather than host `rg`: `packages/util/ripgrep/src/index.ts:14-26`, launches through `subprocess.spawn` at `38-40`

Candidate behavior at exact commit:

- `run_ripgrep` chooses `DSH_RG_PATH` or host `rg`: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:608`.
- It uses blocking `std::process::Command::output()` with unbounded process completion: `u110a/mod.rs:609-617`.
- It checks the raw stdout cap only after the process has completed and all output has been collected: `u110a/mod.rs:625-634`.
- `SearchCaps` stores `grace_ms` and `timeout_ms` (`u110a/mod.rs:60-85`), but `run_ripgrep` has no cancellation signal parameter, no timeout enforcement, no graceful termination escalation, and no `SEARCH_ABORTED` path.

Reproduction: invoke native grep/glob against a tree/pattern that causes ripgrep to hang or exceed the output cap, then cancel the tool or wait for timeout. The native process call cannot be interrupted through the oracle signal and can consume unbounded output before the post-hoc length check. Static source evidence is exact; runtime confirmation blocked by the absent fleet50 manifest.

Fleet45 overlap: **residual**.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/`, whose `\w` is ASCII-only: `packages/fs/tool-fs-search/src/glob.ts:93-103`. Candidate Rust uses Unicode-aware `char::is_alphanumeric`: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:118-125`.

Fresh mechanical output for pattern `é/*.ts` differs:

- oracle argv starts `['--files', '--glob=é/*.ts', ...]` without pruning;
- candidate static model starts `['--files', '--glob=!**', '--glob={é}/', '--glob=é/*.ts', ...]`.

See `mechanical-comparison.json`. Reproduction: compare `buildGlobCommand({pattern:'é/*.ts'})` with the exact Rust algorithm.

Fleet45 overlap: **residual**.

### D7 — residual, minor: malformed `rg --json` scalar and non-u64 line-number edges differ

Oracle validates objectness before inspecting `type` and accepts any JavaScript JSON number as `line_number`: `packages/fs/tool-fs-search/src/grep.ts:136-153`. Candidate Rust checks `type` first, silently skipping scalar JSON, and requires `line_number.as_u64()`: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-403`.

Fresh mechanical results:

- scalar NDJSON record `42`: oracle errors `a record is not an object`; Rust static model returns an empty match list.
- fractional `line_number: 1.5`: oracle retains `1.5`; Rust static model errors.
- negative `line_number: -2`: oracle retains `-2`; Rust static model errors.

See `mechanical-comparison.json`.

Fleet45 overlap: **residual**.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent

Oracle `SearchBlock` provides:

- complete-result clipboard copy: `packages/client/ui-primitives/src/SearchBlock.tsx:91-103`, `243-250`
- matched-line retained count for grep: `SearchBlock.tsx:105-116`
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`
- per-file collapse buttons/counts: `SearchBlock.tsx:136-155`, `230-240`
- head/tail capping, hidden-row expansion controls, and ARIA state: `SearchBlock.tsx:177-220`, `260-275`

Candidate exact renderer `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912` remains a simple static flat/boxed list with `max_h` clipping and recovery text. It has no copy control, no uncapped summary header, no per-file collapse/expand interaction, no hidden-row control, and no head/tail reconstruction. For grep truncation it passes `files.len()` as both `shown` and `files` at `render.rs:837-847`; the oracle's `shownCount` is total matched lines, not file-group count.

The metadata narrowing layer is still close (`rust/crates/client/ui-tool/src/units/u127a/cards.rs:460-509`), but it cannot compensate for D1 missing metadata or for this simplified renderer.

Reproduction: hand a valid `SearchCardModel` with multiple grep groups and enough rows to cap to the GPUI renderer, then compare with the oracle React card. The GPUI card lacks the oracle controls/count semantics even before runtime integration.

Fleet45 overlap: **residual**. (`render.rs` hash changed elsewhere, but the relevant search-card block remains materially the same at the exact lines above.)

### D9 — residual, critical: no functional `subprocess` projection reaches oracle glob/grep execution

Oracle `tool-fs-search` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']` at `packages/fs/tool-fs-search/src/index.ts:70-71`; execution calls `spawnRipgrep(ctx.subprocess, ...)` at `search-core.ts:211-221`, requiring `subprocess.spawn` at `packages/util/ripgrep/src/index.ts:38-40`.

Exact candidate evidence:

- `installBridgeProjections` installs tools/systemPrompt/commands/sessionProjections/workingDirectory/connection/webServer/llm/approval/credentials/loader/agents/subagents, but no `subprocess`: `rust/crates/cordis/src/js_bridge/node_worker.rs:4708-4786`.
- `makeContextView` falls back to `{}` when a native service name is present but no live worker service/projection exists: `node_worker.rs:4798-4810`.
- Exact grep for `makeSubprocess`, `subprocess.*projection`, or `subprocess.*spawn` in the JS bridge/mirror has no matches.

The native app does provide a Rust subprocess service in native composition (`rust/crates/boot/app-boot/src/units/u093a/mod.rs:360` test composition row; `sandbox_factories.rs:209` provides `LocalExecutionProvider`), but that object does not become a callable JavaScript `subprocess` projection.

Impact/reproduction: activate the legacy oracle plugin and invoke even a trivial `glob`/`grep`. `ctx.subprocess` resolves to `{}` or `undefined`; `spawnRipgrep` reaches `subprocess.spawn(...)`, which is not a function, so no ripgrep child starts. This is more fundamental than D1/D2 for the production legacy-admitted path.

Fleet45 overlap: **residual**.

### D10 — residual, major: working-directory access still bypasses worktree cleanup coordination and cancellation

Oracle behavior:

- worktree reclamation registers a `working-directory/access` listener that serializes access into a checkout being reclaimed: `packages/experimental/worktree/src/archive.ts:85-93`.
- `ensure` and `set` route through that waterfall with the caller signal: `packages/session/working-directory/src/index.ts:168-188`, `204-210`.

Exact candidate evidence:

- `ToolRegistryMirror::new` constructs its own private `WorkingDirectoryService`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:49-69`.
- Mirror invocation supports only that private service's `ensure`/`set` and passes `None` instead of the tool cancellation signal: `js_mirror.rs:91-112`, especially lines 97 and 106.
- The worker projection checks a signal if already aborted, but then drops it when host-invoking (`{ agent }` or `{ agent,path }`): `rust/crates/cordis/src/js_bridge/node_worker.rs:3498-3511`.
- Native `WorkingDirectoryService` does implement `on_access` (`rust/crates/session/working-directory/src/units/u030c/service.rs:227-252`) and does run the instance waterfall (`service.rs:486-512`), but exact `.on_access` grep finds no production registration outside the unit tests; the mirror's private instance cannot share listeners registered on any other service instance anyway.
- The native `execute_glob`/`execute_grep` functions take a raw `workdir` and do not use a working-directory access waterfall at all (`u110a/mod.rs:660-710`).

Impact/reproduction: archive/reclaim a worktree while a glob/grep working-directory `ensure` is in flight. The oracle blocks/serializes access through reclamation; the candidate mirror/native path can enter the checkout without that coordination and cannot propagate cancellation into `ensure`/`set`. Runtime reproduction blocked by absent manifest, but the structural bypass is exact.

Fleet45 overlap: **residual**.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Exact-candidate finding | Status | fleet45 overlap |
|---|---|---|---|---|
| trivial glob/grep through production hybrid/GPUI runtime | packaged ripgrep via functional `ctx.subprocess.spawn` | no subprocess projection; lookup fallback `{}` is not spawn-capable | **fail-static** | residual D9 |
| glob `tool/result.meta` | `shape:'paths'` card metadata | capture/mirror hard-code no presentationMeta | **fail-static** | residual D1 |
| grep `tool/result.meta` | `shape:'matches'` card metadata | capture/mirror hard-code no presentationMeta | **fail-static** | residual D1 |
| presenters/concurrency | oracle presenter callbacks and `isConcurrencySafe` survive registration | capture/mirror drop them | **fail-static** | residual D1 |
| session wire envelope if meta exists | root `data.meta` on `tool/result` | `batch.rs:505-507` preserves existing `result.meta` | **pass-static** | unchanged pass, end-to-end blocked by D1 |
| over-cap glob recovery | complete sorted spill + locator footer | native post-execute waterfall isolated; no spillStore projection | **fail-static** | residual D2 |
| over-cap grep recovery | complete formatted spill + locator footer | native post-execute waterfall isolated; no spillStore projection | **fail-static** | residual D2 |
| production native registration/config/prompt | unconditional native product registration | explicit legacy admission; no factory; narrow web registration removed | **fail-static** | residual-changed D3 |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin output | **fail-mechanical** | residual D4 |
| timeout/cancellation/grace | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail-static** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep`/sidecar | host `rg`/`DSH_RG_PATH` | **fail-static** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail-mechanical** | residual D6 |
| malformed scalar/non-u64 line behavior | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail-mechanical** | residual D7 |
| worktree cleanup access lock | access waterfall coordinates ensure/set | private service instance/no production listener registration; signal dropped | **fail-static** | residual D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs:460-509` close/oracle-equivalent | **pass-static** | unchanged pass |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list, wrong grep shown count, missing interactions | **fail-static** | residual D8 |
| fresh runtime screenshots/session events | exact manifest binary under lane runtime lock | manifest/runtime directory absent; no process launched | **blocked** | runtime blocked |

## Artifact discipline and cleanup

No product source was edited, no branch switched, no commit/push/PR occurred, no cargo build/test suite/dependency install ran, and no old runtime binary was used. Artifacts are small source excerpts, JSON, scripts, and logs only; no binaries, `node_modules`, payload caches, target dirs, extraction trees, or large runtime state were copied. Temporary probe outputs under `/tmp/fleet50-*` may remain outside the artifact tree only as small transient files; no runtime process or lock remains.
