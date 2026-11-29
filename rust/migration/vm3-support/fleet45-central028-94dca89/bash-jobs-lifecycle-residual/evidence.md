# fleet45 bash jobs lifecycle residual validation

- Lane: `bash-jobs-lifecycle-residual`
- Candidate: `94dca89161d346718661593dcac0d0b06be36273`
- fleet44 comparison candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail — 14 residual defects, 0 fixed, 0 stale, 0 new**
- Runtime: **not launched / static-only**. The manifest was present, fresh, and hash-verified, but the exact production behavior-owning files are byte-identical to fleet44 and the oracle mismatch is statically decisive. No `dsh`/`dsh-gpui` process was launched, no runtime lock was acquired, and no screenshots exist.

## Runtime-binary freshness

`/Users/devin/dsh-fleet45-runtime/build-manifest.json` names candidate `94dca89161d346718661593dcac0d0b06be36273` and built-at `2026-11-29T06:01:22.763363+00:00`. Both binary sha256 and size values match the manifest exactly:

- `dsh`: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, 59,586,688 bytes, manifest mtime `2026-11-29T06:01:22.555485+00:00`
- `dsh-gpui`: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, 58,362,464 bytes, manifest mtime `2026-11-29T06:01:22.634499+00:00`

Because no binary was launched, `binary_built_at` is intentionally empty in `result.json` even though `binary_manifest_built_at` is recorded.

## Exact-candidate continuity since fleet44

`blob-continuity.json` mechanically compares fleet44 central26c6 with exact fleet45 candidate source. These production behavior-owning files are byte-identical:

- `rust/apps/web/src/backend.rs` — sha256 `bea8ce734a03250f99bf9beefcdb594a44bef7ab15066b5989d279fdde7d5800`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs` — sha256 `9b5e843bde3a85a7f691337d6607f12795a55f7b726d813e34626eea6ba73d20`
- `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs` — sha256 `fb70fc3fd3b2a664dcf759e62d67556351e73abe53584c245ec85f0f6afad4e6`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs` — sha256 `80fc6db89b7e486701fc03e12ec6dcab445bebc18b6c03c8497a47423de04a9d`
- `rust/apps/dsh/src/desktop_remote.rs` — sha256 `80e2c301635e7c8ed27c52bfc40d0b4924fc0af8b9486bf33221ecb3e4aa57d7`
- `rust/apps/dsh/src/desktop.rs` — sha256 `b11df95275f9c5c3a1934f458ba5c68f64c88436061351df56ef6fc618c84684`

The central028/wave26 diff does touch `rust/crates/client/ui-jobs/src/units/u158a/views.rs` (spinner geometry, click propagation, settled-row presentation), but that file is UI presentation; it does not alter the production bash/jobs schema, executor, registry, lifecycle, completion-notice, or process-control behavior inspected here.

## Production path under test

The GPUI production path is still the direct BrowserBackend command plane:

1. `rust/apps/dsh/src/desktop.rs:182-190` calls `install_desktop_remote`.
2. `rust/apps/dsh/src/desktop_remote.rs:667-690` opens `dsh_app_web::backend::BrowserBackend::open`.
3. `rust/apps/web/src/backend.rs:3108-3115` attaches a jobs controller, registers the direct native bash tool, and calls `register_tool_jobs_tools`.
4. `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503` documents and implements that helper as tool registration only; lifecycle/notice wiring remains composition-root owned.
5. The full plugin wiring exists at `jobs_factories.rs:511-630`, but the GPUI direct composition does not use that plugin apply path.

`backend.rs:2847-2873` does contain a registry subscription, but it only converts job events into API/UI broadcast events. It never invokes `ToolJobsController.handle_event` or `deliver_settlement` and does not install the jobs system-prompt section.

## Pass/fail matrix

| Row | Surface | Result | Defect |
|---|---|---:|---|
| BG-01 | run_in_background schema/output schema | fail | BASH-SCHEMA-BACKGROUND |
| BG-02 | background start acknowledgement | fail | BASH-BG-ACK-TEXT |
| BG-03 | registration/owner/output pump/durable records | pass-static-with-residuals | — |
| BG-04 | consuming cursor/result delivery mechanics | pass-static-with-residuals | — |
| BG-05 | job_output concurrency | fail | JOBS-OUTPUT-CONCURRENCY |
| BG-06 | wait release/exactly-once settlement | fail | JOBS-WAITER-LEAK |
| BG-07 | error identity/kill failure propagation | fail | JOBS-ERROR-IDENTITY |
| BG-08 | completion notices/system prompt wiring | fail | JOBS-PRODUCTION-NOTICE-WIRING |
| BG-09 | timeout promotion | fail | BASH-TIMEOUT-PROMOTION-MISSING |
| BG-10 | kill reaches process | fail | JOBS-KILL-LOCKOUT |
| BG-11 | SIGTERM→SIGKILL escalation | fail | PROC-KILL-ESCALATION |
| BG-12 | process-tree termination | fail | PROC-PROCESS-GROUP-ESCAPE |
| BG-13 | terminal outcome detail | fail | JOBS-BASH-OUTCOME-DETAIL |
| BG-14 | spill paths/truncation notices | fail | BASH-SPILL-LOSS |
| BG-15 | cwd projection feeding jobs | fail | BASH-CWD-PROJECTION |
| BG-16 | managed DSH_* environment | fail | BASH-ENV-BUILTINS |

Machine-readable rows are in `matrix.json`; full defect records are in `defects.json`; exact expected/actual fragments are in `static-mechanical-checks.json`.

## Defect summaries and reproduction

### BASH-SCHEMA-BACKGROUND — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:414-435,449-512` exact schema text and closed oneOf output schema. Candidate `rust/apps/web/src/backend.rs:2257-2282` uses paraphrased text, shortened run_in_background text, hard-coded timeout wording, and `additionalProperties:true` output. Reproduce by inspecting the model-facing bash schema; no model call needed.

### BASH-BG-ACK-TEXT — residual, critical

Oracle `tool-bash/src/index.ts:514-520` renders `started background job <jobId>`. Candidate `backend.rs:1607-1656,2273-2278,2330-2341` sends the background value through a foreground renderer. It renders `(no output)` and appends `[exit code: 0]` because absent exitCode unwraps to zero. Reproduce by starting any background bash job and reading its tool result text.

### BASH-CWD-PROJECTION — residual, critical

Oracle `tool-bash/src/index.ts:534-535` resolves through `ctx.workingDirectory.ensure`. Candidate `backend.rs:1708-1714,2317-2322` uses immutable header cwd/fallback. Reproduce by changing workspace root after session creation and running `pwd` without explicit workdir.

### BASH-ENV-BUILTINS — residual, major

Oracle `shell-env/src/index.ts:164-200` collects a complete trusted registry snapshot. Candidate `backend.rs:2102-2120,2353-2371` hard-codes a small subset and copies host HOME as DSH_HOME. Reproduce with `env | grep ^DSH_ | sort` and compare configured profile/install/node/session facts.

### BASH-SPILL-LOSS — residual, critical

Oracle `bash-local/src/index.ts:100-106,154-168` plus renderers preserve complete output in spill files and expose paths. Candidate `backend.rs:1658-1704,2130-2144,2416-2419,2438-2440` reads a 32KiB tail, omits spillPath, never renders truncation, hard-codes job source spill_path None, and deletes temp files on drop. Reproduce with output larger than 32KiB in foreground or background.

### JOBS-OUTPUT-CONCURRENCY — residual, major

Oracle marks only job_list concurrency-safe; job_output consumes cursor/notice state (`tool-jobs/src/index.ts:434-555`). Candidate `jobs_factories.rs:679-701` marks job_output safe. Reproduce with two parallel job_output calls over unread output.

### JOBS-WAITER-LEAK — residual, critical

Oracle releases a user-steered wait through registry cancellation cleanup (`tool-jobs/src/index.ts:476-525`; `jobs-local/src/index.ts:512-544`). Candidate `execute.rs:194-224` drops the pinned registry wait future; removal at `registry.rs:861` never executes. The stale waiter makes settlement `awaited` at `registry.rs:1152-1170` and suppresses completion delivery. Reproduce with a long job, `job_output wait:true`, user next-step input, then natural settlement.

### JOBS-ERROR-IDENTITY — residual, major

Oracle preserves `JOB_NOT_FOUND`/`JOB_FOREIGN_SESSION` and propagates cancel-hook failure (`jobs-local/src/index.ts:412-429,500-510`). Candidate `jobs_factories.rs:356-405` erases errors to strings/type_error and maps every non-Requested kill result, including Err, to AlreadyFinished. Reproduce with unknown/foreign job ids or a failing cancel hook.

### PROC-KILL-ESCALATION — residual, critical

Oracle subprocess termination is SIGTERM then SIGKILL after grace (`subprocess/src/types.ts:84-98`; `subprocess-local/src/spawn.ts:340-390`). Candidate uses immediate `child.kill`/`start_kill` (`backend.rs:2221-2227,2398-2408`). Reproduce using a command that traps SIGTERM and writes a cleanup marker.

### JOBS-PRODUCTION-NOTICE-WIRING — residual, critical

Oracle installs the jobs system-prompt section and a settlement subscriber that injects/follows up exactly-once completion notices (`tool-jobs/src/index.ts:313-432`). GPUI production uses direct `BrowserBackend` composition (`desktop.rs:182-190`; `desktop_remote.rs:667-690`; `backend.rs:3108-3115`) and the direct helper registers only tools (`jobs_factories.rs:467-503`). The full plugin wiring at `jobs_factories.rs:511-630` is not on this path. Reproduce by starting a short background job and never calling job_output: no tool-jobs user message can be created.

### BASH-TIMEOUT-PROMOTION-MISSING — residual, critical

Oracle registers foreground work as a job up front and returns kind promoted when the wait expires (`tool-bash/src/index.ts:553-567`). Candidate only starts a job for explicit run_in_background; foreground timeout kills the child (`backend.rs:2330-2342,2384-2419`). Reproduce with `sleep 5` and `timeoutMs:100`.

### JOBS-KILL-LOCKOUT — residual, critical

Oracle cancel hook signals the live process before stopping state (`jobs-local/src/index.ts:500-510`). Candidate's done future holds the child mutex across `child.wait().await` (`backend.rs:2180-2184`); cancel uses `try_lock` and returns Ok even when it cannot signal (`backend.rs:2221-2227`). Reproduce with background `exec sleep 30`, then job_kill; the sleep continues.

### PROC-PROCESS-GROUP-ESCAPE — residual, critical

Oracle spawns a detached POSIX process group/managed range and signals it (`subprocess-local/src/spawn.ts:126-151,456-500`). Candidate spawns a plain tokio `/bin/bash` child with no process group/setsid/range owner (`backend.rs:2093-2101,2343-2352`). Reproduce with `(sleep 60; echo child-done) & wait`, then timeout/kill; descendants survive.

### JOBS-BASH-OUTCOME-DETAIL — residual, major

Oracle completed jobs carry `exit code: <code>` including zero and killed jobs carry signal detail (`tool-bash/src/background.ts:43-64`). Candidate omits zero-exit detail and uses generic `killed` (`backend.rs:2186-2205`). Reproduce with background `true` and inspect job_output/job_list; compare a killed job.

## Classification notes

- `residual` here is relative to fleet44: the external contract still fails at exact candidate `94dca89161d346718661593dcac0d0b06be36273`. The five defects first introduced/identified as new in fleet44 are now residual because they remain unfixed one fleet later; their original fleet44 classifications are preserved in `defects.json`.
- No defect is marked stale: the direct production path still exists and is unchanged.
- No new defect was added: central028/wave26 changes in scope are UI-only and do not create a new lifecycle behavior divergence beyond the already counted direct-production failures.
- CWD/env rows overlap the sibling foreground lane but are retained for continuity because fleet44's same lane counted them and they also feed background job execution.

## Artifact index

- `result.json`, `matrix.json`, `defects.json`, `static-mechanical-checks.json`
- `blob-continuity.json`
- `binary-verification.json`, `binary-verification.txt`, `timestamps.txt`
- `commands.log`
- `static-evidence-generator.py`, `result-generator.py` — exact small scripts used to assemble excerpts/results
- `excerpts/rust-production-bash-direct.txt`
- `excerpts/rust-production-composition.txt`
- `excerpts/rust-jobs.txt`
- `excerpts/rust-job-wait.txt`
- `excerpts/rust-job-registry.txt`
- `excerpts/oracle-bash.txt`
- `excerpts/oracle-jobs.txt`
- `excerpts/oracle-job-registry.txt`
- `excerpts/oracle-process.txt`
- `excerpts/production-notice-wiring-grep.txt`
- `excerpts/production-process-grep.txt`

Only small JSON/text excerpts/logs/scripts are present. No binaries, `node_modules`, dependency payloads, target directories, extraction trees, isolated-home payload caches, screenshots, or runtime state were copied.
