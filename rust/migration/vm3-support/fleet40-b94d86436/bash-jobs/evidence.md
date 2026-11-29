# bash-jobs parity evidence

Generated: 2026-11-29T03:46:18.018051Z

Central Rust commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`

TypeScript oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

Runtime status: **blocked awaiting fresh build manifest** when this static evidence was written. No stale binary was used as evidence. See `manifest-poll.log`.

Method: exact `git show <central>:<path>` extraction into `source-rust-b94d/`; oracle file copies into `source-oracle/`; mechanical grep/line comparison. The parent Rust checkout itself is stale and was not switched or edited.

## Pass/fail matrix

| id | surface | status | defect | evidence |
|---|---|---|---|---|
| FG-01 | foreground bash stdout/stderr/exit rendering | pass-static |  | oracle `packages/shell/tool-bash/src/render.ts:28-65`; Rust `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1041-1150` |
| FG-02 | foreground workdir resolution shape | fail | BASH-CWD-PROJECTION | oracle `packages/shell/tool-bash/src/index.ts:176-183,534-535`; Rust `sandbox_factories.rs:1318-1330,1928-1934` |
| FG-03 | foreground managed DSH_* environment | fail | BASH-ENV-BUILTINS | oracle `packages/shell/shell-env/src/index.ts:174-205`; Rust `sandbox_factories.rs:1935-1942` |
| FG-04 | foreground output truncation spill file | fail | BASH-SPILL-LOSS | oracle `packages/shell/bash-local/src/index.ts:100-106,157-166; packages/shell/tool-bash/src/render.ts:11-15`; Rust `sandbox_factories.rs:913-940,976-990; rust/crates/subprocess/subprocess/src/execution.rs:52-59` |
| FG-05 | foreground timeout promotes to background job | pass-static-with-residuals |  | oracle `packages/shell/tool-bash/src/index.ts:47-54,383-397,558-567`; Rust `sandbox_factories.rs:1671-1800,1995-2030` |
| BG-01 | run_in_background schema advertisement and exact model-facing parameter text | fail | BASH-SCHEMA-BACKGROUND | oracle `packages/shell/tool-bash/src/index.ts:426-435`; Rust `sandbox_factories.rs:767-778` |
| BG-02 | background start acknowledgement | fail | BASH-BG-ACK-TEXT | oracle `packages/shell/tool-bash/src/index.ts:514-520`; Rust `sandbox_factories.rs:1041-1050` |
| BG-03 | background job registration, owner, output pump, durable registered/settled records | pass-static |  | oracle `packages/jobs/jobs-local/src/index.ts:217-323,459-479`; Rust `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:514-700,1031-1076; app-boot/jobs_factories.rs:1460-1575` |
| BG-04 | job_output consuming cursor/result delivery | pass-static-with-residuals |  | oracle `packages/jobs/jobs-local/src/index.ts:481-498; packages/jobs/tool-jobs/src/index.ts:460-545`; Rust `registry.rs:729-752; app-boot/jobs_factories.rs:635-718` |
| BG-05 | job_output concurrency contract | fail | JOBS-OUTPUT-CONCURRENCY | oracle `packages/jobs/tool-jobs/src/index.ts:434-547 (no isConcurrencySafe on job_output); job_list alone line 554`; Rust `app-boot/jobs_factories.rs:656` |
| BG-06 | job_output user-steer wait release and settlement notification exactly once | fail | JOBS-WAITER-LEAK | oracle `packages/jobs/tool-jobs/src/index.ts:476-525; packages/jobs/jobs-local/src/index.ts:512-544,619-650`; Rust `app-boot/jobs_factories.rs:668-686; tool-jobs/execute.rs:194-224; registry.rs:837-865` |
| BG-07 | job_list projection | pass-static |  | oracle `packages/jobs/tool-jobs/src/index.ts:549-569`; Rust `app-boot/jobs_factories.rs:726-755` |
| BG-08 | job_kill cancellation outcome and reason merge | pass-static-with-residuals |  | oracle `packages/jobs/tool-jobs/src/index.ts:571-615; packages/jobs/jobs-local/src/index.ts:500-510,619-633`; Rust `app-boot/jobs_factories.rs:757-817; registry.rs:770-800,1110-1133; sandbox_factories.rs:1545-1561` |
| BG-09 | job error identity at tool boundary | fail | JOBS-ERROR-IDENTITY | oracle `packages/jobs/jobs-local/src/index.ts:412-429; packages/jobs/tool-jobs/src/index.ts:599-612`; Rust `app-boot/jobs_factories.rs:350-400,688-691,795-798` |
| PROC-01 | process termination escalation on cancel/kill/timeout | fail | PROC-KILL-ESCALATION | oracle `packages/subprocess/subprocess/src/types.ts:91-97; packages/subprocess/subprocess-local/src/spawn.ts:360-376`; Rust `rust/crates/subprocess/subprocess-local/src/local.rs:174-189` |
| PROC-02 | owner/service teardown cancels, awaits, and removes jobs | pass-static |  | oracle `packages/jobs/jobs-local/src/index.ts:656-731`; Rust `registry.rs:882-916; app-boot/jobs_factories.rs:123-150,434-436` |

## Defects and reproduction

### BASH-SCHEMA-BACKGROUND — bash background schema is not oracle-composition-aware and exact text differs (major)

- Oracle: `packages/shell/tool-bash/src/index.ts:426-435`, `packages/shell/tool-bash/src/index.ts:91-100`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:767-778`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1843-1850`
- Expected: Oracle schema text and composition-dependent advertisement/error exactly.
- Actual: Different parameter text, static advertisement, wrong disabled error, static timeout kill wording.
- Reproduction: Inspect or dump the bash tool schema with jobs composed. Compare run_in_background.description byte-for-byte with oracle. Then mount tool-bash with enableRunInBackground false: oracle omits/rejects with “run_in_background is disabled for this deployment (enableRunInBackground: false)”; Rust still advertises the property and rejects with “invalid run_in_background: background execution is disabled by tool configuration”. Also compare timeoutMs description when promoteOnTimeout is true.

### BASH-BG-ACK-TEXT — background start acknowledgement text is wrong (major)

- Oracle: `packages/shell/tool-bash/src/index.ts:514-520`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1041-1050`
- Expected: started background job <jobId>
- Actual: [running in background job <jobId>]
- Reproduction: Start any bash call with run_in_background:true and inspect the rendered tool result content.

### BASH-CWD-PROJECTION — bash ignores workingDirectory.ensure/current working-directory projection and workspace-root changes (critical)

- Oracle: `packages/shell/tool-bash/src/index.ts:534-535`, `packages/session/working-directory/src/index.ts:155-189,233-252`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1928-1934`
- Expected: Default cwd is the validated current workingDirectory projection, with recovery and notices.
- Actual: Original immutable session header cwd or sandbox workspace root is used; no ensure/projection read.
- Reproduction: Create a session in /tmp/a, move the session working directory to /tmp/b through the host working-directory operation (which appends workspace-root/change), then run bash pwd without workdir. Oracle resolves through ctx.workingDirectory.ensure and uses /tmp/b; Rust derives session_cwd from agent.header().cwd / policy root and still uses /tmp/a. Deleting the current directory likewise bypasses oracle recovery behavior.

### BASH-ENV-BUILTINS — bash managed environment omits profile/install/node facts (major)

- Oracle: `packages/shell/shell-env/src/index.ts:174-205`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1935-1942`
- Expected: Complete oracle-managed DSH_* snapshot plus contributors.
- Actual: Profile/install/node facts absent.
- Reproduction: Run bash `env | grep ^DSH_ | sort` in a profile. Oracle supplies DSH_HOME, DSH_SHELL, DSH_SESSION_ID, profile name/dir/install dir when profile context exists, and usually DSH_NODE_EXECUTABLE. Rust only supplies session_id because profile and node_executable are hard-coded None.

### BASH-SPILL-LOSS — sandboxed bash loses complete-output spill paths for truncated foreground and job output (critical)

- Oracle: `packages/shell/bash-local/src/index.ts:100-106`, `packages/shell/bash-local/src/index.ts:157-166`, `packages/shell/tool-bash/src/render.ts:11-15`, `packages/shell/tool-bash/src/background.ts:67-86`
- Rust: `rust/crates/subprocess/subprocess/src/execution.rs:52-59`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:913-940`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1394-1414`
- Expected: Per-stream spill files and spillPath propagation into foreground/job reads.
- Actual: No spill path exists in the subprocess output seam; foreground normalization hard-codes None and job source hard-codes None.
- Reproduction: Run foreground bash producing >64 KiB on stdout or stderr. Oracle truncates in memory but reports [output truncated; full output: <spill path>] and preserves complete stream in a spill file. Rust reports truncation without a spillPath/(unavailable). Start the same as a background job and overrun the job ring: job output sources always report spill_path None, so loss notices cannot name a complete-output file.

### JOBS-OUTPUT-CONCURRENCY — job_output is incorrectly marked concurrency-safe (major)

- Oracle: `packages/jobs/tool-jobs/src/index.ts:434-547`, `packages/jobs/tool-jobs/src/index.ts:549-555`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:656`
- Expected: job_output is serialized/unsafe; job_list is safe.
- Actual: job_output can run concurrently and consume/withdraw state in a race.
- Reproduction: Inspect registered tool metadata or run two job_output calls in one parallel batch against a job with unread output. Oracle does not mark job_output concurrency-safe because each read consumes the model cursor and withdraws notices; only job_list is concurrency-safe. Rust sets is_concurrency_safe true for job_output.

### JOBS-WAITER-LEAK — user-steered job_output wait leaks its waiter registration and can suppress completion notices (critical)

- Oracle: `packages/jobs/tool-jobs/src/index.ts:476-525`, `packages/jobs/jobs-local/src/index.ts:512-544`, `packages/jobs/jobs-local/src/index.ts:619-650`
- Rust: `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:668-686`, `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865`
- Expected: Released wait unregisters; settlement notice/read delivery happens exactly once.
- Actual: Stale waiter makes settlement look awaited, so completion notification can vanish.
- Reproduction: Start a long background job. Call job_output with wait:true. While it waits, inject user-authored next-step input so the wait is released early. Let the job settle. Oracle aborts the registry wait through AbortSignal.any, whose cleanup removes the waiter; settlement then has awaited=false when appropriate and completion delivery occurs. Rust run_job_output_wait returns early by dropping the pinned wait future; wait_with_cancellation cleanup at registry.rs:861 never runs, leaving waiter_ids populated, so settle computes awaited=true and the controller treats the settlement as already collected.

### JOBS-ERROR-IDENTITY — job tool boundary erases coded job errors and swallow kill failures (major)

- Oracle: `packages/jobs/jobs-local/src/index.ts:412-429`, `packages/jobs/tool-jobs/src/index.ts:599-612`
- Rust: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:350-400`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:688-691`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:795-798`
- Expected: Stable coded oracle errors and no false successful kill outcome.
- Actual: Error code/name are lost; cancellation failure can be misreported as already-finished.
- Reproduction: Call job_output/job_kill for an unknown or foreign job, or make a producer cancel hook fail. Oracle propagates JobError with codes JOB_NOT_FOUND/JOB_FOREIGN_SESSION or the cancel failure. Rust facade maps registry errors to plain String, execute rewraps them as type_error; JobsFacade::kill maps every Err to AlreadyFinished.

### PROC-KILL-ESCALATION — process kill path immediately SIGKILLs instead of SIGTERM then SIGKILL after grace (critical)

- Oracle: `packages/subprocess/subprocess/src/types.ts:91-97`, `packages/subprocess/subprocess-local/src/spawn.ts:360-376`
- Rust: `rust/crates/subprocess/subprocess-local/src/local.rs:174-189`
- Expected: SIGTERM escalation window, then SIGKILL after graceMs.
- Actual: Immediate SIGKILL/start_kill.
- Reproduction: Run a background command that traps SIGTERM and writes a cleanup marker, then job_kill it. Oracle first signals the managed range/process group with SIGTERM and escalates to SIGKILL only after graceMs. Rust stop_child immediately calls kill_process_group(..., Signal::KILL) or start_kill, so the trap/cleanup never runs and resulting signal/detail can differ.

## Static parity notes

- Implemented/matching centrally: UUID job ids (`kind-<16 hex>`), exact-owner access fencing and limits, consuming ring cursor with first terminal result once, settled retention trim, scoped controller routing, job lifecycle session records, kill-reason merge, owner/service teardown cancellation/await/drop, promotion control-flow shape, job_list rendering/projection.
- Residuals not counted as defects: tool `present_call`/`present_result` callbacks are absent in Rust tool definitions, but both oracle Web and Rust GPUI derive cards from raw events; visual confirmation remains runtime-blocked. Shell output schema uses `number` rather than oracle `integer` for exitCode, folded into the schema-surface defect rather than counted separately.
- No cargo build/test was run by this lane. No product source was edited; no commits/pushes/PRs.

## Fresh-binary runtime evidence

- Manifest appeared at poll 6 (`manifest-poll.log`) and was copied as `build-manifest.json`; `central_commit` matched exactly.
- Binary verification at 2026-11-29T03:51:14Z: `dsh` sha256 `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0` and `dsh-gpui` sha256 `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a` matched the manifest (`binary-verification.txt`). `binary_built_at` is 2026-11-29T03:47:29Z.
- Headless unpatched launch at 2026-11-29T03:57:50Z reached a turn but failed before model completion with `SYSTEM_PROMPT_ASSEMBLY_FAILED: unknown prompt variable "{{model}}"` (`runtime-logs/fg.ndjson`). This is an integration blocker outside the lane-specific matrix.
- With a temporary overlay replacing the persona prefix and selecting NVIDIA NIM, launch at 2026-11-29T03:58:40Z completed a model turn at 03:58:44 (`runtime-logs/fg3.ndjson`). It emitted no bash tool event; the model hallucinated `PWD=/home/user` and `DSH_ENV=production` despite the actual isolated `/tmp` workspace. This is therefore negative/inconclusive runtime evidence, not a bash parity pass.
- Runtime logs show `permission: the mounted bash executor does not confine (no sandboxMode)` while the legacy permission plugin mounted (`runtime-logs/fg3.err`). This is recorded as an integration residual for follow-up, not counted as a separately proven lane defect because the legacy/native interop cause was not isolated before runtime state had to be cleaned for disk pressure.
- A second stricter tool probe did not boot because the read-only cross-lane payload symlinks used to avoid a 650MiB dependency materialization disappeared; that harness failure is not product evidence (`runtime-logs/fg4.err`).
- Disk compliance: no binaries, node_modules, target directories, payload caches, `.tmp` extraction trees, or whole isolated homes are in this artifact. `/tmp/dsh40-bash-jobs-runtime` was deleted after copying only small logs/JSON. Artifact size at cleanup was about 780KiB.
