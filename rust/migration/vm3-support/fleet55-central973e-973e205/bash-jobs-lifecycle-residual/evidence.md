# fleet55 validation: bash/jobs lifecycle residual

Lane: `bash-jobs-lifecycle-residual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Fleet54 baseline candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Oracle commit inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 12 counted defects**. Eleven fleet54 residual mechanisms remain exact-source confirmed, and a fresh controlled desktop-host runtime probe newly exposed a critical owned-background-job admission failure (`JOB_OWNER_NOT_LIVE`). Production headless still admits no model-visible tools. The full lifecycle probe did run at this candidate, but because both background bash starts failed before job admission, output cursors, wait behavior, kill timing, completion notices, spill output, and process-tree termination could not be dynamically exercised; those rows remain decided by exact-source/oracle evidence.

## Binary/runtime freshness and serialization

`/Users/devin/dsh-fleet55-runtime/build-manifest.json` was exact and complete:

- candidate commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- built at: `2026-11-29T12:16:25.255056+00:00`
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size `60532864`
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size `60422256`
- verification record: `binary-verification.json` at `2026-11-29T12:18:39.929121Z`; both hashes and sizes matched the manifest.

The lane acquired `/tmp/dsh55-runtime-lock` at `2026-11-29T12:17:04Z` as owner PID 40072 and never removed another lane's lock. Exact candidate `dsh` was used for the headless and controlled desktop-host probes. Exact launch/exit times are in `runtime-timestamps.txt`; exact commands are in `exact-commands.txt` with secrets redacted. The headless probe and lifecycle probe overlapped only inside this lane's held lock; no GUI measurement lane was involved.

At `2026-11-29T12:22:38.773628Z`, after the successful lifecycle probe, the cooperative lock owner was observed as `lane=prompt-error-cancel-surface pid=42632`. This lane did not steal it back. The additional foreground-only desktop admission probe therefore refused before launching any process. That refusal does not affect the completed headless/lifecycle evidence.

## Runtime evidence

### Production headless profile: tool admission still absent (runtime confirmed)

Artifacts: `headless-admission.jsonl`, `headless-admission.stderr`, `headless-session-60915240-decompressed.jsonl`, `headless-analysis.json`.

Decisive records:

- `headless-session-60915240-decompressed.jsonl:5` — system message has only sections `harness:identity` and `deployment:persona-prefix`.
- `headless-session-60915240-decompressed.jsonl:7` — `request/header` contains only `config.provider` and `config.model`; there is no `tools` key.
- The session contains zero `tool/call` and zero `tool/result` events.
- The model explicitly reasons that no bash tool is available and final text says the command was not executed.

This remains a production-headless composition defect (`HEADLESS-PROFILE-TOOLS-ABSENT`). It prevents end-to-end runtime validation in that profile; it does not replace the independent desktop/static defects below.

### Controlled desktop-host production composition: tools admitted, but background jobs cannot start

`desktop_lifecycle_probe.py` launched exact `/Users/devin/dsh-fleet55-runtime/dsh desktop-host` against an isolated `/tmp` home/profile/workspace while this lane owned the lock. It did not copy runtime state into artifacts. The full result is `desktop-lifecycle-result.json`; the concise machine-readable extraction is `desktop-lifecycle-analysis.json`; host stderr is `desktop-host.stderr.log` with no secret material intentionally written.

Positive evidence:

- durable `request/header` advertises **41** tools;
- required tools are present: `bash`, `job_output`, `job_list`, `job_kill`;
- the model emitted 8 tool calls and 8 tool results in the requested lifecycle shape.

Negative decisive evidence:

- both `run_in_background: true` bash calls failed with `JOB_OWNER_NOT_LIVE` and text `session "session-4b0497df-fd64-416b-b275-dc1726411e2e" has no live agent (background job owner must be live)`;
- both `job_list` results were `(no background jobs)`;
- subsequent `job_output`/`job_kill` calls used placeholder ids because no job ids existed and returned plain `Error: unknown job ...` text;
- the pre-shutdown process-table probe contained no `sleep 987654` process, as expected because the process-tree job never started;
- no completion notices existed because no jobs were admitted.

The runtime schema evidence also confirms part of `BASH-SCHEMA-BACKGROUND`: request/header seq 10 carried `Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry.` and `Run this command as a background job and return immediately. Use the job tools to read output, wait, or kill it.`, both non-oracle copies.

The runtime emitted adjacent parallel job-control calls (`job_list`/`job_output` at seq 20/21 and three job-control calls at seq 26-28 before their results). This is consistent with the static `job_output` concurrency-safety defect, although the calls were against placeholder ids because admission had already failed.

## Exact-source comparison method

Static candidate evidence used `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>`, never the mutable checkout. Focused excerpts are in `candidate-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`; mechanical checks are in `static-analysis.json`; defect details are in `defects.json`.

`relevant-diff-from-fleet54.txt` records that these files are byte-unchanged from fleet54 central4e9c to fleet55 central973e2052:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/schema.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/render.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/controller.rs`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs`
- `rust/crates/subprocess/subprocess-local/src/local.rs`
- `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs`
- `rust/crates/api/session-controller/src/units/u002/composer.rs`
- `rust/crates/bundle/headless/src/units/u103a/runner.rs`

Only the desktop/web composition surfaces changed among the relevant paths (`rust/apps/dsh/src/desktop.rs`, `rust/apps/dsh/src/desktop_remote.rs`, `rust/apps/web/src/backend.rs`). Inspection of that diff shows the new commands/approval/settings/event-broker work but no change to the `ProfileTooling` agent-registry handoff mechanism. Thus fleet54 static residuals remain residuals at 973e2052; the runtime owner-liveness failure is classified residual-newly-identified because the equivalent fleet54 lifecycle probe never launched.

## Defect findings

### 1. `HEADLESS-PROFILE-TOOLS-ABSENT` — critical residual

Production headless still emits no model-visible `tools` key and no durable tool events. Reproduction and evidence are above. Expected oracle behavior is composed bash/jobs tools advertised in request/header and invocable by the model.

### 2. `JOBS-OWNER-REGISTRY-CAPTURE` — critical residual-newly-identified

Oracle `packages/jobs/jobs-local/src/index.ts:371-386` resolves `agents.get(session)` lazily for every owned job start. Candidate `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:426-432` captures `ctx.get::<LiveAgentRegistry>("agents")` once at plugin apply, and `jobs_factories.rs:123-153,228-235` maintains a separate owner directory through lifecycle observation. At runtime in the controlled desktop production composition, the executing session was not visible as a live job owner: both background bash starts failed `JOB_OWNER_NOT_LIVE`. This blocks every subsequent owned-job lifecycle surface. The exact file is unchanged from fleet54; the failure was newly exposed by this fleet55 lifecycle probe.

### 3. `BASH-SCHEMA-BACKGROUND` — critical residual

Oracle `packages/shell/tool-bash/src/index.ts:426-435` uses promotion-aware timeout wording and exact `run_in_background` copy; oracle output schema at `449-512` uses integer-or-null for `exitCode`. Candidate `sandbox_factories.rs:794-805` still says timeout kills the command and paraphrases background copy; `835-890` emits `exitCode` type number-or-null. Runtime request/header seq 10 carries the same wrong copy.

### 4. `BASH-BG-ACK-TEXT` — major residual

Oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`. Candidate `sandbox_factories.rs:1068-1078` renders `[running in background job <jobId>]`. Runtime could not reach the acknowledgement because admission failed; exact renderer comparison remains decisive.

### 5. `BASH-CWD-PROJECTION` — critical residual

Oracle `packages/shell/tool-bash/src/index.ts:524-542` resolves cwd through `ctx.workingDirectory.ensure(exec.agent, exec.signal)`; oracle `packages/session/working-directory/src/index.ts:155-189` owns the committed projection/recovery contract. Candidate `sandbox_factories.rs:1970-1976` reads immutable `agent.header().cwd` or falls back to `policy.workspace_root` and never consults the workingDirectory service.

### 6. `BASH-ENV-BUILTINS` — major residual

Oracle `packages/shell/shell-env/src/index.ts:164-200` constructs the managed `DSH_*` environment from full execution facts. Candidate `sandbox_factories.rs:1977-1984` hard-codes `profile: None` and `node_executable: None`, so those facts cannot reach collection.

### 7. `BASH-SPILL-LOSS` — critical residual

Oracle `packages/shell/bash-local/src/index.ts:90-106,151-168` couples bounded memory with full stdout/stderr spill files. Candidate `bash-sandbox/mod.rs:665-681` has no spill path in `CollectedOutput`; `sandbox_factories.rs:940-953` hard-codes foreground spill fields to `None`; `1425-1444` hard-codes every bash job source `spill_path` to `None`.

### 8. `JOBS-OUTPUT-CONCURRENCY` — major residual

Oracle `packages/jobs/tool-jobs/src/index.ts:434-547` does not mark consuming `job_output` concurrency-safe. Candidate `jobs_factories.rs:637-659` marks it safe. Runtime emitted adjacent parallel job-control call batches consistent with that registration.

### 9. `JOBS-WAITER-LEAK` — critical residual

Oracle passes a combined cancellation signal into `jobs.wait` and registry cleanup removes the waiter on abort (`packages/jobs/tool-jobs/src/index.ts:476-544`, `packages/jobs/jobs-local/src/index.ts:512-544`). Candidate `tool-jobs/execute.rs:194-224` drops the pinned wait future on user steering; registry cleanup is inside the dropped future (`jobs-local/registry.rs:837-875`), leaking `waiter_ids` and corrupting settlement awaited state. Runtime reach is blocked by the owner-liveness failure, but exact source is unchanged.

### 10. `JOBS-ERROR-IDENTITY` — major residual

Oracle propagates coded job errors and maps only terminal jobs to already-finished (`packages/jobs/jobs-local/src/index.ts:412-429,500-510`, `packages/jobs/tool-jobs/src/index.ts:599-612`). Candidate `jobs_factories.rs:337-400` converts facade errors to bare strings; `759-815` maps every non-Requested kill outcome, including errors, to AlreadyFinished. Runtime unknown-job output was plain text, consistent with identity loss.

### 11. `JOBS-COMPLETION-BUSY-CLASSIFICATION` — major residual

Oracle `packages/jobs/tool-jobs/src/index.ts:357-413` checks live owner status and injects completion into busy owners. Candidate `jobs_factories.rs:821-876` computes `idle` only from empty next-turn/next-step inboxes, misclassifying a busy mid-turn agent after input claim and queuing a later followup instead of injecting into the active turn.

### 12. `PROC-KILL-ESCALATION` — critical residual

Oracle `packages/subprocess/subprocess/src/types.ts:84-98` carries a managed termination range/grace contract; `packages/subprocess/subprocess-local/src/spawn.ts:360-375` sends SIGTERM first and schedules SIGKILL after grace. Candidate `subprocess-local/src/local.rs:174-188` immediately calls `kill_process_group(..., Signal::KILL)`; `266-273` exposes the same stop operation with no SIGTERM/grace phase. Runtime process-tree validation could not start because job admission failed, but exact source is decisive.

## Positive rows / non-defects

- Desktop/GPUI composition seam remains structurally wired after the post-fleet54 desktop changes (`BG-00`).
- Controlled desktop-host runtime admits 41 tools including bash/jobs (`BG-00D`).
- Timeout promotion is present statically: foreground bash starts job-backed and `wait_on_bash_job` promotes on timeout at `sandbox_factories.rs:2037-2072` (`BG-09`), although owner admission can prevent the job in affected compositions.
- Unix process-group creation/signaling exists, although escalation is defective (`BG-11`/`BG-12`).
- Terminal outcome detail includes signal or exit-code information in `bash_job_outcome` (`BG-13`).
- Basic jobs registry/pump/session-event and consuming cursor mechanics exist (`BG-04`), but owner admission, concurrency, wait, error, completion, and spill defects remain counted.

## Pass/fail matrix

Machine-readable matrix: `matrix.json` (20 rows). Summary:

| row | surface | result |
|---|---|---|
| BG-00 | desktop/GPUI composition seam | pass-static |
| BG-00R | headless runtime tool admission | fail-runtime |
| BG-00D | desktop-host runtime tool admission | pass-runtime |
| BG-00J | background job admission/owner liveness | fail-runtime |
| BG-01 | schema/background contract | fail-static-and-runtime-schema |
| BG-02 | background acknowledgement | fail-static |
| BG-03 | registration/owner/pump/durable records | fail-runtime |
| BG-04 | consuming output cursor mechanics | pass-static-with-residuals |
| BG-05 | job_output concurrency | fail-static-runtime-consistent |
| BG-06 | wait release/exactly-once settlement | fail-static |
| BG-07 | error identity/kill propagation | fail-static-runtime-consistent |
| BG-08 | completion notices | fail-static |
| BG-09 | timeout promotion | pass-static |
| BG-10 | kill reaches process | pass-static |
| BG-11 | SIGTERM→SIGKILL escalation | fail-static |
| BG-12 | process-tree termination | pass-static-with-residual |
| BG-13 | terminal outcome detail | pass-static |
| BG-14 | spill paths/truncation notices | fail-static |
| BG-15 | cwd projection | fail-static |
| BG-16 | managed shell environment | fail-static |

## Artifact inventory

- `result.json` — machine-readable final verdict.
- `defects.json` — 12 counted defects with oracle/candidate refs and reproduction.
- `matrix.json` — pass/fail matrix.
- `static-analysis.json`, `static_validate.py`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `relevant-diff-from-fleet54.txt` — exact-source/oracle evidence.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-timestamps.txt`, `exact-commands.txt` — freshness and execution provenance.
- `headless-admission.jsonl`, `headless-admission.stderr`, `headless-session-60915240-decompressed.jsonl`, `headless-analysis.json` — headless runtime evidence.
- `desktop_lifecycle_probe.py`, `desktop-lifecycle-result.json`, `desktop-lifecycle-analysis.json`, `desktop-host.stderr.log` — controlled desktop runtime evidence.
- `desktop_admission_probe.py`, `desktop-admission-probe.stdout`, `desktop-admission-probe.stderr` — foreground-only probe script and proof it refused before launch after lock ownership was lost.

No binaries, `node_modules`, payload caches, target directories, or large runtime state were copied into artifacts. Isolated `/tmp` probe homes/workspaces were removed after use. The foreign runtime lock was not touched. No screenshots were produced because this lane used headless and JSON-RPC process probes rather than GUI pixel validation.
