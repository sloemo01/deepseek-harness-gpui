# fleet46 bash jobs lifecycle residual validation

- Lane: `bash-jobs-lifecycle-residual`
- Candidate: `31fa71b4669701467269b310d760e99e69779a77`
- fleet45 comparison candidate: `94dca89161d346718661593dcac0d0b06be36273`
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail — 14 residual defects, 0 fixed, 0 stale, 0 new**
- Runtime: **not launched / static-only**. Exact-candidate static comparison is independently decisive. `/tmp/dsh46-runtime-lock` was occupied at the initial mkdir attempt and remained occupied by other fleet46 lanes at final check; no lock was stolen, no process tree was launched, and no screenshots exist.

## Runtime-binary freshness

`/Users/devin/dsh-fleet46-runtime/build-manifest.json` names candidate `31fa71b4669701467269b310d760e99e69779a77` and built-at `2026-11-29T06:28:47.371348+00:00`. Both binary sha256 and size values match the manifest exactly:

- `dsh`: `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, 60,176,688 bytes, manifest mtime `2026-11-29T06:28:47.220819+00:00`
- `dsh-gpui`: `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, 58,968,816 bytes, manifest mtime `2026-11-29T06:28:47.279943+00:00`

Because no binary was launched, `binary_built_at` is intentionally empty in `result.json`; `binary_manifest_built_at` records the verified manifest build time.

## What changed since fleet45 — and what did not

Unlike fleet45, `rust/apps/web/src/backend.rs` is **not** byte-identical at this candidate. The exact diff in `candidate-backend-diff-scope.txt` shows central ec5/title/model-selection composition additions (`_title_plane`, `ModelSelectionProjectionUnit`, title installation/facade wiring) plus ignored real-NIM tests. It does not alter the bash/jobs behavior implementation.

`behavior-region-continuity.json` mechanically proves:

- `rust/apps/web/src/backend.rs` lines 1603-2448 — the complete bash renderer/temp-file/cwd/process/job/schema/execute implementation — are byte-identical to fleet45, sha256 `f843d0e85c027938...` region prefix recorded in JSON.
- `BrowserJobsRegistryFacade` old lines 2827-2951 versus candidate lines 2828-2952 are byte-identical after the one-line struct-field shift.
- The exact production statements registering `tool-jobs`, native bash with `Some(jobs_service.clone())`, and `register_tool_jobs_tools` remain present.
- These files are byte-identical to fleet45: `jobs_factories.rs`, `execute.rs`, `registry.rs`, `desktop_remote.rs`, `desktop.rs`, and the UI jobs view file.

Therefore the fleet45 conclusions were not copied blindly: each mismatch below was rechecked at exact candidate source against the same oracle checkout, while the candidate diff was inspected to rule out a hidden lifecycle fix.

## Production path under test

The GPUI production path remains the direct BrowserBackend command plane:

1. `rust/apps/dsh/src/desktop.rs:182-190` calls `install_desktop_remote`.
2. `rust/apps/dsh/src/desktop_remote.rs:667-690` opens `dsh_app_web::backend::BrowserBackend::open`.
3. `rust/apps/web/src/backend.rs:3112-3119` attaches a jobs controller, registers direct native bash, and calls `register_tool_jobs_tools`.
4. `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503` implements that helper as tool registration only.
5. The full plugin wiring at `jobs_factories.rs:511-630` is not used by this direct production path.

`backend.rs:2848-2874` subscribes to the registry only to convert job events into API/UI broadcasts. It never invokes `ToolJobsController.handle_event` or `deliver_settlement` and does not install the jobs system-prompt section.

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

Machine-readable rows are in `matrix.json`; full defect records are in `defects.json`; exact expected/actual fragments and dynamic presence checks are in `static-mechanical-checks.json`.

## Defect summaries and reproduction

### BASH-SCHEMA-BACKGROUND — residual, major

bash run_in_background schema and output schema are not oracle-exact.

- Oracle: packages/shell/tool-bash/src/index.ts:414-435, packages/shell/tool-bash/src/index.ts:449-512
- Candidate: rust/apps/web/src/backend.rs:2257-2282
- Expected: Exact oracle description text; timeout text describes promotion semantics; workdir text matches; run_in_background says "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."; output is a closed oneOf covering background/promoted/foreground including spillPath.
- Actual: Production direct schema uses shortened paraphrases, hard-coded 120000/600000 timeout text, a shortened background description, and output_schema {"type":"object","additionalProperties":true}; no promoted/closed output schema or spillPath contract is advertised.
- Reproduction: Inspect the model-facing bash tool schema in the GPUI production backend and compare field-by-field with the oracle schema. The mismatch is static; no model call is required.
- fleet46 mechanical checks: schema-background-and-output-contract

### BASH-BG-ACK-TEXT — residual, critical

background start acknowledgement renders bogus no-output/exit-zero text.

- Oracle: packages/shell/tool-bash/src/index.ts:514-520
- Candidate: rust/apps/web/src/backend.rs:1607-1656, rust/apps/web/src/backend.rs:2273-2278, rust/apps/web/src/backend.rs:2330-2341
- Expected: A background start renders exactly `started background job <jobId>`.
- Actual: The production renderer has no background-kind branch. For the returned `{kind:"background",jobId,cwd}` it emits `(no output)` and, because missing exitCode is not Some(0), appends `[exit code: 0]` through unwrap_or_default.
- Reproduction: Start any valid `bash` call with `run_in_background:true`; inspect the model-facing render. Static rendering projection shows `(no output)` plus `[exit code: 0]` instead of the oracle acknowledgement.
- fleet46 mechanical checks: background-acknowledgement-render

### BASH-CWD-PROJECTION — residual, critical

bash cwd ignores the working-directory projection/ensure contract.

- Oracle: packages/shell/tool-bash/src/index.ts:534-535, packages/session/working-directory/src/index.ts:155-189
- Candidate: rust/apps/web/src/backend.rs:1708-1714, rust/apps/web/src/backend.rs:2317-2322
- Expected: Default cwd is resolved through `ctx.workingDirectory.ensure(agent, signal)`, including workspace-root changes and recovery, before relative workdir resolution.
- Actual: Production `native_tool_cwd` reads only the immutable session header cwd or backend fallback; no working-directory service/projection is consulted.
- Reproduction: Create a session in /tmp/a, append a workspace-root change to /tmp/b, then run `pwd` without workdir. Oracle uses /tmp/b; production remains at header/fallback cwd.
- fleet46 mechanical checks: spill-cwd-env-contract

### BASH-ENV-BUILTINS — residual, major

managed DSH_* bash environment is incomplete and incorrect.

- Oracle: packages/shell/shell-env/src/index.ts:101-114, packages/shell/shell-env/src/index.ts:164-200, packages/shell/tool-bash/src/index.ts:536-542
- Candidate: rust/apps/web/src/backend.rs:2102-2120, rust/apps/web/src/backend.rs:2353-2371
- Expected: Ambient DSH_* values are scrubbed and replaced by `ctx.shellEnv.collect(exec)`: configured DSH_HOME, DSH_SHELL, session id, node executable when applicable, profile/install facts, and registered contributors.
- Actual: Production manually injects only NO_COLOR/TERM/PAGER/GIT_PAGER/DSH_SHELL/DSH_SESSION_ID and copies host HOME as DSH_HOME; profile/install/node facts and contributors are absent, and configured DSH_HOME is not used.
- Reproduction: Run `env | grep ^DSH_ | sort` through production bash and compare with the oracle shellEnv.collect output for the same session/profile.
- fleet46 mechanical checks: spill-cwd-env-contract

### BASH-SPILL-LOSS — residual, critical

large output lacks durable complete-output spill paths and is silently truncated/destroyed.

- Oracle: packages/shell/bash-local/src/index.ts:100-106, packages/shell/bash-local/src/index.ts:154-168, packages/shell/tool-bash/src/render.ts:11-15, packages/shell/tool-bash/src/render.ts:97-117, packages/jobs/tool-jobs/src/render.ts:75-84
- Candidate: rust/apps/web/src/backend.rs:1658-1704, rust/apps/web/src/backend.rs:2130-2144, rust/apps/web/src/backend.rs:2416-2419, rust/apps/web/src/backend.rs:2438-2440
- Expected: Configured per-stream memory bounds are enforced while complete streams are written to spill files; foreground/job results expose spillPath and render truncation/drop notices naming those files.
- Actual: Production foreground reads only a 32KiB tail, exposes no spillPath, does not render the truncated flag, and deletes both temp files on BashTempFiles drop. Background job sources hard-code spill_path None and their temp files are private/deleted with job state.
- Reproduction: Produce >32KiB stdout in foreground and inspect result/render; start the same as a background job, force ring loss or inspect JobView.output.spillPaths. No durable complete-output path is exposed.
- fleet46 mechanical checks: spill-cwd-env-contract

### JOBS-OUTPUT-CONCURRENCY — residual, major

job_output is incorrectly marked concurrency-safe despite consuming output cursors/notices.

- Oracle: packages/jobs/tool-jobs/src/index.ts:434-547, packages/jobs/tool-jobs/src/index.ts:549-555
- Candidate: rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701
- Expected: job_output is not concurrency-safe because reads consume cursor/notice state; only job_list is explicitly concurrency-safe.
- Actual: Production registers job_output with `is_concurrency_safe: Some(Arc::new(|_| true))`.
- Reproduction: Issue two parallel job_output calls with unread output; production permits concurrent consuming reads whereas oracle serializes/nonparallelizes the unsafe tool.
- fleet46 mechanical checks: job-output-concurrency

### JOBS-WAITER-LEAK — residual, critical

user-steered/aborted job_output waits leak registry waiter ids and corrupt exactly-once settlement delivery.

- Oracle: packages/jobs/tool-jobs/src/index.ts:476-525, packages/jobs/jobs-local/src/index.ts:512-544, packages/jobs/jobs-local/src/index.ts:619-650
- Candidate: rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170
- Expected: The wait is released through the registry wait/abort path, whose normal cleanup unregisters the waiter. Settlement then reports awaited exactly when a live waiter was released and completion delivery happens exactly once.
- Actual: Rust polls a pinned registry wait future and drops it when user input wins (the outer abort select can drop it too). Dropping a Rust future does not execute registry.rs:861, so waiter_ids stays populated. Settlement treats the stale waiter as awaited and suppresses completion delivery.
- Reproduction: Start a long background job, call `job_output wait:true`, inject user-authored next-step input, then let the job settle without another wait. Oracle removes the waiter; production leaves waiter_ids populated.
- fleet46 mechanical checks: wait-user-steer-cleanup

### JOBS-ERROR-IDENTITY — residual, major

job errors lose coded identity and kill failure is collapsed to already-finished.

- Oracle: packages/jobs/jobs-local/src/index.ts:412-429, packages/jobs/jobs-local/src/index.ts:500-510, packages/jobs/tool-jobs/src/index.ts:599-612
- Candidate: rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854
- Expected: Unknown/foreign jobs retain JobError identity such as JOB_NOT_FOUND/JOB_FOREIGN_SESSION; a producer cancel failure propagates and leaves lifecycle state unchanged.
- Actual: ComposedJobsFacade converts registry errors to bare strings/type_error. Its kill facade maps every non-Requested outcome, including Err, to AlreadyFinished; the tool then reports type_error from the follow-up get rather than the coded oracle failure.
- Reproduction: Call job_output/job_kill for an unknown or foreign job, or make the producer cancel hook fail; compare error code/name/outcome with oracle.
- fleet46 mechanical checks: job-error-identity

### PROC-KILL-ESCALATION — residual, critical

cancel/kill/timeout lacks SIGTERM grace escalation.

- Oracle: packages/subprocess/subprocess/src/types.ts:84-98, packages/subprocess/subprocess-local/src/spawn.ts:340-390
- Candidate: rust/apps/web/src/backend.rs:2221-2227, rust/apps/web/src/backend.rs:2398-2408
- Expected: Abort starts managed-range termination with SIGTERM, then escalates to SIGKILL after the configured grace period.
- Actual: Production calls tokio Child::kill/start_kill immediately when cancellation reaches the child. There is no SIGTERM phase or graceMs.
- Reproduction: Run a command trapping SIGTERM and writing a cleanup marker, then cancel/timeout it. Oracle runs the trap before escalation; production cannot.
- fleet46 mechanical checks: kill-lockout-and-process-control

### JOBS-PRODUCTION-NOTICE-WIRING — residual, critical

GPUI production direct composition does not wire jobs prompt or completion-notice delivery.

- Oracle: packages/jobs/tool-jobs/src/index.ts:313-432
- Candidate: rust/apps/dsh/src/desktop.rs:182-190, rust/apps/dsh/src/desktop_remote.rs:667-690, rust/apps/web/src/backend.rs:2848-2874, rust/apps/web/src/backend.rs:3112-3119, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:467-503, rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-630
- Expected: tool-jobs installs the system-prompt section, inbox/session observers, and a registry settlement subscription that records exactly-once state and injects/follows up a user message sourced as tool-jobs.
- Actual: GPUI desktop still uses BrowserBackend::open, which directly calls register_tool_jobs_tools. That helper deliberately registers only the three tools; no production direct path installs the prompt section, inbox/session observers, ToolJobsController.handle_event subscription, or deliver_settlement. The backend registry subscription at candidate lines 2848-2874 only forwards API/UI job events. Central ec5 added title/model-selection composition nearby but did not alter this jobs wiring.
- Reproduction: In the default GPUI backend start a short background bash job and do not call job_output. Oracle emits a durable tool-jobs completion notice; production has no subscriber that can create one.
- fleet46 mechanical checks: production-completion-notice-wiring

### BASH-TIMEOUT-PROMOTION-MISSING — residual, critical

foreground bash timeout is killed instead of promoted to a live background job in GPUI production.

- Oracle: packages/shell/tool-bash/src/index.ts:553-567, packages/shell/tool-bash/src/index.ts:383-397, packages/shell/tool-bash/src/render.ts:77-82
- Candidate: rust/apps/web/src/backend.rs:2330-2342, rust/apps/web/src/backend.rs:2384-2419
- Expected: When jobs and promotion are composed, every foreground command is registered as a job at start; when the wait expires the command keeps running and a `kind:"promoted"` result carries jobId, timeoutMs, and output so far.
- Actual: Production registers a job only for explicit run_in_background. Foreground execution is outside the registry; timeout immediately kills it and returns kind foreground/timedOut.
- Reproduction: Run foreground `sleep 5` with timeoutMs:100 in the GPUI backend. Oracle returns a promoted live job id; production kills sleep and returns a foreground timeout.
- fleet46 mechanical checks: foreground-timeout-promotion

### JOBS-KILL-LOCKOUT — residual, critical

job_kill normally cannot signal the child because the done future holds the child mutex.

- Oracle: packages/jobs/jobs-local/src/index.ts:500-510, packages/shell/tool-bash/src/background.ts:110-160
- Candidate: rust/apps/web/src/backend.rs:2180-2184, rust/apps/web/src/backend.rs:2221-2227, rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800
- Expected: job_kill invokes the producer cancel hook, which signals the live process before the registry marks stopping/requested.
- Actual: The done future locks NativeBashJobShared.child across the entire `child.wait().await`. The cancel hook uses try_lock and silently does nothing when the normal wait holds the mutex, yet returns Ok. The registry reports requested/stopping even though no signal was sent, and natural exit is later mislabeled killed.
- Reproduction: Start background `exec sleep 30`, let the done future begin waiting, then job_kill it. Oracle terminates promptly; production sleep continues until natural exit because try_lock cannot acquire the mutex.
- fleet46 mechanical checks: kill-lockout-and-process-control

### PROC-PROCESS-GROUP-ESCAPE — residual, critical

bash descendants escape timeout/cancel/kill because no managed process group/tree exists.

- Oracle: packages/subprocess/subprocess/src/types.ts:84-98, packages/subprocess/subprocess-local/src/spawn.ts:126-151, packages/subprocess/subprocess-local/src/spawn.ts:456-500
- Candidate: rust/apps/web/src/backend.rs:2093-2101, rust/apps/web/src/backend.rs:2343-2352, rust/apps/web/src/backend.rs:2398-2408
- Expected: The subprocess provider spawns a detached POSIX process group/managed range and signals that range, so shell descendants are terminated with the root.
- Actual: Production spawns /bin/bash as a plain tokio child with no process_group/pre_exec/setsid or range owner. kill_on_drop/child.kill target only the shell process; children spawned by the command survive.
- Reproduction: Run `(sleep 60; echo child-done) & wait`, then timeout or kill the job. Oracle terminates the tree; production at most kills the shell and leaves the descendant behind.
- fleet46 mechanical checks: kill-lockout-and-process-control

### JOBS-BASH-OUTCOME-DETAIL — residual, major

bash terminal outcome detail omits zero exit codes and signal facts.

- Oracle: packages/shell/tool-bash/src/background.ts:43-64, packages/jobs/tool-jobs/src/render.ts:29-60, packages/jobs/jobs-local/src/index.ts:619-650
- Candidate: rust/apps/web/src/backend.rs:2186-2205
- Expected: Completed bash jobs carry detail `exit code: <code>` including zero; killed jobs carry `signal: SIGKILL`/similar, with kill reasons merged by the registry.
- Actual: Production omits detail for zero exit, emits detail only for nonzero exits, and uses generic `killed` with no signal.
- Reproduction: Run background `true`, then inspect job_output/job_list. Oracle includes `[status: completed, exit code: 0]`; production has only `[status: completed]`. Kill a job and compare signal detail.
- fleet46 mechanical checks: bash-terminal-outcome-detail

## Classification notes

- `residual` here is relative to fleet45 central028: the external contract still fails at exact candidate `31fa71b4669701467269b310d760e99e69779a77`.
- No defect is marked fixed: all fourteen fleet45 defect conditions remain mechanically present.
- No defect is marked stale: the direct production path still exists and remains wired the same way.
- No new defect was counted: the candidate backend diff in scope is title/model-selection composition plus tests, not a new bash/jobs lifecycle divergence.
- CWD/env rows overlap the sibling foreground lane but are retained for continuity because fleet45's same lane counted them and they also feed background job execution.

## Artifact index

- `result.json`, `matrix.json`, `defects.json`, `static-mechanical-checks.json`
- `blob-continuity.json`, `behavior-region-continuity.json`, `candidate-backend-diff-scope.txt`
- `binary-verification.json`, `binary-verification.txt`, `runtime-lock.txt`, `timestamps.txt`, `commands.log`
- `generate-evidence.py`, `generate-results.py` — exact small scripts used to assemble evidence/results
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
