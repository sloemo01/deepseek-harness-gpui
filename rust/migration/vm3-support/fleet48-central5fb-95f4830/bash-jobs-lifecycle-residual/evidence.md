# fleet48 bash jobs lifecycle residual validation

- Candidate/commit inspected: `95f4830e7a686e3877023d3e25579d64674e42f2` via `git show` only.
- fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`; oracle TypeScript HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Generated UTC: `2026-11-29T07:51:22.208081Z`.
- Runtime: not-run/static-only: exact-candidate production behavior functions are byte-identical to fleet45 and the static oracle mismatches are independently decisive. Manifest candidate/sha256/size matched the fresh fleet48 binaries, but no dsh/dsh-gpui process was launched and /tmp/dsh48-runtime-lock was never acquired.
- Binary manifest built_at: `2026-11-29T07:45:08.856644+00:00`; sha256/size verification is in `binary-verification.json`.

## Verdict

FAIL. All 14 fleet45 defects are residual; no relevant defect was fixed or newly introduced in the inspected surfaces. Two matrix rows remain partial static passes (registry/pump and consuming-read mechanics exist), but they do not mitigate the 14 behavioral mismatches.

## Important central5fb delta

`backend.rs` changed substantially, but these behavior-owning functions are byte-identical to fleet45: `bash_result_text`, `native_tool_cwd`, `spawn_native_bash_job_process`, `native_bash_job_output_source`, `start_native_bash_job`, and `register_native_bash_tool` (`blob-continuity.json`). `jobs_factories.rs`, `execute.rs`, and `registry.rs` are byte-identical as whole files. The visible production-composition delta is `attach_controller` at `backend.rs:3219`; that is only the scope token required for job creation, not the oracle `tool-jobs` prompt/subscription/completion-notice pipeline.

## Pass/fail matrix

| row | surface | status | classification | defect |
|---|---|---|---|---|
| BG-01 | run_in_background schema advertisement and output schema | fail | residual | BASH-SCHEMA-BACKGROUND |
| BG-02 | background start acknowledgement | fail | residual | BASH-BG-ACK-TEXT |
| BG-03 | job registration, owner, output pump, durable registered/settled records | pass-static-with-residuals | partial-pass |  |
| BG-04 | job_output consuming cursor/result delivery | pass-static-with-residuals | partial-pass |  |
| BG-05 | job_output concurrency contract | fail | residual | JOBS-OUTPUT-CONCURRENCY |
| BG-06 | wait release and exactly-once completion settlement | fail | residual | JOBS-WAITER-LEAK |
| BG-07 | job tool error identity and kill failure propagation | fail | residual | JOBS-ERROR-IDENTITY |
| BG-08 | completion notices and jobs system prompt in GPUI production composition | fail | residual | JOBS-PRODUCTION-NOTICE-WIRING |
| BG-09 | foreground timeout promotion into background job | fail | residual | BASH-TIMEOUT-PROMOTION-MISSING |
| BG-10 | job_kill reaches running process | fail | residual | JOBS-KILL-LOCKOUT |
| BG-11 | SIGTERM-to-SIGKILL termination escalation | fail | residual | PROC-KILL-ESCALATION |
| BG-12 | process-tree/managed-range termination | fail | residual | PROC-PROCESS-GROUP-ESCAPE |
| BG-13 | background bash terminal outcome detail in job_output/job_list/notices | fail | residual | JOBS-BASH-OUTCOME-DETAIL |
| BG-14 | large-output spill path/drop notices for foreground and job output | fail | residual | BASH-SPILL-LOSS |
| BG-15 | background/foreground cwd projection feeding bash jobs | fail | residual | BASH-CWD-PROJECTION |
| BG-16 | managed DSH_* environment in bash jobs | fail | residual | BASH-ENV-BUILTINS |

## Defects

### BASH-SCHEMA-BACKGROUND — bash run_in_background schema and output schema are not oracle-exact (major, residual)

Expected: Exact oracle description text; timeout text describes promotion semantics; workdir text matches; run_in_background says "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."; output is a closed oneOf covering background/promoted/foreground including spillPath.

Actual at candidate: At 95f4830 the production direct schema still uses shortened paraphrases, hard-coded 120000/600000 timeout text, a shortened background description, and output_schema {"type":"object","additionalProperties":true}; no promoted/closed output schema or spillPath contract is advertised.

Reproduction: Inspect the model-facing bash tool schema in the GPUI production backend and compare field-by-field with the oracle schema. The mismatch is static; no model call is required.

Oracle refs: packages/shell/tool-bash/src/index.ts:414-435, packages/shell/tool-bash/src/index.ts:449-512. Candidate refs: rust/apps/web/src/backend.rs:2360-2380.

### BASH-BG-ACK-TEXT — background start acknowledgement renders bogus no-output/exit-zero text (critical, residual)

Expected: A background start renders exactly `started background job <jobId>`.

Actual at candidate: The production renderer still has no background-kind branch. For the returned `{kind:"background",jobId,cwd}` it emits `(no output)` and, because missing exitCode is not Some(0), appends `[exit code: 0]` through unwrap_or_default.

Reproduction: Start any valid `bash` call with `run_in_background:true`; inspect the model-facing render. Static rendering projection shows `(no output)` plus `[exit code: 0]` instead of the oracle acknowledgement.

Oracle refs: packages/shell/tool-bash/src/index.ts:514-520. Candidate refs: rust/apps/web/src/backend.rs:1705-1754, rust/apps/web/src/backend.rs:2428-2439, rust/apps/web/src/backend.rs:2371-2376.

### BASH-CWD-PROJECTION — bash cwd ignores the working-directory projection/ensure contract (critical, residual)

Expected: Default cwd is resolved through `ctx.workingDirectory.ensure(agent, signal)`, including workspace-root changes and recovery, before relative workdir resolution.

Actual at candidate: Production `native_tool_cwd` still reads only the immutable session header cwd or backend fallback. New exact-candidate comments at 2579-2589 explicitly call agent-ful working-directory resolution a documented interop gap.

Reproduction: Create a session in /tmp/a, append a workspace-root change to /tmp/b, then run `pwd` without workdir. Oracle uses /tmp/b; production remains at header/fallback cwd.

Oracle refs: packages/shell/tool-bash/src/index.ts:534-535, packages/session/working-directory/src/index.ts:155-189. Candidate refs: rust/apps/web/src/backend.rs:1806-1812, rust/apps/web/src/backend.rs:2415-2420, rust/apps/web/src/backend.rs:2579-2589.

### BASH-ENV-BUILTINS — managed DSH_* bash environment is incomplete and incorrect (major, residual)

Expected: Ambient DSH_* values are scrubbed and replaced by `ctx.shellEnv.collect(exec)`: configured DSH_HOME, DSH_SHELL, session id, node executable when applicable, profile/install facts, and registered contributors.

Actual at candidate: Production still manually injects only NO_COLOR/TERM/PAGER/GIT_PAGER/DSH_SHELL/DSH_SESSION_ID and copies host HOME as DSH_HOME; profile/install/node facts and contributors are absent, and configured DSH_HOME is not used.

Reproduction: Run `env | grep ^DSH_ | sort` through production bash and compare with the oracle shellEnv.collect output for the same session/profile.

Oracle refs: packages/shell/shell-env/src/index.ts:101-114, packages/shell/shell-env/src/index.ts:164-200, packages/shell/tool-bash/src/index.ts:536-542. Candidate refs: rust/apps/web/src/backend.rs:2200-2218, rust/apps/web/src/backend.rs:2451-2469.

### BASH-SPILL-LOSS — large output lacks durable complete-output spill paths and is silently truncated/destroyed (critical, residual)

Expected: Configured per-stream memory bounds are enforced while complete streams are written to spill files; foreground/job results expose spillPath and render truncation/drop notices naming those files.

Actual at candidate: Production foreground still reads only a 32KiB tail, exposes no spillPath, does not render the truncated flag, and deletes both temp files on BashTempFiles drop. Background job sources hard-code spill_path None and their temp files are private/deleted with job state.

Reproduction: Produce >32KiB stdout in foreground and inspect result/render; start the same as a background job, force ring loss or inspect JobView.output.spillPaths. No durable complete-output path is exposed.

Oracle refs: packages/shell/bash-local/src/index.ts:100-106, packages/shell/bash-local/src/index.ts:154-168, packages/shell/tool-bash/src/render.ts:11-15, packages/shell/tool-bash/src/render.ts:97-117, packages/jobs/tool-jobs/src/render.ts:75-84. Candidate refs: rust/apps/web/src/backend.rs:1756-1802, rust/apps/web/src/backend.rs:2228-2243, rust/apps/web/src/backend.rs:2514-2517, rust/apps/web/src/backend.rs:2536-2537.

### JOBS-OUTPUT-CONCURRENCY — job_output is incorrectly marked concurrency-safe despite consuming output cursors/notices (major, residual)

Expected: job_output is not concurrency-safe because reads consume cursor/notice state; only job_list is explicitly concurrency-safe.

Actual at candidate: Production still registers job_output with `is_concurrency_safe: Some(Arc::new(|_| true))`. jobs_factories.rs is byte-identical to fleet45.

Reproduction: Issue two parallel job_output calls with unread output; production permits concurrent consuming reads whereas oracle serializes/nonparallelizes the unsafe tool.

Oracle refs: packages/jobs/tool-jobs/src/index.ts:434-547, packages/jobs/tool-jobs/src/index.ts:549-555. Candidate refs: rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:680-701.

### JOBS-WAITER-LEAK — user-steered/aborted job_output waits leak registry waiter ids and corrupt exactly-once settlement delivery (critical, residual)

Expected: The wait is released through the registry wait/abort path, whose normal cleanup unregisters the waiter. Settlement then reports awaited exactly when a live waiter was released and completion delivery happens exactly once.

Actual at candidate: Rust still polls a pinned registry wait future and drops it when user input wins (the outer abort select can drop it too). Dropping a Rust future does not execute registry.rs:861, so waiter_ids stays populated. Settlement treats the stale waiter as awaited and suppresses completion delivery. execute.rs and registry.rs are byte-identical to fleet45.

Reproduction: Start a long background job, call `job_output wait:true`, inject user-authored next-step input, then let the job settle without another wait. Oracle removes the waiter; production leaves waiter_ids populated.

Oracle refs: packages/jobs/tool-jobs/src/index.ts:476-525, packages/jobs/jobs-local/src/index.ts:512-544, packages/jobs/jobs-local/src/index.ts:619-650. Candidate refs: rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170.

### JOBS-ERROR-IDENTITY — job errors lose coded identity and kill failure is collapsed to already-finished (major, residual)

Expected: Unknown/foreign jobs retain JobError identity such as JOB_NOT_FOUND/JOB_FOREIGN_SESSION; a producer cancel failure propagates and leaves lifecycle state unchanged.

Actual at candidate: ComposedJobsFacade still converts registry errors to bare strings/type_error. Its kill facade maps every non-Requested outcome, including Err, to AlreadyFinished; the tool then reports type_error from the follow-up get rather than the coded oracle failure. jobs_factories.rs is byte-identical to fleet45.

Reproduction: Call job_output/job_kill for an unknown or foreign job, or make the producer cancel hook fail; compare error code/name/outcome with oracle.

Oracle refs: packages/jobs/jobs-local/src/index.ts:412-429, packages/jobs/jobs-local/src/index.ts:500-510, packages/jobs/tool-jobs/src/index.ts:599-612. Candidate refs: rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854.

### PROC-KILL-ESCALATION — cancel/kill/timeout lacks SIGTERM grace escalation (critical, residual)

Expected: Abort starts managed-range termination with SIGTERM, then escalates to SIGKILL after the configured grace period.

Actual at candidate: Production calls tokio Child::kill/start_kill immediately when cancellation reaches the child. There is no SIGTERM phase or graceMs. Exact-commit grep finds no SIGTERM/SIGKILL in backend.rs.

Reproduction: Run a command trapping SIGTERM and writing a cleanup marker, then cancel/timeout it. Oracle runs the trap before escalation; production cannot.

Oracle refs: packages/subprocess/subprocess/src/types.ts:84-98, packages/subprocess/subprocess-local/src/spawn.ts:340-390. Candidate refs: rust/apps/web/src/backend.rs:2320-2325, rust/apps/web/src/backend.rs:2496-2506.

### JOBS-PRODUCTION-NOTICE-WIRING — GPUI production direct composition does not wire jobs prompt or completion-notice delivery (critical, residual)

Expected: tool-jobs installs the system-prompt section, inbox/session observers, and a registry settlement subscription that records exactly-once state and injects/follows up a user message sourced as tool-jobs.

Actual at candidate: GPUI desktop still uses BrowserBackend::open_with_options, whose direct composition calls register_tool_jobs_tools. That helper registers only the three tools and explicitly says lifecycle/notice wiring remains root-owned. The root attaches only a registry controller token (needed for job creation) and keeps the returned controller object inert; the only registry subscription is BrowserJobsRegistryFacade API/UI forwarding. No production direct path invokes ToolJobsController.handle_event or deliver_settlement.

Reproduction: In the default GPUI backend start a short background bash job and do not call job_output. Oracle emits a durable tool-jobs completion notice; production has no subscriber that can create one.

Oracle refs: packages/jobs/tool-jobs/src/index.ts:313-432. Candidate refs: rust/apps/dsh/src/desktop.rs:185-193, rust/apps/dsh/src/desktop_remote.rs:681-710, rust/apps/web/src/backend.rs:2947-2985, rust/apps/web/src/backend.rs:3213-3230, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630.

### BASH-TIMEOUT-PROMOTION-MISSING — foreground bash timeout is killed instead of promoted to a live background job in GPUI production (critical, residual)

Expected: When jobs and promotion are composed, every foreground command is registered as a job at start; when the wait expires the command keeps running and a `kind:"promoted"` result carries jobId, timeoutMs, and output so far.

Actual at candidate: Production registers a job only for explicit run_in_background. Foreground execution is outside the registry; timeout immediately kills it and returns kind foreground/timedOut. register_native_bash_tool is byte-identical to fleet45.

Reproduction: Run foreground `sleep 5` with timeoutMs:100 in the GPUI backend. Oracle returns a promoted live job id; production kills sleep and returns a foreground timeout.

Oracle refs: packages/shell/tool-bash/src/index.ts:553-567, packages/shell/tool-bash/src/index.ts:383-397, packages/shell/tool-bash/src/render.ts:77-82. Candidate refs: rust/apps/web/src/backend.rs:2428-2439, rust/apps/web/src/backend.rs:2482-2518.

### JOBS-KILL-LOCKOUT — job_kill normally cannot signal the child because the done future holds the child mutex (critical, residual)

Expected: job_kill invokes the producer cancel hook, which signals the live process before the registry marks stopping/requested.

Actual at candidate: The done future still locks NativeBashJobShared.child across the entire `child.wait().await`. The cancel hook uses try_lock and silently does nothing when the normal wait holds the mutex, yet returns Ok. The registry reports requested/stopping even though no signal was sent, and natural exit is later mislabeled killed.

Reproduction: Start background `exec sleep 30`, let the done future begin waiting, then job_kill it. Oracle terminates promptly; production sleep continues until natural exit because try_lock cannot acquire the mutex.

Oracle refs: packages/jobs/jobs-local/src/index.ts:500-510, packages/shell/tool-bash/src/background.ts:110-160. Candidate refs: rust/apps/web/src/backend.rs:2278-2282, rust/apps/web/src/backend.rs:2319-2326, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800.

### PROC-PROCESS-GROUP-ESCAPE — bash descendants escape timeout/cancel/kill because no managed process group/tree exists (critical, residual)

Expected: The subprocess provider spawns a detached POSIX process group/managed range and signals that range, so shell descendants are terminated with the root.

Actual at candidate: Production still spawns /bin/bash as a plain tokio child with no process_group/pre_exec/setsid or range owner. kill_on_drop/child.kill target only the shell process; children spawned by the command survive.

Reproduction: Run `(sleep 60; echo child-done) & wait`, then timeout or kill the job. Oracle terminates the tree; production at most kills the shell and leaves the descendant behind.

Oracle refs: packages/subprocess/subprocess/src/types.ts:84-98, packages/subprocess/subprocess-local/src/spawn.ts:126-151, packages/subprocess/subprocess-local/src/spawn.ts:456-500. Candidate refs: rust/apps/web/src/backend.rs:2191-2226, rust/apps/web/src/backend.rs:2441-2476, rust/apps/web/src/backend.rs:2496-2506.

### JOBS-BASH-OUTCOME-DETAIL — bash terminal outcome detail omits zero exit codes and signal facts (major, residual)

Expected: Completed bash jobs carry detail `exit code: <code>` including zero; killed jobs carry `signal: SIGKILL`/similar, with kill reasons merged by the registry.

Actual at candidate: Production still omits detail for zero exit, emits detail only for nonzero exits, and uses generic `killed` with no signal. start_native_bash_job is byte-identical to fleet45.

Reproduction: Run background `true`, then inspect job_output/job_list. Oracle includes `[status: completed, exit code: 0]`; production has only `[status: completed]`. Kill a job and compare signal detail.

Oracle refs: packages/shell/tool-bash/src/background.ts:43-64, packages/jobs/tool-jobs/src/render.ts:29-60, packages/jobs/jobs-local/src/index.ts:619-650. Candidate refs: rust/apps/web/src/backend.rs:2284-2304.

## Evidence files

- `static-mechanical-checks.json`: fragment-level comparisons and boolean evidence.
- `source-index.json`: exact line anchors in candidate/oracle sources.
- `blob-continuity.json`: byte/hash continuity from fleet45 to candidate.
- `matrix.json`, `defects.json`, `result.json`: machine-readable verdicts.
- `excerpts/`: small exact-candidate and oracle source excerpts only; no binaries or runtime state.
- `binary-verification.json`: fleet48 manifest and binary hash/mtime verification.
