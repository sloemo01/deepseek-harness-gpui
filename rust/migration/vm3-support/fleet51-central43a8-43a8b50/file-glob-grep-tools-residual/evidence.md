# fleet51 file-glob-grep-tools-residual evidence

Lane: `file-glob-grep-tools-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite` direct central snapshot)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation mode: exact-commit static/mechanical evidence plus serialized exact-binary runtime probe when the fleet lock is acquired. No product source edited; no branches switched; no commits/pushes/PRs.

## Freshness and exact-source discipline

- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, build exit 0, built at `2026-11-29T09:24:01.185045+00:00`.
- Verified `/Users/devin/dsh-fleet51-runtime/dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size 58126752, mtime `2026-11-29T09:24:01` — exact manifest match.
- Verified `/Users/devin/dsh-fleet51-runtime/dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size 59335840, mtime `2026-11-29T09:24:01` — exact manifest match.
- All candidate line references are from `git show 43a8b500...:<path>` or exact-commit `git grep`; excerpts and hashes are in `candidate-excerpts.txt`, `candidate-file-hashes.txt`, and `static-grep-evidence.txt`.
- `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs` is byte-identical to the fleet45 candidate (sha256 `1fd502c523d80bed1108e505a33b746fee25888ecc9bc8081e109fe578c71ace`), so the native search algorithm defects did not receive a central43a8 remediation.

## Runtime status

Runtime driver is `run_locked.sh` + `drive_desktop_host.py`. It waits for `/tmp/dsh51-runtime-lock`, writes owner/pid while held, launches the exact manifest `dsh` as `desktop-host` with isolated `DSH_HOME`/workspace, prompts the live model to call `glob` then `grep`, extracts compact `tool/call`/`tool/result` wire events, kills the process tree, deletes temp state, and releases the lock. Runtime outcome is recorded in `runtime-events.jsonl`, `runtime-glob-grep-durable-events.json`, `runtime-summary.json`, `host-stdout.log`, and `host-stderr.log` when acquired; otherwise the lock evidence is `lock-wait.log`.

### Runtime outcome — exact binary launched twice under the fleet lock; targeted probe proves absence from the model wire

**Default-profile probe** (artifacts prefixed `default-`): acquired `/tmp/dsh51-runtime-lock` at `2026-11-29T09:34:25Z`, launched `/Users/devin/dsh-fleet51-runtime/dsh` pid 71778 at `2026-11-29T09:34:26Z`, ready at `09:34:44Z`, prompt accepted at `09:34:44Z`, first turn completed at `09:34:46Z`, lock released after cleanup at `09:34:51Z`. Its durable `request/header` advertised only `bash`; no `glob`/`grep` definition was present. The model therefore tried shell commands named `glob`/`grep` through `bash`, producing `glob: command not found` and an empty stdin grep result. This probe is corroborating but not clean isolation because the generated desktop composition also hit unrelated preset/client payload warnings.

**Targeted force-enabled search-row probe** (unprefixed runtime artifacts): acquired the lock at `2026-11-29T09:41:16Z`, launched exact `dsh` pid 11538 at `2026-11-29T09:41:16Z`, ready at `09:41:25Z`, session created/prompt accepted at `09:41:26Z`, wait ended at `09:44:27Z`, and the process tree was killed/temp state deleted/lock released by `09:44:30Z`. The generated profile patch explicitly re-enabled `tool-fs-search` with `disabled:false`. Host stderr lines 349-350 prove both `working-directory` and `tool-fs-search` legacy modules were mounted. Nevertheless durable `request/header` seq 6 at event time `1795945286016` contained exactly one advertised tool: `bash` (`targeted-request-header.json`). There were zero `tool/call` events and zero durable tool/turn extraction lines. The model response did not arrive within the 180-second wait, but the request header is emitted before model generation and is sufficient wire evidence that glob/grep were never registered. This exactly matches the static injection defect D9.

No screenshot was taken because this lane's decisive runtime surface is desktop-host/session wire JSON and host logs, not a GPUI visual interaction. Screenshot time is therefore null; log/JSON extraction times are the timestamps above.


## Mechanical oracle comparison

`mechanical-comparison.json` is machine-readable. Inputs and outputs:

1. Over-cap sample `['a/1','a/2','a/3','b/1']`, max 3:
   - Oracle `sampleAcrossTopLevel`: `['a/1','a/2','b/1']` — grouped by top-level entry.
   - Candidate static transcription: `['a/1','b/1','a/2']` — round-robin interleaving.
2. Unicode glob `é/*.ts`:
   - Oracle argv has no directory-pruning pair because JS `\w` is ASCII-only.
   - Candidate adds `--glob=!**` and `--glob={é}/` because Rust `char::is_alphanumeric` accepts `é`.
3. NDJSON scalar `42`:
   - Oracle throws `a record is not an object`.
   - Candidate skips it as a non-match because it tests `type` before validating objectness.
4. `line_number` negative/fractional:
   - Oracle parser accepts JSON numbers (the output schema separately constrains final output; negative integers remain integers).
   - Candidate `as_u64()` rejects both negative and fractional records as malformed.

## Defect revalidation at central43a8

### D1 — residual, critical: mirror/capture drops `presentationMeta`, presenters, and concurrency facts

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:338`, `349-352`, `368-369`; `packages/fs/tool-fs-search/src/grep.ts:298`, `323-324`, `342-343`.

Candidate refs:
- Worker capture stores only callback/name/description/parameters/output schema/timeout/deferLoading/`hasRender`: `rust/crates/cordis/src/js_bridge/node_worker.rs:2788-2797`.
- Transport struct likewise has no presentation/presenter/concurrency facets: `rust/crates/cordis/src/js_bridge/mod.rs:419-430`.
- Mirror hard-codes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, `present_result: None`: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:273-290`.
- Pipeline would project metadata if present (`u022b/pipeline.rs:911-919`) and batch writes root `data.meta` (`u022b/batch.rs:505-507`), so the wire composer is capable; the mirrored tool never supplies metadata.

Impact: successful glob/grep results cannot carry oracle `shape:'paths'`/`shape:'matches'` card metadata, so GPUI search cards cannot be derived from the durable result even before renderer gaps.

### D2 — residual, critical: oracle `tools/post-execute` listeners remain isolated from the native waterfall; no `spillStore` bridge

Oracle refs: `packages/fs/tool-fs-search/src/glob.ts:373-385`; `packages/fs/tool-fs-search/src/grep.ts:347-370`.

Candidate refs:
- Native pipeline has its own `post_execute_listeners` vector and waterfall: `rust/crates/core/tools/src/units/u022b/pipeline.rs:462-472`, `652-715`.
- Worker listeners are worker-local `lifecycleListeners`: `rust/crates/cordis/src/js_bridge/node_worker.rs:1956`, registration/dispatch at `2169-2235`.
- Exact-commit grep finds no `tools/post-execute` reference in the JS bridge or mirror and no `spillStore` projection (`static-grep-evidence.txt`).

Impact: even a successful over-cap oracle glob/grep cannot save the complete `glob-results.txt`/`grep-results.txt` or rewrite the footer with a recovery locator.

### D3 — residual-changed, critical: production still legacy-admits `tool-fs-search`; central43a8 removed the former narrow native web-backend registration

Candidate refs:
- Explicit legacy admission remains: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625`.
- `register_builtin_factories` registers presets/persistence/core/jobs/host/app factories only: `u093a/mod.rs:95-104`.
- Exact grep finds `execute_glob`/`execute_grep` only inside the dead `tool-fs-search` crate, no Rust boot/app dependency or registration (`static-grep-evidence.txt`).
- The fleet45 narrow `register_native_search_tools` web-backend path is absent at central43a8; diff evidence shows it was removed with the backend remediation. The candidate backend now only documents/mounts legacy tooling for narrow tests (`rust/apps/web/src/backend.rs:2115-2126`, `2149-2196`).

Impact: there is no production native factory or smoke-only native fallback. Production uses the legacy JS plugin through the mirror, inheriting D1/D2/D9/D10.

### D4 — residual, major when sampling is enabled: native over-cap glob ordering contradicts oracle grouping

Oracle `sampleAcrossTopLevel` returns `[...taken.values()].flat()` grouped by top-level entry: `packages/fs/tool-fs-search/src/glob.ts:185-216`.

Candidate returns round-robin pairs directly: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242`, especially `239`. Mechanical outputs differ exactly as above. Note shipped standard/base config sets `sampleOverCapGlobResults: false` (`packages/bundle/base/cordis.patch.yml:308-312`; standard preset lines 32-35), so this is a port-parity defect for deployments enabling the documented sampling mode rather than the default inline-head mode; it is also currently unreachable because D3/D9 are more fundamental.

### D5 — residual, critical in the native port: no signal/timeout/grace/bounded-capture/packaged-ripgrep semantics

Oracle refs: `packages/fs/tool-fs-search/src/search-core.ts:203-221`, `229-258`; `packages/util/ripgrep/src/index.ts:14-26`, `38-40`.

Candidate refs: `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:599-652` uses `DSH_RG_PATH` or host `rg`, blocking `Command::output()`, collects unbounded stdout/stderr until process exit, and only then applies the raw output cap. `timeout_ms` and `grace_ms` are unused; no `exec.signal` exists in the native function signature and no `SEARCH_ABORTED` path exists.

### D6 — residual, minor: Unicode literal directory prefixes produce different argv

Oracle uses JS `/^[\w .-]+$/` (`packages/fs/tool-fs-search/src/glob.ts:93-103`); `\w` is ASCII-only. Candidate uses Unicode-aware `char::is_alphanumeric` (`u110a/mod.rs:118-125`). Mechanical argv differs for `é/*.ts`.

### D7 — residual, minor: malformed NDJSON scalar and line-number edge behavior differ

Oracle validates objectness before `type` and accepts JSON numbers at the parser layer (`packages/fs/tool-fs-search/src/grep.ts:136-153`). Candidate checks `type` first and requires `as_u64()` (`u110a/mod.rs:385-403`). Mechanical probe: scalar is silently skipped; negative/fractional line numbers are malformed in candidate. Fractional values would subsequently confront the oracle output integer schema, so the sharpest end-to-end delta is scalar suppression and negative-integer rejection; this remains a small malformed-input edge because genuine ripgrep emits nonnegative integer lines.

### D8 — residual, critical: GPUI search-card renderer is not oracle-equivalent

Oracle refs: copy/copy text `packages/client/ui-primitives/src/SearchBlock.tsx:91-103`, `243-250`; grep shown count `105-116`; summary `118-134`; per-file collapse `136-155`, `230-240`; head/tail expansion and hidden rows `177-220`, `260-275`.

Candidate `rust/crates/client/ui-tool/src/units/u127a/render.rs:769-912` remains a flat boxed list with max height, no copy control, no uncapped summary banner, no per-file collapse, no head/tail expansion/hidden-row interaction. For truncated grep it passes `files.len()` as both `shown` and `files` (`838-847`) rather than matched-line count. The metadata narrowing in `cards.rs:460-509` is close, but D1 prevents production metadata from reaching it.

### D9 — residual, critical: no worker-visible `subprocess` service/projection, so the required injection cannot activate glob/grep

Oracle refs: `packages/fs/tool-fs-search/src/index.ts:70-71` statically injects `subprocess`; `search-core.ts:211-221` calls `spawnRipgrep(ctx.subprocess, ...)`; `packages/util/ripgrep/src/index.ts:38-40` requires `.spawn`.

Candidate refs:
- `@deepseek-ai/dsh-subprocess-local` now has a native host factory: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:200-223`, registered at `659-663`. Therefore the legacy subprocess provider does not publish a live service inside the JS worker.
- `installBridgeProjections` installs tools/systemPrompt/commands/sessionProjections/workingDirectory/connection/webServer/llm/approval/credentials/loader/agents/subagents but no subprocess projection: `node_worker.rs:4708-4786`.
- Injection deliberately does not treat bare native `serviceNames` as live services: `node_worker.rs:2260-2271`.
- Exact grep finds no `makeSubprocess`, subprocess projection, or spawn bridge (`static-grep-evidence.txt`).

Impact: the legacy search module can be mounted, but its static `subprocess` dependency never becomes present in the worker. Activation remains pending before `ctx.tools.register`; in a composition that force-enables the row, glob/grep are absent rather than merely failing inside execute. This is the primary production/runtime reachability defect.

### D10 — stale fleet45 overlap, not a current production defect in the shipped legacy composition: worktree access/cancellation stay worker-local when the oracle plugins are active

Fleet45 reasoned from the mirror's private host-side `WorkingDirectoryService` and its `None` signal arguments (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:49-64`, `95-107`). Exact central43a8 re-inspection shows why that path is not the production oracle search path today:

- `@deepseek-ai/dsh-working-directory` is still explicitly legacy-admitted: `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:718-721`; runtime host log confirms it runs as a legacy module.
- `EvalScope::from_context`/`merge_context` propagate only services actually registered on the native Rust `Context` (`rust/crates/cordis/src/js_bridge/mod.rs:293-315`). Because production `workingDirectory` is legacy rather than host-native, its name is not a native `serviceNames` entry that would preinstall the mirror projection. Runtime host stderr also shows the oracle `fs-sandbox` dependency running as a legacy module at line 332, so the worker can satisfy the working-directory service dependency chain in the legacy plane.
- Legacy services published in the worker are live worker services (`node_worker.rs:1993-2041`), so the search plugin closure's oracle `ctx.workingDirectory.ensure(exec.agent, exec.signal)` uses the oracle TypeScript implementation in the same worker when that plugin is active.
- Mirrored execution creates a worker `AbortController` and passes its signal as `exec.signal`: `node_worker.rs:5889-5916`; the native mirror listens to the host tool signal and calls `abort_invocation`: `js_mirror.rs:198-223`; the worker aborts that controller at `node_worker.rs:6667-6677`.
- `working-directory/access` waterfalls and experimental worktree listeners are likewise worker-local when those legacy/experimental plugins are mounted in the same worker. Thus the oracle locking/cancellation shape is not broken by the mirror's host-side projection in the current shipped composition.

Residual caveat, not counted as a current production defect: if a future/native working-directory provider replaces the legacy worker provider, the mirror host projection still drops signal forwarding and uses a private service (`js_mirror.rs:49-64`, `95-107`; `node_worker.rs:3490-3511`). That is a latent migration hazard, but central43a8 evidence does not justify copying fleet45 D10 as a live glob/grep defect.

## Pass/fail matrix

| Surface / edge | Oracle expectation | central43a8 finding | Status | fleet45 overlap |
|---|---|---|---|---|
| Production glob/grep activation/execution | oracle search tools registered after `subprocess` injection and spawn packaged ripgrep | force-enabled legacy module loads, but worker has no live/projected subprocess service; runtime request header still advertises only `bash` | **fail-runtime** | residual D9 + changed D3 |
| `tool/result.meta` for glob/grep | search shape/paths/files/truncated/total metadata | capture and mirror hard-code/drop metadata | **fail** | residual D1 |
| presenters/concurrency | survive registration | dropped | **fail** | residual D1 |
| wire envelope if meta exists | root `data.meta` | pipeline/batch preserve meta when present | **pass-static** | unchanged pass-static |
| over-cap recovery | complete spill file + locator | no cross-boundary post-execute or spillStore | **fail** | residual D2 |
| production native registration/config/prompt | unconditional product registration | explicit legacy admission; native crate unreferenced; fleet45 narrow backend registration removed | **fail** | residual-changed D3 |
| sampling-enabled glob order | grouped by top-level entry | interleaved round robin | **fail** | residual D4 |
| timeout/cancellation/ripgrep binary | signal-aware bounded packaged subprocess | blocking host `rg`, no timeout/grace/signal | **fail** | residual D5 |
| Unicode pruning argv | ASCII `\w` | Unicode alphanumeric | **fail** | residual D6 |
| malformed scalar / negative line parser edge | oracle errors/accepts as documented | scalar skipped; negative rejected | **fail** | residual D7 |
| worktree cleanup access lock + cancellation | `working-directory/access` coordinates ensure/set with caller cancellation | current legacy working-directory service and optional legacy worktree listeners are worker-local; mirrored exec signal is bridged to a worker AbortController. Fleet45 private-mirror path is a latent future-native hazard, not proven live in shipped composition | **not-current/stale-static** | stale D10 |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` close/oracle-shaped | **pass-static** | unchanged, but blocked by D1 |
| search card visuals/interactions | summary/copy/collapse/expand/head-tail | flat list; wrong grep shown count | **fail** | residual D8 |

## Artifact discipline

Artifacts are text/JSON/scripts only. No binaries, node_modules, target directories, payload caches, extraction trees, or large runtime state copied. The runtime driver deletes `/tmp/dsh51-globgrep-*` in `finally`/cleanup after extracting compact event rows and small host logs.
