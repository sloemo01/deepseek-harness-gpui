# fleet54 validation: bash/jobs lifecycle residual

Lane: `bash-jobs-lifecycle-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Fleet53 baseline candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Oracle commit inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 11 counted defects**. The implementation files carrying the fleet53 residual mechanisms are byte-unchanged at fleet54; direct desktop composition/tool admission has positive runtime evidence, but production headless tool admission remains broken. The full multi-call lifecycle probe did not launch because this lane lost the cooperative shared runtime lock before that probe started; static/oracle evidence is independently decisive for the counted residuals.

## Binary/runtime freshness and serialization

`/Users/devin/dsh-fleet54-runtime/build-manifest.json` was exact and complete:

- candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`
- `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`
- verification record: `binary-verification.json`

The lane acquired `/tmp/dsh54-runtime-lock` at `2026-11-29T11:43:27Z` as owner PID 29721 and never removed another lane's lock. Exact candidate `dsh` was used for the headless and controlled desktop-host probes; exact `dsh-gpui` was launched only long enough to verify the backend became Ready and then was killed. Token-bearing local URLs in logs were redacted. See `runtime-timestamps.txt` and `exact-commands.txt`.

At `2026-11-29T11:51:51Z` the cooperative lock directory was observed with owner `workspace-relaunch-autoselect-rpc` even though this lane's waiter process still existed. This lane did not steal it back. The later lifecycle probe therefore refused before launching any process (`desktop-lifecycle-probe.stderr`). The lane's waiter process and `/tmp/dsh54-lock-waiter-*` files were cleaned afterward; the foreign lock was left untouched.

## Runtime evidence

### Production headless profile: tool admission still absent (runtime confirmed)

Command is in `exact-commands.txt`; output is `probe-admission.jsonl`; durable decompressed session is `runtime-session-1cd3843a-decompressed.jsonl`.

Decisive records:

- `runtime-session-1cd3843a-decompressed.jsonl:7` — system message has only sections `harness:identity` and `deployment:persona-prefix`.
- `runtime-session-1cd3843a-decompressed.jsonl:9` — `request/header` contains only `config.provider` and `config.model`; there is no `tools` key.
- No durable `tool/call` or `tool/result` exists in the session.
- `probe-admission.jsonl` nevertheless ends with text `runtime-bash-ok`. The model reasoning explicitly says no tool namespace is visible, so this is hallucinated/noncompliant output, not evidence of bash execution.

This remains a production-headless composition defect and prevents end-to-end runtime validation of bash/jobs behavior in that profile. It is scoped by the positive desktop-host result below; it is not evidence that all production profiles lack tools.

### Controlled desktop-host production composition: tools admitted and foreground bash executes

`desktop_admission_probe.py` launched exact `/Users/devin/dsh-fleet54-runtime/dsh desktop-host` against an isolated `/tmp` home/profile/workspace while the lane owned the lock. It did not copy runtime state into artifacts.

`desktop-runtime-analysis.json` and `desktop-admission-result.json` show:

- durable `request/header` advertises **41** tools;
- required tools are present: `bash`, `job_output`, `job_list`, `job_kill`;
- one durable `tool/call` and one durable `tool/result` exist;
- the call is bash with `{"command":"printf desktop-bash-ok","description":"Print the string desktop-bash-ok"}`;
- the result text is exactly `desktop-bash-ok` and its metadata records the isolated workspace cwd.

This confirms the post-fleet53 composition seam is structurally/runtime positive for the controlled desktop-host profile: booted profile tooling reaches the browser backend. Candidate references:

- `rust/apps/dsh/src/desktop.rs:187-205` — booted tool and live-agent registries are passed into `install_desktop_remote`.
- `rust/apps/dsh/src/desktop_remote.rs:767-781` — `ProfileTooling` reaches `BrowserBackend::open_with_options` with `compose_plugin_manager: false`.
- `rust/apps/web/src/backend.rs:2559-2574` — supplied profile tools are used rather than falling back to simplified native bash.

The intended multi-call lifecycle runtime probe (`desktop_lifecycle_probe.py`) was written but **not launched** because the runtime lock ownership check failed before process spawn. Therefore this lane does **not** claim direct dynamic validation of background acknowledgement text, job output cursors, wait interruption, kill timing, completion notices, or process-tree timing. Those rows are decided by exact-source/oracle evidence below.

## Exact-source comparison method

Static candidate evidence used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>`, never the mutable checkout. Focused excerpts are under `excerpts/`; oracle excerpts are under `oracle-excerpts/`; mechanical pass/fail rows are in `matrix.json`; machine-readable defect details are in `defects.json`.

`relevant-diff-from-fleet53.txt` records that these files are unchanged from fleet53 central6839 to fleet54 central4e9c501:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/schema.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/render.rs`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs`
- `rust/crates/subprocess/subprocess-local/src/local.rs`
- `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs`

Only `rust/crates/api/session-controller/src/units/u002/composer.rs` changed among the relevant surfaces, for post-fleet53 readiness/delegation composition, not for bash/jobs lifecycle mechanisms.

## Defect findings

### 1. `HEADLESS-PROFILE-TOOLS-ABSENT` — critical residual

The production headless profile still emits a `request/header` without model-visible tools. Reproduction: run the exact headless admission command and inspect durable seq 7/9. Expected oracle behavior is that composed bash/jobs tools are advertised and can be invoked. Actual behavior is no `tools` key, no tool events, and hallucinated final output. Runtime-confirmed at the exact candidate.

### 2. `BASH-SCHEMA-BACKGROUND` — critical residual

Oracle `packages/shell/tool-bash/src/index.ts:426-435` uses promotion-aware timeout wording when both promotion/background are composed: on timeout the command moves to background rather than being killed. Oracle `run_in_background` copy is exactly `Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.` Oracle output schema at `packages/shell/tool-bash/src/index.ts:449-512` uses integer-or-null for `exitCode`.

Candidate `sandbox_factories.rs:794-805` still says timeout kills the command and paraphrases the background copy as `Run this command as a background job and return immediately...`; `sandbox_factories.rs:835-890` emits `exitCode` as type `number` rather than integer-or-null. Reproduction is mechanical renderer/schema comparison using `excerpts/candidate-bash-schema.txt` and `oracle-excerpts/tool-bash-schema-execute.txt`.

### 3. `BASH-BG-ACK-TEXT` — major residual

Oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`. Candidate `sandbox_factories.rs:1068-1078` renders `[running in background job <jobId>]`. Pure renderer comparison reproduces this without a model.

### 4. `BASH-CWD-PROJECTION` — critical residual

Oracle `packages/shell/tool-bash/src/index.ts:524-542` resolves cwd through `ctx.workingDirectory.ensure(exec.agent, exec.signal)`; oracle `packages/session/working-directory/src/index.ts:155-189` owns the committed working-directory projection/recovery contract.

Candidate `sandbox_factories.rs:1970-1976` instead reads immutable `agent.header().cwd` or falls back to `policy.workspace_root`; it never consults the workingDirectory service. Reproduction: create in `/tmp/a`, move the session working directory to `/tmp/b`, then run `pwd` without `workdir`; oracle resolves `/tmp/b`, candidate remains anchored to header/workspace.

### 5. `BASH-ENV-BUILTINS` — major residual

Oracle `packages/shell/shell-env/src/index.ts:164-200` constructs the managed `DSH_*` environment from full execution facts, including node executable and profile/profile-dir/install-dir facts when applicable.

Candidate `sandbox_factories.rs:1977-1984` hard-codes `profile: None` and `node_executable: None`, so those facts cannot reach `shellEnv.collect`. Reproduction: run `env | grep ^DSH_` in a configured profile and compare oracle keys/values.

### 6. `BASH-SPILL-LOSS` — critical residual

Oracle `packages/shell/bash-local/src/index.ts:90-106` documents bounded memory plus full stdout/stderr spill files; `151-168` creates collect dispositions with spill paths. Oracle renderers expose those paths.

Candidate `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:665-681` has no spill path in `CollectedOutput`; `sandbox_factories.rs:940-953` hard-codes foreground `stdout_spill`/`stderr_spill` to `None`; `sandbox_factories.rs:1425-1444` hard-codes every background bash job source `spill_path` to `None`. Although schema/render surfaces now mention `spillPath`, the bash production path cannot populate it. Reproduction: emit more than `maxOutputBytes`; oracle reports durable full-output paths, candidate reports unavailable/omits them.

### 7. `JOBS-OUTPUT-CONCURRENCY` — major residual

Oracle `packages/jobs/tool-jobs/src/index.ts:434-547` registers `job_output` without `isConcurrencySafe`; only `job_list` is concurrency-safe because output consumes cursors and withdraws notices.

Candidate `jobs_factories.rs:637-659` registers `job_output` with `is_concurrency_safe: Some(Arc::new(|_| true))`, permitting parallel consuming reads/notice withdrawal. Mechanical registration comparison reproduces this.

### 8. `JOBS-WAITER-LEAK` — critical residual

Oracle `packages/jobs/tool-jobs/src/index.ts:476-544` passes a combined tool/user cancellation signal into `jobs.wait`; oracle `packages/jobs/jobs-local/src/index.ts:512-544` removes the wait resolver on abort. Awaited classification in `619-650` therefore reflects live waiters.

Candidate `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224` pins `jobs.wait`; when user steering wins it returns and drops the pinned future. Registry cleanup that removes `waiter_ids` is inside the dropped future (`rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-875`) and never executes. The leaked waiter makes later settlement look awaited and can suppress/misdirect the completion notice.

Reproduction: start a long job, call `job_output(wait:true)`, send user input so the wait releases, then let the job settle. The waiter id remains registered and settlement is misclassified as awaited.

### 9. `JOBS-ERROR-IDENTITY` — major residual

Oracle `packages/jobs/jobs-local/src/index.ts:412-429` creates coded job errors; `500-510` propagates kill failures; `packages/jobs/tool-jobs/src/index.ts:599-612` maps only terminal state to already-finished.

Candidate `jobs_factories.rs:337-400` converts facade errors to bare strings later wrapped as `type_error`; `jobs_factories.rs:759-815` maps every non-`Requested` kill outcome, including `Err`, to `AlreadyFinished`. Unknown/foreign/cancel failures can therefore be misreported as successful already-finished outcomes. Reproduction: call `job_kill` with an unknown or foreign job id.

### 10. `JOBS-COMPLETION-BUSY-CLASSIFICATION` — major residual-newly-identified

Oracle `packages/jobs/tool-jobs/src/index.ts:357-413` checks `owner.status === 'idle'`; a busy owner receives injected completion input inside the active turn.

Candidate `jobs_factories.rs:821-876` computes `idle` as `next_turn.is_empty() && next_step.is_empty()`. A busy mid-turn agent commonly has empty inboxes after claiming input, so it is misclassified idle and completion is queued as followup rather than injected. Reproduction: start a short background job during a multi-step turn and let it settle mid-turn with no queued input. Oracle injects into the active turn; candidate queues a later followup.

The exact file is unchanged since fleet53, but fleet53 did not count this mismatch; this lane classifies it as residual-newly-identified rather than a fleet54 regression.

### 11. `PROC-KILL-ESCALATION` — critical residual

Oracle `packages/subprocess/subprocess/src/types.ts:84-98` carries a managed termination range/grace contract; `packages/subprocess/subprocess-local/src/spawn.ts:360-375` sends SIGTERM first and schedules SIGKILL after `spec.graceMs`.

Candidate `rust/crates/subprocess/subprocess-local/src/local.rs:174-188` immediately calls `kill_process_group(..., Signal::KILL)` on Unix, falling back only to `child.start_kill`; `266-273` exposes the same stop operation with no SIGTERM/grace phase. Process-group coverage itself is positive, but the escalation contract is absent.

Reproduction: run a process tree that ignores/handles SIGTERM and record stop-to-exit timing/state. Oracle has a graceful SIGTERM phase before SIGKILL; candidate instantaneously SIGKILLs the group.

## Positive rows / non-defects

- Desktop/GPUI composition seam is structurally fixed and runtime-confirmed in controlled desktop-host (`BG-00`, `BG-00D`).
- Timeout promotion is present statically: foreground bash starts job-backed and `wait_on_bash_job` promotes on timeout at `sandbox_factories.rs:2037-2072` (`BG-09`).
- The fleet45 kill lockout mechanism is not present: cancellation token/shared execution reaches the execution path (`BG-10`).
- Unix process-group creation/signaling exists (`subprocess-local/src/local.rs:45`, `174-188`), although escalation is defective (`BG-11`/`BG-12`).
- Terminal outcome detail includes signal or exit-code information in `bash_job_outcome` (`sandbox_factories.rs:1447-1488`, `BG-13`).
- Basic jobs registry/pump/session-event and consuming cursor mechanics exist (`BG-03`/`BG-04`), but the separate concurrency, wait, error, completion, and spill defects remain counted.

## Pass/fail matrix

The machine-readable matrix is `matrix.json`. Summary:

| row | surface | result |
|---|---|---|
| BG-00 | desktop/GPUI composition seam | pass-static |
| BG-00R | headless runtime tool admission | fail |
| BG-00D | desktop-host runtime tool admission | pass-runtime |
| BG-01 | schema/background contract | fail |
| BG-02 | background acknowledgement | fail |
| BG-03 | registration/owner/pump/durable records | pass-static-with-residuals |
| BG-04 | consuming output cursor mechanics | pass-static-with-residuals |
| BG-05 | job_output concurrency | fail |
| BG-06 | wait release/exactly-once settlement | fail |
| BG-07 | error identity/kill propagation | fail |
| BG-08 | completion notices | fail |
| BG-09 | timeout promotion | pass-static |
| BG-10 | kill reaches process | pass-static |
| BG-11 | SIGTERM→SIGKILL escalation | fail |
| BG-12 | process-tree termination | pass-static-with-residual |
| BG-13 | terminal outcome detail | pass-static |
| BG-14 | spill paths/truncation notices | fail |
| BG-15 | cwd projection | fail |
| BG-16 | managed shell environment | fail |

## Artifact inventory

- `result.json` — machine-readable final verdict.
- `defects.json` — 11 counted defects with oracle/candidate refs and reproduction.
- `matrix.json` — pass/fail matrix.
- `binary-verification.json`, `runtime-timestamps.txt`, `exact-commands.txt` — freshness and execution provenance.
- `probe-admission.jsonl`, `runtime-session-1cd3843a-decompressed.jsonl` — headless runtime evidence.
- `desktop-runtime-analysis.json`, `desktop-admission-result.json`, `desktop-host.stderr.log` — controlled desktop runtime evidence; local URL token redacted.
- `gpui-launch.log` — exact GPUI backend readiness evidence; token redacted.
- `desktop_admission_probe.py`, `desktop_lifecycle_probe.py` — lane-local probe scripts; lifecycle probe did not launch because lock ownership was absent.
- `relevant-diff-from-fleet53.txt` — exact relevant-file diff classification.
- `excerpts/`, `oracle-excerpts/` — small source excerpts only.

No binaries, `node_modules`, payload caches, target directories, or large runtime state were copied into artifacts. Isolated `/tmp` probe homes/workspaces were deleted by the probe. The lane-created lock-waiter temp files were removed; the foreign runtime lock was not touched.
