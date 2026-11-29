# file-glob-grep-tools validation evidence

Lane: `file-glob-grep-tools`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; the relevant oracle files are byte-identical to the same paths in the central commit (sha256 comparison below).  
Validation mode: static/mechanical oracle comparison plus a fresh-binary launch attempt. The manifest appeared at `2026-11-29T03:49:06Z` and both binaries matched its sha256/mtime records. A headless runtime probe launched at `2026-11-29T03:52:31Z`, but the first-run boot began legacy-payload dependency installation (`npm install ...`) before any session or tool execution. The probe was deliberately stopped at `2026-11-29T03:53:36Z` and the lane-owned temporary home/workspace were deleted because dependency installs and large runtime caches are forbidden by the fleet/disk constraints; the resulting exit 1 is a termination artifact, not a natural product failure. Therefore no runtime glob/grep event or UI screenshot is claimed.

## Freshness / exact oracle identity

Commands run:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui show -s --format='%H %cI %s' b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
```

Results:

- central commit exists locally; committer date `2026-11-28T19:33:28-08:00`.
- oracle checkout HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`2026-11-22T16:50:28+08:00`).
- sha256 equality, central commit vs oracle working tree, was verified for:
  - `packages/fs/tool-fs-search/src/glob.ts` — `374a95e8005f2dd15dcfd7b39838a918c7c3c78067299799594376e1b356c9d2`
  - `packages/fs/tool-fs-search/src/grep.ts` — `c0407eeb7d550c9b63d579ab7ace86768b70597ed1734ec6f33f30c3813527e5`
  - `packages/fs/tool-fs-search/src/search-core.ts` — `61b2711ecd5ee9cc07f7d851dbea6b28001fc2266148ffa7f46c3f70940765f8`
  - `packages/fs/tool-fs-search/src/presentation.ts` — `27e66f7b47fd8d4366b4bb76ee082fec1ca66920759b3d434fc5ad49b5d50a83`
  - `packages/client/ui-tool/src/client/tool/models/search-card-model.ts` — `5f9f3c1028d9aa468c0ef8ca2751039a56973e4dde16f208a74fcfd387c9ad8e`
  - `packages/client/ui-tool/src/client/tool/toolviews/search-row.tsx` — `bb1d28a667673c1000cc290ea2ddc471c0b1feae1e0ab3371f1f5c94099849a0`
  - `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx` — `b7916f3e4504ef85eac929c00b0306e4c9e33255089c46353e43fa00efb60874`

No cargo build or broad test suite was run, per fleet constraints.

## Mechanical probes run

Oracle probe command:

```sh
cd /Users/devin/repos/deepseek-harness && ./node_modules/.bin/tsx \
  /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/file-glob-grep-tools/probe-oracle.ts
```

Output: `oracle-probe-output.json` (exit 0, empty stderr).

Rust static-model transcription command (no cargo):

```sh
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/file-glob-grep-tools/probe-rust-static-model.py
```

Output: `rust-static-model-output.json`.

Key mechanical mismatch:

Oracle `sampleAcrossTopLevel(['a/1','a/2','a/3','b/1'], 3, '.')`:

```json
{"items":["a/1","a/2","b/1"],"shown":2,"total":2}
```

Rust transcription of `sample_across_top_level`:

```json
{"items":["a/1","b/1","a/2"],"shown":2,"total":2}
```

This is not a cosmetic ordering difference: the oracle tests explicitly require the page to stay grouped by entry rather than interleaved (`packages/fs/tool-fs-search/tests/tools.spec.ts:675-684`).

## Defects and residuals

### D1 — Mirrored legacy glob/grep tools lose `presentationMeta`, presenters, and concurrency metadata

Oracle behavior:

- `glob` projects `{ shape: 'paths', paths, truncated, total }` through `output.presentationMeta` (`packages/fs/tool-fs-search/src/glob.ts:349-352`).
- `grep` projects `{ shape: 'matches', files, truncated, total }` (`packages/fs/tool-fs-search/src/grep.ts:323-324`).
- the persisted meta is the replay source for search cards (`packages/fs/tool-fs-search/src/presentation.ts:60-62`, `196-210`).

Rust/GPUI bridge behavior:

- the JS worker captures only `outputSchema`, `timeoutMs`, `deferLoading`, and `hasRender` (`rust/crates/cordis/src/js_bridge/node_worker.rs:2072-2087`);
- `JsToolCapture` has no presentation-meta or presenter fields (`rust/crates/cordis/src/js_bridge/mod.rs:397-411`);
- the native mirror constructs every captured tool with `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None` (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:278-289`);
- the native pipeline can only produce result `meta` when `output.presentation_meta` exists (`rust/crates/core/tools/src/units/u022b/pipeline.rs:906-918`).

Impact: even when the legacy TypeScript execute/render closures run correctly, `tool/result` events for `glob`/`grep` cannot carry the oracle search-card metadata. Rust UI derivation in `u127a/cards.rs` correctly requires that metadata, so production rows necessarily fall back to generic text rather than exact search cards. This is a direct exact-events/results/UI parity failure.

Reproduction path: run any successful `glob` or `grep` through the hybrid tool registry and inspect the settled `tool/result` event; `meta` is absent instead of the shape described above.

### D2 — Over-cap spill/recovery post-execute hooks are not connected across the JS bridge

Oracle behavior:

- `glob` registers `ctx.on('tools/post-execute', ...)` and saves the complete sorted list as `glob-results.txt` when over cap (`packages/fs/tool-fs-search/src/glob.ts:373-385`).
- `grep` registers the same waterfall and saves a complete formatted match list as `grep-results.txt` (`packages/fs/tool-fs-search/src/grep.ts:347-370`).
- successful recovery changes the model-facing footer to `Full sorted result stored at: ...` / `Full grep result stored at: ...`.

Rust bridge behavior:

- the worker's `ctx.on` only registers listeners in the worker-local `lifecycleListeners` map (`rust/crates/cordis/src/js_bridge/node_worker.rs:1547-1567`, `4396-4404`, `4499-4507`);
- only the worker-local `workerEvents.waterfall` invokes those listeners (`node_worker.rs:1602-1622`, `4523-4525`);
- there is no `tools/post-execute` bridge reference anywhere under `rust/crates/cordis/src/js_bridge` or the native tool pipeline; host-pushed worker events are handled by `applyPushEvent`, which recognizes only `agents/snapshot`, `subagents/snapshot`, and `webUpgradeSocket` (`node_worker.rs:1864-1869`). The native waterfall is separate (`rust/crates/core/tools/src/units/u022b/pipeline.rs`).

Impact: over-cap searches cannot save their complete results and cannot produce the oracle recovery locator. The initially rendered output therefore incorrectly reports that the complete result could not be saved even in deployments with a working spill store. This is an exact result-text and session-event defect.

Reproduction path: create more than 100 files matching a `glob` pattern (or more than 250 grep matches), invoke the tool, and compare the footer/session spill artifacts with the TypeScript oracle.

### D3 — The native Rust `tool-fs-search` implementation is dead code; runtime remains legacy-admitted

Evidence:

- `@deepseek-ai/dsh-tool-fs-search` is explicitly listed as a `LegacyAdmission` with reason `first-party product compatibility admission pending native factory implementation` (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`).
- `register_builtin_factories` registers core, jobs, host, and app factories, but no `tool-fs-search` factory (`rust/crates/boot/app-boot/src/units/u093a/mod.rs:95-100`).
- no caller references `execute_glob`, `execute_grep`, `parse_glob_args`, `parse_grep_args`, `render_glob_paths`, or the Rust presentation helpers outside `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` itself.
- the Rust crate has no plugin `apply`, config schema, tool registration, system-prompt registration, output-schema wiring, presentation-meta wiring, or post-execute hook.

Impact: the native port cannot independently supply the oracle surface. Runtime behavior depends entirely on the legacy JS bridge, which itself has D1/D2. This is the root integration residual a fix lane must close.

### D4 — Native Rust over-cap glob sampling order contradicts the oracle

Oracle `sampleAcrossTopLevel` groups round-robin selections by top-level entry before returning (`packages/fs/tool-fs-search/src/glob.ts:200-216`); its tests state the page “stays grouped by entry rather than interleaved” (`packages/fs/tool-fs-search/tests/tools.spec.ts:679-684`).

Rust stores `(key,path)` pairs in round-robin traversal order and returns that order directly (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-240`, especially line 239).

Mechanical probe:

- oracle: `['a/1', 'a/2', 'b/1']`
- rust static model: `['a/1', 'b/1', 'a/2']`

Impact: model-facing over-cap glob output and any future card page disagree byte-for-byte with the oracle even though the same entries are selected.

### D5 — Native Rust process execution drops timeout/abort and capture semantics

Oracle `runRipgrep`:

- checks a pre-aborted signal and classifies aborts as `SEARCH_ABORTED` (`packages/fs/tool-fs-search/src/search-core.ts:203-205`, `229-231`, `248-250`);
- forwards `exec.signal` into the subprocess spawn (`search-core.ts:211-221`);
- requests bounded stdout/stderr collection through the subprocess seam (`search-core.ts:214-218`);
- uses the packaged `@vscode/ripgrep` binary (`search-core.ts:1-17`, `spawnRipgrep` import at line 24).

Rust `run_ripgrep`:

- takes no execution signal and never uses `caps.timeout_ms` or `caps.grace_ms` despite storing them (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:69-84`);
- calls blocking `Command::output()` (`u110a/mod.rs:609-616`), so a hanging/large search cannot be cooperatively aborted or timed out;
- applies `raw_output_max_bytes` only after unbounded process completion (`u110a/mod.rs:625-634`);
- resolves `DSH_RG_PATH` or a host `rg` executable (`u110a/mod.rs:608`) rather than the packaged oracle binary.

Impact: timeout/cancellation, huge-output, signal-kill, and binary-availability edge cases differ from the oracle. In particular the oracle `SEARCH_ABORTED` vocabulary is absent in the Rust port.

### D6 — Exact argv parity edge: Unicode literal directory prefixes are pruned in Rust but not in the oracle

Oracle `buildGlobCommand` uses JavaScript `/^[\w .-]+$/`; `\w` is ASCII-only (`packages/fs/tool-fs-search/src/glob.ts:93-103`). Rust uses `char::is_alphanumeric`, which includes Unicode alphanumeric characters (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:111-122`).

Mechanical probe for pattern `é/*.ts` and no explicit path:

- oracle argv starts `['--files', '--glob=é/*.ts', ...]` with no pruning pair;
- rust static model starts `['--files', '--glob=!**', '--glob={é}/', '--glob=é/*.ts', ...]`.

Impact: exact process argv differs. Results are often equivalent, but traversal scope/symlink/performance edge cases are no longer oracle-identical.

### D7 — Malformed `rg --json` edge handling differs

Oracle `parseRecord` first rejects any non-object JSON record (`packages/fs/tool-fs-search/src/grep.ts:136-144`). Rust checks `parsed.get("type") != Some("match")` before object validation, so scalar JSON such as `42` is silently skipped (`rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:385-390`).

Oracle accepts any JSON number as `line_number`; Rust requires `as_u64`, rejecting fractional and negative values (`u110a/mod.rs:400-403`).

Mechanical outputs:

- scalar `42`: oracle error `a record is not an object`; Rust static model returns an empty match list.
- line number `1.5` or `-2`: oracle parses it; Rust static model reports malformed output.

These are internal-transport edge cases, but the lane explicitly covers exact edge behavior.

### D8 — GPUI search card presentation is not oracle-equivalent even when metadata is hand-supplied

Oracle `SearchBlock` provides:

- a header summary for both capped and uncapped results (`packages/client/ui-primitives/src/SearchBlock.tsx:130-134`, `246`);
- correct shown count = matched-line count for grep, not file count (`SearchBlock.tsx:112-116`);
- copy/copied button (`SearchBlock.tsx:98-105`, `248-250`);
- collapsible per-file groups (`SearchBlock.tsx:143-153`, `226-241`);
- head/tail height capping and expand/collapse controls (`SearchBlock.tsx:177-220`, `261-270`);
- localized aria labels and hidden-row counts.

Rust GPUI `search_card`:

- renders only a simple boxed list plus a truncation label (`rust/crates/client/ui-tool/src/units/u127a/render.rs:770-909`);
- has no uncapped summary header, no copy button, no file collapse controls, no head/tail middle expansion, and no hidden-row/aria behavior;
- for grep passes `files.len()` as both `shown` and `files` (`render.rs:841-846`), while oracle `shown` is the sum of retained matched lines (`SearchBlock.tsx:112-116`).

Impact: even if D1 were fixed and perfect metadata reached the UI, the visible card remains materially different from the React oracle. The row derivation itself (`u127a/cards.rs:461-510`) is close to oracle, but the renderer is not.

## Pass/fail matrix

| Surface / edge | Oracle expectation | Rust/GPUI finding | Status |
|---|---|---|---|
| glob/grep successful simple text | Exact grouped text/paths | likely exact only when legacy JS render closure executes; native port untested/dead | blocked-runtime |
| `tool/result.meta` for glob | `shape:'paths'`, paths/truncated/total | dropped by JS mirror | fail |
| `tool/result.meta` for grep | `shape:'matches'`, files/truncated/total | dropped by JS mirror | fail |
| over-cap glob recovery | complete sorted result spill + locator footer | post-execute listener isolated in worker; no spill | fail |
| over-cap grep recovery | complete formatted result spill + locator footer | post-execute listener isolated in worker; no spill | fail |
| native registration/config/prompt | unconditional tool suite registration with config validation | no native factory/plugin wiring | fail |
| over-cap glob sample order | grouped by top-level entry | interleaved round-robin order | fail |
| timeout/cancellation | `SEARCH_ABORTED` through signal-aware subprocess | blocking `.output()`, no signal/timeout | fail |
| packaged ripgrep | `@vscode/ripgrep` via oracle helper | host `rg`/`DSH_RG_PATH` in native port | fail |
| malformed JSON scalar | malformed-output error | silently skipped | fail |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric pruning predicate | fail |
| search card model narrowing | strict metadata narrowing | close/oracle-equivalent in `u127a` | pass-static |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail exact | simple list, wrong grep shown count, missing interactions | fail |
| runtime screenshots/session events | fresh binary required | manifest absent; not run | blocked |

## Runtime freshness, launch, and polling log

- `2026-11-29T03:41:53Z` — `/Users/devin/dsh-fleet40-runtime` absent.
- `2026-11-29T03:43:28Z` — manifest absent.
- `2026-11-29T03:44:37Z` — manifest absent.
- `2026-11-29T03:45:07Z` — manifest absent.
- `2026-11-29T03:47:12Z` — manifest absent.
- `2026-11-29T03:49:06Z` — manifest present for exact central commit; `binary_built_at=2026-11-29T03:47:29Z`, `manifest_written_at=2026-11-29T03:47:59.272607Z`.
- `2026-11-29T03:50Z` — verified sha256 values exactly against the manifest (`binary-verification.txt`).
- `2026-11-29T03:52:31Z` — launched fresh `dsh` in an isolated temporary home/workspace with a deterministic local fake provider (`runtime-launch.env`, `runtime-stderr.txt`, `runtime-stdout.ndjson`). Exact launch shape: `cd /tmp/dsh40-fgg-work-20261129T035231Z && DSH_HOME=/tmp/dsh40-fgg-home-20261129T035231Z DEEPSEEK_BASE_URL=http://127.0.0.1:49993 DEEPSEEK_API_KEY=runtime-probe /Users/devin/dsh-fleet40-runtime/bin/dsh --profile headless --json --approval-policy never "runtime probe for glob and grep"`.
- `2026-11-29T03:53:36Z` — the deliberately terminated launch exited 1 before session/tool execution. Stderr stops at `profile boot: materializing legacy payload` and `Error: legacy payload materialization failed`; the process tree showed the materializer running `npm install` for dozens of runtime dependencies. The lane-owned `/tmp/dsh40-fgg-home-20261129T035231Z` and `/tmp/dsh40-fgg-work-20261129T035231Z` were removed completely. No large runtime cache remains in this lane artifact or its temporary scope.

No GUI lock was acquired; no GUI process was launched and no screenshot exists. No product source, branch, commit, PR, or worktree was modified.
