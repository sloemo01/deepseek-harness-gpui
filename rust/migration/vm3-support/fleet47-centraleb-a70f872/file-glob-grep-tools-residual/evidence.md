# fleet47 `file-glob-grep-tools-residual` evidence

Validation lane: `file-glob-grep-tools-residual`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation`, central `eb495ec39`)  
Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/file-glob-grep-tools-residual`

## Freshness and serialization

- Runtime manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` names exact candidate/validation head `a70f8725f89a66a9ba425bb05e98adaf4003fe28`, central `eb495ec39`, built at `2026-11-29T06:54:46.166035+00:00`.
- `binary-verification.json` records exact sha256/size matches for both manifest binaries:
  - `dsh`: `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, 61,322,320 bytes, manifest mtime `2026-11-29T06:54:45.939715+00:00`.
  - `dsh-gpui`: `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, 59,187,744 bytes, manifest mtime `2026-11-29T06:54:46.046031+00:00`.
- The lane runtime probe (`runtime_probe.py`) verifies the manifest itself before any launch and uses the atomic mkdir lock `/tmp/dsh47-runtime-lock`. It never steals the lock. Runtime status is finalized in `runtime-summary.json` / the runtime section below; no screenshot is claimed because this is a headless desktop-host wire probe.

## Exact-candidate change screen relative to fleet45 central028

`candidate-file-hashes.txt` and `static-change-analysis.json` are mechanical. The following lane-critical files are byte-identical to fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273`:

- `rust/crates/core/tools/src/units/u022a/js_mirror.rs`
- `rust/crates/core/tools/src/units/u022b/pipeline.rs`
- `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`
- `rust/crates/boot/app-boot/src/units/u093a/mod.rs`
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs`
- `rust/crates/client/ui-tool/src/units/u127a/render.rs`
- `rust/crates/client/ui-tool/src/units/u127a/cards.rs`

`rust/apps/web/src/backend.rs`, `rust/crates/cordis/src/js_bridge/mod.rs`, and `node_worker.rs` changed, but the search-relevant function bodies did not: `register_native_search_tools` is byte-identical (sha256 `c96f4c5f197bb02aa60a25d638627d01eeebf1441b237bfad5b98dfeb71063fc`, with two `presentation_meta: None`, two `present_call: None`, and two `present_result: None`), and `makeWorkingDirectoryProjection` is byte-identical (sha256 `df84b0ca912a317ae8ccf58b295b30c10f1a1708ec9629755dde181b0d620065`). The central eb495ec visual-parity merge therefore did not repair this lane's search renderer or wire defects.

## Mechanical oracle comparison

`probe-oracle.ts` ran against the oracle with tsx; `probe-rust-static-model.py` is a faithful small transcription of exact candidate `u110a` (no cargo build). Raw outputs are `oracle-probe-output.json` and `rust-static-model-output.json`; combined output is `mechanical-comparison.json`.

| case | oracle | exact-candidate Rust behavior | equal? |
|---|---|---|---|
| over-cap sample `['a/1','a/2','a/3','b/1']`, max 3 | `['a/1','a/2','b/1']` | `['a/1','b/1','a/2']` | no |
| glob `é/*.ts` argv prefix | no directory-pruning pair | inserts `--glob=!** --glob={é}/` | no |
| malformed scalar NDJSON `42` | error `a record is not an object` | silently successful empty match list | no |
| line number `1.5` | accepted as JSON number | rejected: no line number | no |
| line number `-2` | accepted as JSON number | rejected: no line number | no |

## Defect register at exact candidate

### D1 — residual, critical: tool mirror and narrow native registration drop `presentationMeta`, presenters, and concurrency metadata

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:338` declares `isConcurrencySafe: () => true`; `glob.ts:349-352` projects `{ shape:'paths', paths, truncated, total }` through `output.presentationMeta`; `glob.ts:368-369` registers `presentCall`/`presentResult`.
- `packages/fs/tool-fs-search/src/grep.ts:323-324` projects `{ shape:'matches', files, truncated, total }`; `grep.ts:342-343` registers presenters.
- `packages/fs/tool-fs-search/src/presentation.ts:46-62` defines the persisted meta payload.
- `packages/core/session/src/types.ts:378-400` carries optional tool-private `meta` at the root of durable `tool/result` data.

Exact-candidate refs:

- Worker capture serializes only `callbackId`, `name`, `description`, `parameters`, `outputSchema`, `timeoutMs`, `deferLoading`, and `hasRender`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2288-2297` (`node-worker-relevant-current.txt`).
- `JsToolCapture` has no presentation-meta/presenter/concurrency fields: `rust/crates/cordis/src/js_bridge/mod.rs:413-432` (`js-bridge-capture-current.txt`).
- Mirror construction hard-codes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:273-290` (`js-mirror-current.txt`).
- The pipeline can populate result meta only when `tool.output.presentation_meta` exists: `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919`.
- The hand-registered narrow web/desktop search pair also uses `presentation_meta: None` and no presenters: `rust/apps/web/src/backend.rs:2063`, `2087-2088`, `2109`, `2134-2135` (`web-backend-search-current.txt`).

Impact: successful glob/grep results cannot carry oracle search metadata in the settled durable/wire `tool/result`; replay/UI derivation loses the search card and concurrency fails closed. The session composer itself preserves an existing meta object (`rust/crates/api/session-controller/src/units/u002/composer.rs:174-181`, `259-260`, `422-431`), so the wire envelope is not the primary drop point; upstream production of `None` is.

Reproduction: invoke successful `glob` or `grep` and inspect settled `tool/result`; root `data.meta` is absent rather than the oracle shape.

### D2 — residual, critical: `tools/post-execute` listeners in the JS worker are isolated from the native waterfall, so over-cap recovery spill cannot occur

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:373-385` saves complete over-cap paths as `glob-results.txt` and rewrites the footer.
- `packages/fs/tool-fs-search/src/grep.ts:347-370` saves complete over-cap matches as `grep-results.txt` and rewrites the footer.

Exact-candidate refs:

- Worker listeners are worker-local in `lifecycleListeners`: `node_worker.rs:1727`, registration at `1755-1763`, waterfall dispatch at `1807-1822`.
- Host push events recognize only `agents/snapshot`, `subagents/snapshot`, and `webUpgradeSocket`: `node_worker.rs:2071-2075`.
- Native post-execute uses only the native pipeline listener list: `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-471`.
- Exact-candidate `git grep tools/post-execute -- rust/crates/cordis/src/js_bridge` finds no bridge path (`exact-candidate-grep-evidence.txt`).
- Exact-candidate `git grep -E 'spillStore|saveText' node_worker.rs` is empty; even if invoked, the oracle listener cannot obtain a save-capable spill store.

Impact: over-cap searches cannot produce oracle spill files or recovery locators. The narrow native backend does not install an equivalent post-execute listener either.

### D3 — residual, critical: production plugin composition remains legacy-admitted with no native factory; the narrow backend hand-registers a simplified non-oracle pair

Exact-candidate refs:

- `@deepseek-ai/dsh-tool-fs-search` remains an explicit `LegacyAdmission`: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:450-453`.
- `register_builtin_factories` registers preset/persistence/core/jobs/host/app factories but no `tool-fs-search` factory: `rust/crates/boot/app-boot/src/units/u093a/mod.rs:99-108`.
- Exact-candidate `execute_glob`/`execute_grep` references are only `u110a` and `rust/apps/web/src/backend.rs` (`exact-candidate-grep-evidence.txt`).
- The browser/desktop backend registers its own simplified native pair at `backend.rs:2042-2145`, installed through `register_native_file_tools` at `2167` and retained at `3312-3316`; this is the deliberately narrow backend composition documented in `rust/apps/web/README.md` (“smoke tool registry rather than the complete production tool/preset/provider catalog”). It does not repair the production plugin surface and itself drops metadata/presenters (D1) and post-execute recovery (D2).

Scope note: `rust/apps/dsh/src/desktop_remote.rs:690-696` opens this backend with default `legacy_tools: None`, so the GPUI desktop wire path uses the narrow hand-written tools rather than an oracle-equivalent production plugin activation.

### D4 — residual, major, scope expanded: over-cap glob paging is wrong both in deployment policy and in sample order

Oracle refs:

- `packages/fs/tool-fs-search/src/glob.ts:250-254` either takes the modification-time head when `sampleOverCapGlobResults` is false or samples when true.
- Oracle grouped sampling flattens per-top-level buckets after round-robin selection: `glob.ts:185-216`, especially `216`.
- The shipped base composition sets `sampleOverCapGlobResults: false`: `rust/crates/bundle/base/oracle/cordis.patch.yml:308-311` (oracle-composition copy in the candidate).

Exact-candidate refs:

- Rust `SearchCaps::default()` hard-codes `sample_over_cap_glob_results: true`: `u110a/mod.rs:72-85`; the narrow backend always passes `SearchCaps::default()` at `backend.rs:2078`.
- Rust sampling returns round-robin traversal order (`u110a/mod.rs:204-242`, especially `239`) rather than grouping the taken buckets as the oracle does.
- Mechanical probe: oracle `['a/1','a/2','b/1']`, candidate `['a/1','b/1','a/2']`.

Thus the candidate neither honors the shipped non-sampling configuration nor matches oracle ordering when sampling is enabled.

### D5 — residual, critical: native ripgrep execution drops packaged-binary, cancellation, timeout/grace, and capture-budget semantics

Oracle refs:

- `packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-231`, `248-250` classify cancellation as `SEARCH_ABORTED`.
- `search-core.ts:211-221` passes `exec.signal`, bounded stdout/stderr capture, and grace to the subprocess seam.
- `packages/util/ripgrep/src/index.ts:14-26`, `38-40` resolve and launch packaged `@vscode/ripgrep`.

Exact-candidate refs:

- `u110a/mod.rs:608-624` resolves `DSH_RG_PATH` or host `rg` and uses blocking `Command::output()`.
- `u110a/mod.rs:625-634` applies the raw-output cap only after unbounded process completion.
- `caps.timeout_ms`/`grace_ms` are stored (`u110a/mod.rs:68-70`) but not used by `run_ripgrep`; there is no execution-signal parameter and no `SEARCH_ABORTED` path.
- The narrow web backend checks abort before spawn-like blocking work starts (`backend.rs:2074-2081`, `2121-2128`) but does not wire cancellation into the child.

### D6 — residual, minor: Unicode literal directory prefixes produce different `rg` argv

Oracle uses JavaScript `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`), where `\w` is ASCII-only. Rust uses Unicode-aware `char::is_alphanumeric` (`u110a/mod.rs:118-125`). Mechanical probe confirms `é/*.ts` differs.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates that every NDJSON record is an object before inspecting `type` and accepts any JSON number for `line_number` (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate `parse_record` checks `type` before validating objectness and requires `line_number.as_u64()` (`u110a/mod.rs:385-403`). Mechanical probe confirms scalar records are silently skipped and fractional/negative JSON numbers are rejected, unlike the oracle.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent even with hand-supplied metadata

Oracle refs (`oracle-excerpts.txt`):

- copy text/copy button: `packages/client/ui-primitives/src/SearchBlock.tsx:91-103`, `243-250`.
- grep shown count is matched-line count: `SearchBlock.tsx:105-116`.
- collapsible per-file groups: `SearchBlock.tsx:136-155`, `230-240`.
- head/tail expansion and hidden-row controls: `SearchBlock.tsx:177-220`, `260-275`.
- summary banner for capped and uncapped results: `SearchBlock.tsx:118-134`, `243-247`.

Exact-candidate refs:

- `rust/crates/client/ui-tool/src/units/u127a/render.rs:770-913` renders only a simple boxed flat list plus truncation/recovery text; there is no copy control, uncapped summary header, per-file collapse button, head/tail expansion control, hidden-row count, or aria-equivalent interaction.
- For grep it passes `files.len()` as `shown` (`render.rs:838-847`) while the oracle uses total matched-line count.
- The narrowing layer itself is close (`u127a/cards.rs:461-509`) but requires the missing metadata from D1. `u127a/render.rs` and `cards.rs` are byte-identical to fleet45; wave26/central eb495ec did not fix this defect.

### D9 — residual, critical: no functional subprocess projection reaches the legacy worker, so oracle glob/grep closures cannot spawn ripgrep

Oracle refs:

- `packages/fs/tool-fs-search/src/index.ts:70-71` declares `inject = ['tools','systemPrompt','subprocess','workingDirectory']`.
- `search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`; `packages/util/ripgrep/src/index.ts:38-40` requires `subprocess.spawn`.

Exact-candidate refs:

- Native activation enforcement only checks that native dependency names exist (`rust/crates/cordis/src/js_bridge/mod.rs:1363-1376`), then activates the worker.
- `installBridgeProjections` installs tools/systemPrompt/commands/sessionProjections/workingDirectory/connection/webServer/llm/approval/loader/agents/subagents projections, but not `subprocess`: `node_worker.rs:4091-4145`.
- If the native service name is present, worker lookup returns `{}` (`node_worker.rs:4173-4185`), not a spawn-capable object.
- Exact-candidate `git grep subprocess -- rust/crates/cordis/src/js_bridge` finds only the backend comment/protocol version; no subprocess projection or host invocation support (`exact-candidate-grep-evidence.txt`).

Impact: the legacy-admitted oracle tool body reaches `spawnRipgrep` with an empty/undefined subprocess object and fails before spawning `rg` because `subprocess.spawn` is not a function. The narrow backend avoids this only by bypassing the oracle implementation with the simplified native port (D3/D5).

### D10 — residual, major, scope expanded: working-directory access bypasses current worktree state, cleanup coordination, and cancellation

Oracle refs:

- `packages/session/working-directory/src/index.ts:66-70` says the immutable session header retains the original project while `workspace-root/change` moves the current directory.
- `working-directory/access` is the coordinating waterfall (`index.ts:21-37`); `ensure`/`set` route through it with the caller signal (`index.ts:168-188`, `204-210` in `oracle-excerpts.txt`).
- `packages/experimental/worktree/src/archive.ts:85-93` registers the cleanup listener that serializes access into a checkout being reclaimed.

Exact-candidate refs:

- The JS mirror constructs a private `WorkingDirectoryService` in `ToolRegistryMirror::new`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:49-64`.
- Invocation supports only that private service's `ensure`/`set` and passes `None` rather than the tool cancellation signal: `js_mirror.rs:95-107`.
- The worker projection pre-checks an already-aborted signal but drops it before host invocation: `node_worker.rs:2947-2959`.
- Exact-candidate method-call grep finds `.on_access` only in working-directory unit tests, not production integration (`exact-candidate-grep-evidence.txt`).
- Narrow native glob/grep do not consult the working-directory service/projection at all: `native_tool_cwd` reads `agent.header().cwd` or fallback (`rust/apps/web/src/backend.rs:1802-1808`), while the agent header is explicitly immutable (`rust/crates/core/agent/src/live.rs:468-470`). After `workspace-root/change` or worktree entry, native search therefore continues in the original checkout rather than the session's current worktree/directory.

Impact: even before cleanup races, glob/grep can search the wrong root after a worktree move. Independently, worktree reclamation coordination does not protect native or mirrored search access, and cancellation is not propagated through the mirror/native paths.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Candidate finding at `a70f872` | Status | fleet45 overlap |
|---|---|---|---|---|
| glob/grep through legacy production plugin | packaged ripgrep spawn through `ctx.subprocess.spawn` | no functional subprocess bridge/projection | **fail** | residual D9 |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | mirror and narrow native registration hard-code `presentation_meta: None` | **fail** | residual D1 |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | mirror and narrow native registration hard-code `presentation_meta: None` | **fail** | residual D1 |
| presenters/concurrency | oracle presenters and `isConcurrencySafe` survive registration | mirror hard-codes `None`; narrow web registration has concurrency but no presenters/meta | **fail** | residual D1 |
| session wire envelope if meta exists | root `data.meta` preserved in `tool/result` | composer preserves existing output meta correctly | **pass-static** | unchanged, but end-to-end still fails due D1 |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute isolated; no equivalent native listener | **fail** | residual D2 |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute isolated; no equivalent native listener | **fail** | residual D2 |
| production native registration/config/prompt | unconditional oracle-equivalent product registration | explicit legacy admission/no native factory; narrow smoke backend is simplified | **fail** | residual D3 |
| over-cap glob paging | shipped config keeps modification-time head; optional sampling groups selected entries | default/native always samples; sample order interleaves | **fail** | residual D4, scope expanded |
| timeout/cancellation | `SEARCH_ABORTED`, signal-aware bounded subprocess | blocking `.output()`, no signal/timeout/grace | **fail** | residual D5 |
| ripgrep binary | packaged `@vscode/ripgrep` | host `rg`/`DSH_RG_PATH` in native port | **fail** | residual D5 |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | **fail** | residual D6 |
| malformed JSON scalar / non-u64 lines | oracle error/acceptance edges | scalar skipped; fractional/negative rejected | **fail** | residual D7 |
| current cwd after `workspace-root/change`/worktree entry | current workingDirectory projection/service | narrow native tools use immutable original header cwd | **fail** | residual D10, scope expanded |
| worktree cleanup access lock | `working-directory/access` listener coordinates `ensure`/`set` | private mirror service/worker-local listeners/no web-backend service cannot coordinate | **fail** | residual D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` narrowing close/oracle-equivalent | **pass-static** | unchanged |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | simple list; wrong grep shown count; missing interactions | **fail** | residual D8 |
| fresh runtime wire/events | exact binary under `/tmp/dsh47-runtime-lock` | see `runtime-summary.json`; no result is claimed before serialized acquisition | **pending/blocked unless superseded** | fleet45 was lock-blocked |

## Artifact discipline

No binaries, `node_modules`, payload caches, target directories, extraction trees, or large runtime state were copied. Artifacts are small text/JSON/probe excerpts only. The runtime probe deletes its temporary project/workspace tree in `finally` when it is able to launch. No branch was switched, no product source edited, no commit/push/PR performed.
