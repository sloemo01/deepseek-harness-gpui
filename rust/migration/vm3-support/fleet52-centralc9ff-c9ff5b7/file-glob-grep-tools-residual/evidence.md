# fleet52 file-glob-grep-tools-residual evidence

Lane: `file-glob-grep-tools-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (exact `git show` static inspection; no branch switch)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact time basis: UTC, 2026-11-29.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` names the exact candidate and was copied to `build-manifest-copy.json`. Both binaries verified exactly in `binary-verification.json`:

- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904, manifest built at `2026-11-29T09:59:45.796335+00:00`.
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840.

Runtime is serialized only through `/tmp/dsh52-runtime-lock`. The probe performed atomic `mkdir`, wrote owner/pid, killed no other lane, shut down its host, and released the lock. The targeted exact-binary run facts are in `runtime-summary.json`, `runtime-evidence.jsonl`, and normalized in `runtime-wire-analysis.json`:

- binary built at `2026-11-29T09:59:45.796335+00:00`;
- lock acquired `2026-11-29T10:27:13.893431Z`;
- launch `2026-11-29T10:27:13.894595Z`;
- ready `2026-11-29T10:27:25.132875Z`;
- final wire poll/shutdown finished `2026-11-29T10:27:27.269768Z`, lock released `10:27:29.411941Z`;
- screenshot time is intentionally `null` because this was a headless fd-3 desktop-host wire probe, not GUI automation.

The targeted validation project used the exact shipped `@deepseek-ai/dsh-base` bundle so `tool-fs-search` was active. `host.stderr.log:44` shows `tool-fs-search` launched as a legacy module, with no apply warning; `host.stderr.log:68` reports 101 composed rows, 55 intentional legacy rows, and zero unexpected legacy rows. Nevertheless `session-events-final-response.json` shows the initial `request/header` exposed only `bash`. The explicit prompt asked for the function literally named `glob`; the model emitted `tool/call` name `glob`, and the actual runtime `tool/result` was `Error: unknown tool "glob"` with wire error `ToolNotFoundError`/`UNKNOWN_TOOL` and no `data.meta`. This is direct runtime proof at the exact candidate.

A control run using the shipped `base + web-app` bundles (`preset-profile-*`) also exposed only `bash`; there the model chose bash because no glob tool was model-visible. Runtime lock is now free and `/tmp/dsh52-globgrep-*` temp state is gone. No payload cache or binary is copied to artifacts.

## Oracle behavioral contract

Small excerpts are in `oracle-key-excerpts.txt`; important exact references:

- `packages/fs/tool-fs-search/src/index.ts:1-24` says glob/grep are subprocess-backed over packaged `@vscode/ripgrep`, not shell/system-rg; `index.ts:70-72` injects `tools`, `systemPrompt`, `subprocess`, `workingDirectory`.
- `packages/util/ripgrep/src/index.ts:14-26` resolves only the packaged/sidecar binary and `index.ts:38-40` calls `subprocess.spawn` with `[executable, '--no-config', ...argv]`.
- `packages/fs/tool-fs-search/src/search-core.ts:194-259` resolves the live session workdir through `ctx.workingDirectory.ensure(exec.agent, exec.signal)`, passes bounded stdout/stderr, `graceMs`, and `exec.signal` to spawn, and classifies cancellation as `SEARCH_ABORTED`.
- `glob.ts:349-352` projects `{shape:'paths',paths,truncated,total}` presentation metadata; `glob.ts:368-369` registers call/result presenters; `glob.ts:373-385` uses `tools/post-execute` to spill a complete over-cap result and rewrite recovery text.
- `grep.ts:323-324` projects `{shape:'matches',files,truncated,total}` metadata; `grep.ts:342-343` registers presenters; `grep.ts:347-370` does the over-cap grep spill.
- `glob.ts:185-216` samples over-cap glob paths round-robin but returns `[...taken.values()].flat()`, grouped by top-level entry.
- `grep.ts:136-179` rejects scalar non-object NDJSON and accepts any JavaScript JSON number as `line_number`.
- `SearchBlock.tsx:91-136` copies the complete structured result and counts matched lines; `SearchBlock.tsx:143-155,177-275` implements per-file collapse, head/tail expansion, hidden-row accounting, and summary/copy controls.
- `packages/experimental/worktree/src/archive.ts:85-93` coordinates access into a checkout being reclaimed through `working-directory/access`; `packages/session/working-directory/src/index.ts:168-210` routes `ensure`/`set` through that waterfall with the caller signal.

## Exact candidate findings at c9ff5b75

Candidate excerpts are in `candidate-key-excerpts.txt`, `candidate-worker-events-excerpts.txt`, and mechanical grep evidence in `candidate-grep-evidence.txt`. Relevant file hashes against the fleet45 candidate are included there: `u110a/mod.rs`, `u127a/cards.rs`, and `u030c/service.rs` are byte-identical; bridge/backend/render files changed, but the defects below still read directly from c9ff5b75.

### D1 — residual, critical: mirrored tools cannot produce oracle presentationMeta/presenters/concurrency semantics

Exact candidate `rust/crates/core/tools/src/units/u022a/js_mirror.rs:270-286` constructs every captured JS tool with:

- `output.presentation_meta: None` (`:275-279`),
- `project_content/finalize_content: None`,
- `is_concurrency_safe: None`,
- `present_call: None`,
- `present_result: None`.

The pipeline only creates result metadata when `tool.output.presentation_meta` exists (`rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919`). Therefore even a perfectly executing mirrored oracle `glob`/`grep` closure cannot produce the oracle `shape:'paths'` or `shape:'matches'` metadata. Presenter/concurrency behavior is likewise erased. The batch composer would preserve existing meta into root `data.meta` (`u022b/batch.rs:497-517`), so the wire envelope itself is a static pass, but end-to-end search metadata never reaches it.

### D2 — residual, critical: worker `tools/post-execute` listeners are not in the native post-execute waterfall

The oracle glob/grep spill behavior depends on `ctx.on('tools/post-execute', ...)`. In exact candidate worker code, registrations go into worker-local `lifecycleListeners` (`node_worker.rs:1958`, `2196-2213`, `5677-5689`) and `pluginCtx.waterfall` invokes only `workerEvents.waterfall` (`node_worker.rs:5705-5707`). Exact-candidate grep evidence finds `tools/post-execute` only inside native pipeline types/messages, with no JS-bridge invocation path. The bridge has an explicit `agent/pre-step` invocation path but no corresponding post-execute path. Worker-originated notify frames are only traced at `node_worker.rs:353-360`. Thus the oracle over-cap glob/grep listeners cannot rewrite results or save complete spill artifacts in the hybrid execution path.

### D3 — residual but changed, critical: production remains legacy-admitted with no native factory; the old narrow-backend hand registration is gone/changed

Exact candidate `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:622-625` still explicitly marks `@deepseek-ai/dsh-tool-fs-search` a `LegacyAdmission` “pending native factory implementation”. `rust/crates/boot/app-boot/src/units/u093a/mod.rs:216-227` registers core/host/app factories, and exact grep evidence finds no tool-fs-search factory. Native `execute_glob`/`execute_grep` occur only inside their own crate and are not referenced by production registration.

fleet45's statement about a narrow backend hand-registered simplified native pair is stale in detail: c9ff5b75 rewrote `rust/apps/web/src/backend.rs`; exact grep now finds no `execute_glob`/`execute_grep` there. Instead `backend.rs:2200-2244` activates oracle legacy tooling through `JsBridgePlugin`. That does not fix production or the bridge defects, and `backend.rs:2166-2176` still provides only presence facts for `tools`, `systemPrompt`, and `workingDirectory` in that narrow composition. Classification: residual production defect, changed narrow-backend failure shape.

### D4 — residual, major: native over-cap glob sample ordering differs byte-for-byte

`u110a/mod.rs` is byte-identical to fleet45. Oracle `sampleAcrossTopLevel` returns grouped buckets (`glob.ts:216`). Candidate `rust/crates/fs/tool-fs-search/src/units/u110a/mod.rs:204-242` returns paths in round-robin traversal order. Mechanical probe (`mechanical-comparison.json`) for `['a/1','a/2','a/3','b/1']`, cap 3:

- oracle: `['a/1','a/2','b/1']`
- candidate static transcription: `['a/1','b/1','a/2']`

### D5 — residual, critical: native ripgrep execution lacks oracle process semantics

Oracle requires the packaged binary through the subprocess service with cancellation, tree termination/grace, and bounded capture (`search-core.ts:194-259`, `util/ripgrep/src/index.ts:38-40`). Candidate native `run_ripgrep` at `u110a/mod.rs:597-655` instead:

- resolves `DSH_RG_PATH` or host `rg` (`:608-611`), not the oracle packaged `@vscode/ripgrep`/sidecar;
- uses blocking `Command::output()` with no execution-signal parameter and no `SEARCH_ABORTED` path;
- stores but does not enforce `timeout_ms`/`grace_ms`;
- checks the raw-output cap only after unbounded process completion (`:625-634`).

### D6 — residual, minor: Unicode directory-prefix argv differs

Oracle JavaScript `\w` is ASCII-only (`glob.ts:93-103`). Candidate Rust uses Unicode-aware `char::is_alphanumeric` (`u110a/mod.rs:118-125`). Mechanical probe: pattern `é/*.ts` produces no pruning argv in oracle, but candidate prepends `--glob=!** --glob={é}/`.

### D7 — residual, minor: malformed `rg --json` edge behavior differs

Oracle validates objectness before record type and accepts any JSON number for `line_number` (`grep.ts:136-153`). Candidate checks `type` through `serde_json::Value::get` before object validation and requires `line_number.as_u64()` (`u110a/mod.rs:374-430`). Mechanical probes confirm scalar records are silently skipped, while fractional and negative line numbers are rejected, all opposite the oracle edges.

### D8 — residual, critical: GPUI search-card presentation is not oracle-equivalent

`u127a/cards.rs:460-509` narrowing is close and is a static pass, but `u127a/render.rs:769-912` still renders a fixed simple box: flat file headings/match rows or path rows, `max_h` clipping, and a truncated label. There is no copy control, no uncapped summary banner, no collapsible file groups, no head/tail expansion/hidden-row interaction. For grep truncation it passes `files.len()` as `shown` (`render.rs:837-847`), while oracle `shownCount` counts matched lines across all files (`SearchBlock.tsx:105-116`).

### D9 — residual, critical: no functional `subprocess` projection exists for oracle glob/grep closures

Exact candidate `installBridgeProjections` installs projections for tools, systemPrompt, commands, sessionProjections, workingDirectory, connection, webServer, llm, approval, credentials, loader, agents, and subagents (`node_worker.rs:4795-4873`) — not `subprocess`. Exact grep of the JS bridge finds only the worker-process comments/protocol version for “subprocess”. `EvalScope::from_context` records non-serializable native services only as names (`js_bridge/mod.rs:295-318`), and worker lookup returns `{}` for a named but unprojected service (`node_worker.rs:4885-4900`). Therefore the oracle `ctx.subprocess` object has no `spawn`; `spawnRipgrep` cannot make the required `subprocess.spawn` call. A native `subprocess` service exists in the Rust composition (`sandbox_factories.rs:200-210`), but no bridge projection exposes its methods to legacy JS.

This is latent behind D11 in the current desktop command plane: once registration is wired through, a trivial `*.txt` glob still cannot execute the oracle subprocess path or produce search result/event metadata.

### D10 — residual, major: mirror working-directory behavior bypasses worktree coordination and drops cancellation

The oracle worktree archive registers a `working-directory/access` listener that serializes access into a checkout being reclaimed (`archive.ts:85-93`); oracle `ensure`/`set` pass the caller signal through that waterfall (`working-directory/src/index.ts:168-210`). Exact candidate mirror still constructs a private `WorkingDirectoryService` in `ToolRegistryMirror::new` (`js_mirror.rs:45-64`) rather than using the composition's service/listener topology. Its invocation host supports only `ensure`/`set` and passes `None` instead of the tool cancellation signal (`js_mirror.rs:80-110`). Although the native service implementation has an access-waterfall API (`u030c/service.rs:227-245,486-512`), exact-candidate grep finds no production worktree/access registration outside that unit. The browser backend itself documents agent-ful working-directory resolution as an interop gap (`backend.rs:2166-2176`).


### D11 — new/changed at c9ff5b75, critical: the desktop command plane discards the booted profile tool registry, so even a successfully mirrored glob is unreachable

This is sharper than fleet45. `rust/apps/dsh/src/desktop.rs:166-193` extracts only LLM/default-model/agent-preset/permission/plugin-manager services from the booted profile before calling `install_desktop_remote`; it does not pass the booted runtime's `tools` registry. `rust/apps/dsh/src/desktop_remote.rs:751-768` then opens a fresh `BrowserBackend` with default options. `rust/apps/web/src/backend.rs:2523-2530` creates a fresh empty `ToolRegistry`, registers only native bash, and activates legacy tooling only when `options.legacy_tools` is `Some`; the desktop path uses defaults, so it is `None`. Therefore the profile plane can launch `tool-fs-search` successfully while the session command plane still has no glob/grep registration.

The runtime proof above is exact: `tool-fs-search` legacy module started, initial request tools were `['bash']`, a literal `glob` call returned `UNKNOWN_TOOL`. Even if D1/D2/D9 were fixed inside the worker, this composition split would still prevent desktop glob/grep execution unless the booted tool registry or equivalent mirrored registrations are wired into the command plane.

## Mechanical comparison summary

See `oracle-probe-output.json`, `rust-static-model-output.json`, and `mechanical-comparison.json`. All three probed algorithmic deltas (sample ordering, Unicode argv, malformed JSON edges) mismatch the oracle. The Rust transcription is used only to avoid cargo builds; it is tied to byte-identical exact candidate source and recorded as a probe, not claimed as a compiled test.

## Pass/fail matrix

| Surface | Oracle expectation | c9ff5b75 finding | Status | fleet45 overlap |
|---|---|---|---|---|
| production registration | native or byte-exact oracle composition | still explicit legacy admission, no native factory | fail | D3 residual/changed |
| desktop command-plane tool visibility | booted profile/mirrored tools visible to sessions | fresh BrowserBackend registry exposes only native bash; literal glob is UNKNOWN_TOOL | fail | D11 new/changed |
| trivial glob/grep execution | packaged rg through `ctx.subprocess.spawn` | runtime `UNKNOWN_TOOL` before execution; booted profile registry is discarded, and no subprocess projection exists even if registration is repaired | fail | D11 new/changed plus D9 residual |
| glob `tool/result.meta` | `{shape:'paths',paths,truncated,total}` | mirror always `presentation_meta: None` | fail | D1 residual |
| grep `tool/result.meta` | `{shape:'matches',files,truncated,total}` | mirror always `presentation_meta: None` | fail | D1 residual |
| presenters/concurrency | oracle closures survive registration | hard-coded `None` | fail | D1 residual |
| wire envelope if meta exists | root `data.meta` persisted/emitted | `batch.rs` preserves existing meta correctly | pass-static | unchanged |
| over-cap glob recovery | complete sorted result spill + locator | worker post-execute isolated | fail | D2 residual |
| over-cap grep recovery | complete formatted result spill + locator | worker post-execute isolated | fail | D2 residual |
| glob over-cap sample order | grouped by top-level entry | interleaved round-robin | fail | D4 residual |
| timeout/cancellation/process capture | signal-aware bounded subprocess, `SEARCH_ABORTED` | blocking host-rg `.output()` in native port | fail | D5 residual |
| ripgrep binary | packaged/sidecar oracle binary | host `rg`/`DSH_RG_PATH` in native port | fail | D5 residual |
| Unicode literal argv | ASCII-only pruning predicate | Unicode alphanumeric predicate | fail | D6 residual |
| malformed JSON edge behavior | scalar rejects; any JSON number accepted | scalar skipped; non-u64 rejected | fail | D7 residual |
| search metadata narrowing | strict shape narrowing | `u127a/cards.rs` close/oracle-equivalent | pass-static | unchanged |
| search card UX | summary/copy/collapse/head-tail interactions | simple clipped list; wrong grep shown count | fail | D8 residual |
| worktree cleanup access coordination | caller-signal access waterfall shared with worktree listener | private mirror service, `None` signal, no production listener | fail | D10 residual |
| fresh runtime wire evidence | exact binary under lock | exact binary ran under lock; literal glob call produced `UNKNOWN_TOOL`, meta absent | fail-runtime | new c9ff evidence |

## Artifact discipline

Only text/JSON/scripts were written under this lane artifact directory. No product source was edited; no commit/push/PR/branch switch occurred. No cargo build or dependency installation was run. Temporary runtime state is deleted by `runtime_probe.py` when it launches. `__pycache__` from syntax validation was removed.
