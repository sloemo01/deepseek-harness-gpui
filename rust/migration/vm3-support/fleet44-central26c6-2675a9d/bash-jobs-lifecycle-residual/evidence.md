# fleet44 bash/jobs lifecycle residual validation

- Lane: `bash-jobs-lifecycle-residual`
- Candidate validated exactly: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Central integration ancestor verified: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- TypeScript oracle checkout/commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T05:37:09.994563Z`
- Verdict: **fail** — 9 fleet40 contract failures remain residual in externally relevant production behavior, and 5 new central26c6 production-composition defects were found (14 total).

## Production-path correction to fleet40

Fleet40 primarily analyzed the Cordis/plugin `sandbox_factories.rs` implementation. At this candidate, the actual desktop/GPUI path is different: `rust/apps/dsh/src/desktop.rs:172-190` invokes `install_desktop_remote`, which calls `BrowserBackend::open`, whose default options use `legacy_tools: None` (`rust/apps/web/src/backend.rs:1526-1536`); the backend directly registers its own native bash implementation (`backend.rs:2257-2452`) and direct job tools (`backend.rs:3102-3115`). Therefore this report treats that direct implementation as authoritative for externally perceptible GPUI behavior. The older plugin-path excerpts are retained as secondary continuity evidence, not as the production verdict.

## Runtime freshness and serialization

- `/Users/devin/dsh-fleet44-runtime/build-manifest.json` exists, names the exact candidate, and both binary sha256 values and sizes matched (`binary-verification.txt`).
- Manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`; local file mtimes: `2026-11-29T05:19:42/43+00:00`.
- No `dsh`/`dsh-gpui` process was launched. `/tmp/dsh44-runtime-lock` was present and owned by other fleet lanes at each check; this lane did not steal it (`runtime-lock.log`). Runtime behavior is therefore unmeasured, not passed. The static production-path evidence below is independently decisive.

## Mechanical freshness comparison

`blob-continuity.json` shows several fleet40 plugin-path files are byte-identical. That alone would have been insufficient because wave26 introduced the direct production backend path described above. `excerpts/jobs-factories-fleet40-to-candidate.diff` shows the jobs factory change is additive exposure plus `register_tool_jobs_tools`; the production composition defect comes from how that helper is used without plugin lifecycle wiring.

## Pass/fail matrix

| id | surface | status | fleet40 classification | defect | evidence |
|---|---|---|---|---|---|
| FG-01 | foreground bash stdout/stderr/exit/timeout rendering | fail | changed-regression | BASH-SPILL-LOSS;BASH-TIMEOUT-PROMOTION-MISSING | oracle `tool-bash render.ts/index.ts exact foreground rendering`; Rust `apps/web/src/backend.rs:1607-1656,2343-2440` |
| FG-02 | foreground workdir resolution shape | fail | residual | BASH-CWD-PROJECTION | oracle `packages/shell/tool-bash/src/index.ts:534-535`; Rust `backend.rs:1708-1714,2317-2322` |
| FG-03 | foreground managed DSH_* environment | fail | residual | BASH-ENV-BUILTINS | oracle `shell-env/src/index.ts:164-200`; Rust `backend.rs:2353-2371` |
| FG-04 | foreground output truncation spill file | fail | residual | BASH-SPILL-LOSS | oracle `bash-local/src/index.ts:100-106,154-168`; Rust `backend.rs:1658-1704,2416-2419,2438-2440` |
| FG-05 | foreground timeout promotes to background job | fail | new-regression | BASH-TIMEOUT-PROMOTION-MISSING | oracle `tool-bash/src/index.ts:553-567,383-397`; Rust `backend.rs:2330-2342,2406-2419` |
| BG-01 | run_in_background schema advertisement/exact text | fail | residual | BASH-SCHEMA-BACKGROUND | oracle `tool-bash/src/index.ts:414-435`; Rust `backend.rs:2257-2282` |
| BG-02 | background start acknowledgement | fail | residual-changed | BASH-BG-ACK-TEXT | oracle `tool-bash/src/index.ts:514-520`; Rust `backend.rs:1607-1656,2330-2341` |
| BG-03 | registration, owner, output pump, durable registered/settled records | pass-static-with-residuals | unchanged-pass-with-production-residuals |  | oracle `jobs-local/src/index.ts:217-323,459-479`; Rust `backend.rs:2147-2255; registry.rs:514-700,1031-1076` |
| BG-04 | job_output consuming cursor/result delivery | pass-static-with-residuals | unchanged-pass-with-residuals |  | oracle `jobs-local/src/index.ts:481-498; tool-jobs/src/index.ts:460-545`; Rust `registry.rs:729-752; jobs_factories.rs:635-718` |
| BG-05 | job_output concurrency contract | fail | residual | JOBS-OUTPUT-CONCURRENCY | oracle `tool-jobs/src/index.ts:434-555`; Rust `jobs_factories.rs:679-701; backend.rs:3111-3115` |
| BG-06 | wait release and exactly-once completion settlement | fail | residual | JOBS-WAITER-LEAK | oracle `tool-jobs/src/index.ts:476-525; jobs-local/src/index.ts:512-544,619-650`; Rust `execute.rs:194-224; registry.rs:837-865,1152-1170` |
| BG-07 | job_list projection | pass-static | unchanged-pass |  | oracle `tool-jobs/src/index.ts:549-569`; Rust `jobs_factories.rs:770-799` |
| BG-08 | job_kill cancellation outcome/reason merge and process delivery | fail | new-regression | JOBS-KILL-LOCKOUT | oracle `tool-jobs/src/index.ts:571-615; jobs-local/src/index.ts:500-510`; Rust `backend.rs:2180-2184,2221-2227; registry.rs:770-800` |
| BG-09 | job error identity at tool boundary | fail | residual | JOBS-ERROR-IDENTITY | oracle `jobs-local/src/index.ts:412-429; tool-jobs/src/index.ts:599-612`; Rust `jobs_factories.rs:356-405,826-854` |
| BG-10 | production completion-notice/prompt wiring | fail | new | JOBS-PRODUCTION-NOTICE-WIRING | oracle `tool-jobs/src/index.ts:313-432`; Rust `desktop_remote.rs:667-684; backend.rs:3102-3115,3189-3197; jobs_factories.rs:471-502` |
| BG-11 | bash terminal outcome detail | fail | new | JOBS-BASH-OUTCOME-DETAIL | oracle `tool-bash/background.ts:43-64; tool-jobs/render.ts:29-60`; Rust `backend.rs:2186-2205` |
| PROC-01 | termination escalation ordering/grace | fail | residual | PROC-KILL-ESCALATION | oracle `subprocess/src/types.ts:84-98; subprocess-local/src/spawn.ts:360-376`; Rust `backend.rs:2221-2227,2398-2408` |
| PROC-02 | owner/service teardown cancels, awaits, removes jobs | pass-static-with-residuals | unchanged-pass-with-residuals |  | oracle `jobs-local/src/index.ts:656-731`; Rust `registry.rs:882-916; jobs_factories.rs:123-150,434-436` |
| PROC-03 | process-tree/descendant termination | fail | new | PROC-PROCESS-GROUP-ESCAPE | oracle `subprocess/src/types.ts:84-98; subprocess-local/src/spawn.ts:360-376`; Rust `backend.rs:2093-2101,2221-2227,2343-2352,2398-2408` |

## Defects and exact reproduction


### BASH-SCHEMA-BACKGROUND — bash run_in_background schema advertisement and model-facing schema text (major; residual)
- Oracle: `packages/shell/tool-bash/src/index.ts:414-435`, `packages/shell/tool-bash/src/index.ts:440-522`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2257-2282`
- Expected: Oracle schema exactly: detailed description examples, composition-dependent timeout text, exact workdir text, conditional run_in_background with exact model-facing wording, and a precise foreground/promoted/background output schema including spillPath.
- Actual: The production BrowserBackend bash schema uses shortened/different descriptions, static timeout/background wording, always exposes run_in_background in this composition, and uses output_schema {type:object,additionalProperties:true}. The central26c6 production path does not use the previously analyzed sandbox_factories schema.
- Reproduction: Inspect the bash tool schema served to a model in the default native desktop/browser backend and byte-compare descriptions plus output schema with the oracle. Mount without jobs/background and compare conditional advertisement/error behavior.

### BASH-BG-ACK-TEXT — background start acknowledgement (critical; residual)
- Oracle: `packages/shell/tool-bash/src/index.ts:514-520`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:1607-1656`, `rust/apps/web/src/backend.rs:2330-2341`, `static-render-projection.json`
- Expected: started background job <jobId>
- Actual: The production renderer never branches on kind=="background". For the returned {kind:"background",jobId,cwd} value it derives `(no output)\n[exit code: 0]`: stdout/stderr are absent, and absent exitCode takes the nonzero-marker branch with unwrap_or_default rendering zero. This is a changed and worse manifestation of the fleet40 acknowledgement defect.
- Reproduction: Start any bash call with run_in_background:true in the production backend and inspect the model-facing rendered tool result. Compare static-render-projection.json.

### BASH-CWD-PROJECTION — bash default working-directory projection (critical; residual)
- Oracle: `packages/shell/tool-bash/src/index.ts:534-535`, `packages/session/working-directory/src/index.ts:155-189`, `packages/session/working-directory/src/index.ts:233-252`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:1708-1714`, `rust/apps/web/src/backend.rs:2317-2322`
- Expected: Default cwd comes from ctx.workingDirectory.ensure(agent, signal), including workspace-root changes and recovery.
- Actual: Production native_tool_cwd reads only the immutable agent header cwd or backend fallback; no working-directory projection/ensure is consulted.
- Reproduction: Create a session in /tmp/a, append a workspace-root/change to /tmp/b, then run bash pwd without workdir. Oracle uses /tmp/b; production Rust remains at header/fallback cwd.

### BASH-ENV-BUILTINS — managed DSH_* bash environment (major; residual)
- Oracle: `packages/shell/shell-env/src/index.ts:101-114`, `packages/shell/shell-env/src/index.ts:164-200`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2102-2120`, `rust/apps/web/src/backend.rs:2353-2371`
- Expected: Ambient DSH_* values are scrubbed and replaced with the shell-env registry snapshot: configured DSH_HOME, DSH_SHELL, DSH_SESSION_ID from session.header.id, node executable when applicable, profile/install facts, and registered contributors.
- Actual: Production manually scrubs ambient keys and injects only a small hard-coded subset. It uses the host HOME environment variable as DSH_HOME rather than the configured DSH home, omits profile/install/node facts and contributors, and has no shell-env service resolution.
- Reproduction: Run `env | grep ^DSH_ | sort` through the production bash tool in a profile and compare keys/values with the oracle shellEnv.collect output.

### BASH-SPILL-LOSS — foreground/background output truncation and complete-output spill (critical; residual)
- Oracle: `packages/shell/bash-local/src/index.ts:100-106`, `packages/shell/bash-local/src/index.ts:154-168`, `packages/shell/tool-bash/src/index.ts:480-498`, `packages/shell/tool-bash/src/background.ts:67-86`, `packages/jobs/tool-jobs/src/render.ts:75-84`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:1607-1656`, `rust/apps/web/src/backend.rs:1658-1704`, `rust/apps/web/src/backend.rs:2130-2144`, `rust/apps/web/src/backend.rs:2416-2419`, `rust/apps/web/src/backend.rs:2438-2440`
- Expected: Oracle bounds each stream at the configured output bytes, writes complete streams to spill files, propagates spillPath in foreground output and job output coordinates, and renders truncation/drop notices naming those files.
- Actual: Production writes output to temporary files, reads only a 32 KiB tail into the tool value, includes no spillPath field, never renders the truncated boolean, deletes both files when BashTempFiles drops, and hard-codes spill_path None for job output sources. Output is silently truncated and complete output is destroyed.
- Reproduction: Run foreground `python3`/`yes` output exceeding 32 KiB (also compare oracle at its 64,000-byte default) and inspect rendered text/result. Start the same as a background job and force ring loss; no complete-output path exists.

### JOBS-OUTPUT-CONCURRENCY — job_output concurrency contract (major; residual)
- Oracle: `packages/jobs/tool-jobs/src/index.ts:434-547`, `packages/jobs/tool-jobs/src/index.ts:549-555`
- Rust candidate/evidence: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:679-701`, `rust/apps/web/src/backend.rs:3111-3115`
- Expected: job_output is not concurrency-safe because reads consume cursor/notice state; only job_list is safe.
- Actual: The production register_tool_jobs_tools path uses the same job_output_tool that marks job_output is_concurrency_safe true.
- Reproduction: Inspect production job_output metadata or issue two parallel job_output calls with unread output. Rust permits concurrent consuming reads; oracle serializes them.

### JOBS-WAITER-LEAK — job_output wait user-steer release and exactly-once settlement notices (critical; residual)
- Oracle: `packages/jobs/tool-jobs/src/index.ts:476-525`, `packages/jobs/jobs-local/src/index.ts:512-544`, `packages/jobs/jobs-local/src/index.ts:619-650`
- Rust candidate/evidence: `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224`, `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865`, `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:1152-1170`
- Expected: A user-steered wait aborts through the registry wait, whose cleanup unregisters the waiter; settlement awaited state and completion delivery happen exactly once.
- Actual: Rust breaks the polling loop and drops the pinned registry wait future, so cleanup at registry.rs:861 never executes. The stale waiter id makes settlement awaited=true and suppresses completion delivery in implementations that do wire delivery.
- Reproduction: Start a long background job, call job_output wait:true, inject user-authored next-step input, then let the job settle without relying on that read. Oracle unregisters the waiter; Rust leaves waiter_ids populated.

### JOBS-ERROR-IDENTITY — job tool error identity and kill failure propagation (major; residual)
- Oracle: `packages/jobs/jobs-local/src/index.ts:412-429`, `packages/jobs/tool-jobs/src/index.ts:599-612`
- Rust candidate/evidence: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:826-854`
- Expected: Unknown/foreign jobs retain coded JobError identity (JOB_NOT_FOUND/JOB_FOREIGN_SESSION), and producer cancel failure is not reported as a successful already-finished kill.
- Actual: Production uses the same ComposedJobsFacade, which erases codes/names into strings/type_error and maps every kill Err to AlreadyFinished.
- Reproduction: Call job_output/job_kill for an unknown or foreign job, or make the producer cancel hook fail. Compare error code/name/outcome with oracle.

### PROC-KILL-ESCALATION — process termination escalation on cancel/kill/timeout (critical; residual)
- Oracle: `packages/subprocess/subprocess/src/types.ts:84-98`, `packages/subprocess/subprocess-local/src/spawn.ts:360-376`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2221-2227`, `rust/apps/web/src/backend.rs:2398-2408`
- Expected: Abort starts SIGTERM against the managed range/process group, then SIGKILL after graceMs.
- Actual: The production direct bash implementation calls tokio Child::kill/start_kill immediately, with no SIGTERM grace step (when the cancel path reaches the child at all).
- Reproduction: Run a command trapping SIGTERM and writing a cleanup marker, then cancel or timeout it. Oracle executes the trap before escalation; production Rust cannot.

### JOBS-PRODUCTION-NOTICE-WIRING — production browser/desktop direct composition completion notices and jobs prompt wiring (critical; new)
- Oracle: `packages/jobs/tool-jobs/src/index.ts:313-321`, `packages/jobs/tool-jobs/src/index.ts:330-432`
- Rust candidate/evidence: `rust/apps/dsh/src/desktop.rs:172-190`, `rust/apps/dsh/src/desktop_remote.rs:667-684`, `rust/apps/web/src/backend.rs:1526-1536`, `rust/apps/web/src/backend.rs:3102-3115`, `rust/apps/web/src/backend.rs:3189-3197`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:471-502`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:511-628`
- Expected: When a job settles uncollected, tool-jobs observes registry events, records exactly-once pending state, injects/follows up a user message sourced as tool-jobs, and contributes the jobs system-prompt section.
- Actual: install_desktop_remote uses BrowserBackend::open, whose default legacy_tools is None. That backend directly calls register_tool_jobs_tools. The helper only registers the three tools; it does not install the plugin prompt section, inbox/session-event observers, or jobs.registry subscription/deliver_settlement path. Exact-candidate grep finds no such wiring in rust/apps/web/src or rust/apps/dsh-gpui/src.
- Reproduction: In the default native desktop/browser backend, start a short bash job with run_in_background:true and do not call job_output. Oracle emits a durable user/message source kind tool-jobs completion notice that wakes or injects into the owner. Production has no subscriber that can create that notice.

### BASH-TIMEOUT-PROMOTION-MISSING — foreground bash timeout promotion (critical; new)
- Oracle: `packages/shell/tool-bash/src/index.ts:553-567`, `packages/shell/tool-bash/src/index.ts:383-397`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2330-2342`, `rust/apps/web/src/backend.rs:2406-2419`
- Expected: With jobs composed and promotion enabled, a foreground command is registered as a job at start; when the wait expires the command keeps running and the result kind is promoted, seeded with current output.
- Actual: Production only registers a job for explicit run_in_background. Foreground execution is a detached Child outside the jobs registry; timeout immediately kills it and returns kind foreground/timedOut. The production renderer also appends a bogus `[exit code: 0]` for that null-exit timeout result through the generic renderer bug described in BASH-BG-ACK-TEXT.
- Reproduction: Run foreground bash `sleep 5` with timeoutMs:100 in the production backend. Oracle returns a promoted live job id/result; production kills sleep and returns a foreground timeout.

### JOBS-KILL-LOCKOUT — job_kill cancellation reaches the running process (critical; new)
- Oracle: `packages/shell/tool-bash/src/index.ts:328-333`, `packages/jobs/jobs-local/src/index.ts:500-510`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2180-2184`, `rust/apps/web/src/backend.rs:2221-2227`, `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:770-800`
- Expected: job_kill invokes the producer cancel hook, which signals the live process; only after cancellation does the registry mark stopping/requested.
- Actual: The production done future locks NativeBashJobShared.child across the entire child.wait().await. The cancel hook uses try_lock and silently does nothing when that normal wait holds the mutex, yet returns Ok. The registry then reports cancellation requested/stopping even though no signal was sent; when the process eventually exits naturally it is mislabeled killed.
- Reproduction: Start production background bash `exec sleep 30`, allow the done future to begin waiting, then job_kill it. The process keeps running until its natural exit because try_lock cannot acquire the mutex; oracle terminates it promptly.

### PROC-PROCESS-GROUP-ESCAPE — process-tree/managed-range termination (critical; new)
- Oracle: `packages/subprocess/subprocess/src/types.ts:84-98`, `packages/subprocess/subprocess-local/src/spawn.ts:360-376`, `packages/subprocess/subprocess-local/src/spawn.ts:127-151`, `packages/subprocess/subprocess-local/src/spawn.ts:457-490`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2093-2101`, `rust/apps/web/src/backend.rs:2221-2227`, `rust/apps/web/src/backend.rs:2343-2352`, `rust/apps/web/src/backend.rs:2398-2408`
- Expected: The subprocess provider owns a managed range/process group so escalation terminates the shell and its descendants.
- Actual: Production spawns /bin/bash as a plain tokio Child with no new process group or range owner. Even when kill reaches the child, it targets only the shell process; children spawned by the command survive timeout/cancel/kill.
- Reproduction: Run `(sleep 60; echo child-done) & wait` or a shell that spawns a child and waits, then timeout or kill it. Oracle terminates the managed tree/range; production at most SIGKILLs the shell and leaves the descendant behind.

### JOBS-BASH-OUTCOME-DETAIL — background bash terminal outcome detail visible in job_output/job_list/notices (major; new)
- Oracle: `packages/shell/tool-bash/src/background.ts:43-64`, `packages/jobs/tool-jobs/src/render.ts:29-60`
- Rust candidate/evidence: `rust/apps/web/src/backend.rs:2186-2205`
- Expected: Completed bash jobs carry detail `exit code: <code>` including zero; killed jobs carry signal detail such as `signal: SIGKILL`, with kill reasons merged by the registry.
- Actual: Production omits detail for a zero exit, emits detail only for nonzero exits, and uses the generic string `killed` with no signal. Public job snapshots/status lines therefore omit or misstate the terminal reason.
- Reproduction: Run background `true` and inspect job_output/job_list after settlement. Oracle status includes `[status: completed, exit code: 0]`; production has only `[status: completed]`. Kill a job and compare signal detail.

## Static evidence excerpts

- `blob-continuity.json`
- `static-render-projection.json`
- `excerpts/rust-production-bash-direct.txt`
- `excerpts/rust-production-composition.txt`
- `excerpts/production-notice-wiring-grep.txt`
- `excerpts/rust-bash.txt`
- `excerpts/oracle-bash.txt`
- `excerpts/rust-jobs.txt`
- `excerpts/rust-job-wait.txt`
- `excerpts/rust-job-registry.txt`
- `excerpts/oracle-jobs.txt`
- `excerpts/oracle-job-registry.txt`
- `excerpts/rust-process.txt`
- `excerpts/oracle-process.txt`
- `excerpts/jobs-factories-fleet40-to-candidate.diff`

## Notes on classification

- `residual` means the same oracle contract that failed in fleet40 still fails in externally relevant candidate behavior, even where the production implementation and manifestation changed.
- `new` means a fleet40 pass or a behavior not externally present in the fleet40 implementation now fails because of the central26c6 direct production composition.
- No fleet40 defect was proven fixed. No defect was classified stale merely because its old implementation path changed; external contract status was re-evaluated.

## Artifact discipline

Only small JSON/text excerpts/logs are present. No binaries, `node_modules`, dependency payloads, target directories, extraction trees, isolated-home payload caches, screenshots, or runtime state were copied. No product source was edited; no commits, pushes, branch switches, or PRs.
