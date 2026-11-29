# fleet56 validation: bash/jobs lifecycle residual

Lane: `bash-jobs-lifecycle-residual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Immediate fleet55 baseline candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Oracle commit inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 12 counted defects**. Fresh exact-binary runtime evidence at this candidate reproduces both decisive fleet55 runtime failures: production headless exposes no model-visible tools, and controlled desktop-host production composition cannot admit owned background jobs (`JOB_OWNER_NOT_LIVE`). The post-fleet55 live Models/request-context/profile-settings edits did not repair the jobs lifecycle paths. Because both background starts fail before admission, output cursors, wait behavior, kill timing, completion notices, spill output, and process-tree termination still cannot be dynamically exercised end-to-end; those rows remain decided by exact-source/oracle evidence.

## Binary/runtime freshness and serialization

`/Users/devin/dsh-fleet56-runtime/build-manifest.json` was exact and complete:

- candidate commit: `71192adb8480ad4c6102f808a241edc620829e61`
- built at: `2026-11-29T13:05:31.842708+00:00`
- `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size `60550000`
- `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size `60595824`
- verification record: `binary-verification.json` at `2026-11-29T13:08:10.597492Z`; both hashes and sizes matched the manifest.

The lane atomically acquired `/tmp/dsh56-runtime-lock` at `2026-11-29T13:15:40.960086Z` as owner PID 64929, held it through the headless and desktop-host measurements, killed/cleaned its process trees, and released it at `2026-11-29T13:17:17.678443Z`. It never removed another lane's lock. Exact launch/exit times are in `runtime-timestamps.txt`; exact commands are in `exact-commands.txt` with secrets redacted. The desktop-host local URL token in `desktop-host.stderr.log` was redacted after the host exited. No GUI screenshots were produced because this lane validates durable/session JSON and JSON-RPC process behavior rather than pixels.

Protocol deviation disclosed in `exact-commands.txt`: one instantaneous `dsh --help` invocation occurred before the serialized measurement design was fully wired. It was not evidence and no measurement was active in this lane; every validation launch used the lock.

## Runtime evidence

### Production headless profile: tool admission still absent (runtime confirmed)

Artifacts: `headless-admission.jsonl`, `headless-admission.stderr`, `session-65af9ceb-799c-4997-89df-9522054f5e64-decompressed.jsonl`, `headless-analysis.json`.

Decisive records:

- `session-65af9ceb-799c-4997-89df-9522054f5e64-decompressed.jsonl:5` — system message has only sections `harness:identity` and `deployment:persona-prefix`.
- `session-65af9ceb-799c-4997-89df-9522054f5e64-decompressed.jsonl:7` — `request/header` contains only `config.provider` and `config.model`; there is no `tools` key.
- `session-65af9ceb-799c-4997-89df-9522054f5e64-decompressed.jsonl:8` — the new post-fleet55 `request/context` record exists but carries only provider/model and does not repair tool admission.
- The session contains zero `tool/call` and zero `tool/result` events.
- Final text: `I don’t have access to a bash tool in this session, so I can’t run the command or report its result.`

This remains `HEADLESS-PROFILE-TOOLS-ABSENT` and prevents end-to-end production-headless validation.

### Controlled desktop-host production composition: tools admitted, but background jobs cannot start

`desktop_lifecycle_probe.py` launched exact `/Users/devin/dsh-fleet56-runtime/dsh desktop-host` against an isolated `/tmp` home/profile/workspace while this lane owned the lock. The full result is `desktop-lifecycle-result.json`; the deduplicated machine-readable extraction is `desktop-lifecycle-analysis.json`; host stderr is `desktop-host.stderr.log` with the local URL token redacted.

Positive evidence:

- durable `request/header` advertises **41** tools;
- required tools are present: `bash`, `job_output`, `job_list`, `job_kill`;
- the model emitted 8 tool calls and 8 tool results in the requested lifecycle shape.

Negative decisive evidence:

- both `run_in_background: true` bash calls failed with coded `JOB_OWNER_NOT_LIVE` and text `session "session-583713c9-409c-494b-ac96-3fea914dea8e" has no live agent (background job owner must be live)`;
- both `job_list` results were `(no background jobs)`;
- subsequent `job_output`/`job_kill` calls used placeholder ids because no job ids existed and returned plain `Error: unknown job ...` text without coded error metadata;
- no completion notices existed because no jobs were admitted;
- the pre-shutdown process-table probe contained no `sleep 987654` process, as expected because the process-tree job never started.

Runtime schema evidence confirms part of `BASH-SCHEMA-BACKGROUND`: request/header seq 10 carried `Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry.` and `Run this command as a background job and return immediately. Use the job tools to read output, wait, or kill it.`, both non-oracle copies.

The runtime emitted adjacent parallel job-control calls (`job_list`/`job_output` at seq 21/22 and job-control calls at seq 27-29 before their results). This is consistent with the static `job_output` concurrency-safety defect, although calls targeted placeholder ids because admission had already failed.

## Exact-source comparison method and fleet55 delta

Static candidate evidence used `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>`, never the mutable checkout. Focused excerpts are in `candidate-excerpts.txt`, `headless-composition-excerpts.txt`, and `fleet45-fix-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`; mechanical checks are in `static-analysis.json`; defect details are in `defects.json`.

These behavior-owning files are byte-unchanged from fleet55 central973e2052 to fleet56 central71192adb:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/schema.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/render.rs`
- `rust/crates/jobs/tool-jobs/src/units/u037b/controller.rs`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs`
- `rust/crates/subprocess/subprocess-local/src/local.rs`
- `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs`
- `rust/crates/bundle/headless/src/units/u103a/runner.rs`
- `rust/apps/dsh/src/desktop.rs`

Changed relevant paths are `rust/crates/api/session-controller/src/units/u002/composer.rs`, `rust/apps/dsh/src/desktop_remote.rs`, and `rust/apps/web/src/backend.rs`. `relevant-diff-detail.txt` shows the composer/desktop changes are model context/cache/settings plumbing (`request/context`, model catalog context windows, profile LLM wiring), not jobs owner registration, schema, acknowledgement, wait, output, kill, completion, or subprocess termination behavior. The fresh runtime confirms the decisive behavior remains.

## Defect findings

1. **`HEADLESS-PROFILE-TOOLS-ABSENT` — critical residual.** Production headless emits no model-visible `tools` key and no durable tool events. Runtime evidence above.
2. **`JOBS-OWNER-REGISTRY-CAPTURE` — critical residual.** Oracle `packages/jobs/jobs-local/src/index.ts:371-386` resolves `agents.get(session)` lazily for every owned job start. Candidate `jobs_factories.rs:426-432` captures `ctx.get::<LiveAgentRegistry>("agents")` once at plugin apply and uses a separate owner directory. Runtime failed both starts with `JOB_OWNER_NOT_LIVE`.
3. **`BASH-SCHEMA-BACKGROUND` — critical residual.** Oracle `packages/shell/tool-bash/src/index.ts:426-435,449-512` uses promotion-aware timeout copy, exact background copy, and integer-or-null `exitCode`. Candidate `sandbox_factories.rs:794-805,835-890` does not; runtime header confirms.
4. **`BASH-BG-ACK-TEXT` — major residual.** Oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`; candidate `sandbox_factories.rs:1068-1078` renders `[running in background job <jobId>]`.
5. **`BASH-CWD-PROJECTION` — critical residual.** Oracle `packages/shell/tool-bash/src/index.ts:524-542` resolves cwd through `workingDirectory.ensure`; candidate `sandbox_factories.rs:1970-1976` reads immutable header/workspace cwd.
6. **`BASH-ENV-BUILTINS` — major residual.** Oracle `packages/shell/shell-env/src/index.ts:164-200` receives complete execution facts; candidate `sandbox_factories.rs:1977-1984` hard-codes `profile: None` and `node_executable: None`.
7. **`BASH-SPILL-LOSS` — critical residual.** Oracle couples bounded memory with complete stdout/stderr spill files (`packages/shell/bash-local/src/index.ts:90-106,151-168`). Candidate `bash-sandbox/mod.rs:665-681` has no spill path; `sandbox_factories.rs:940-953,1425-1444` hard-codes spill fields to `None`.
8. **`JOBS-OUTPUT-CONCURRENCY` — major residual.** Oracle does not mark consuming `job_output` concurrency-safe (`packages/jobs/tool-jobs/src/index.ts:434-547`); candidate `jobs_factories.rs:637-659` does. Runtime parallel job-control batches are consistent.
9. **`JOBS-WAITER-LEAK` — critical residual.** Candidate `tool-jobs/execute.rs:194-245` drops the pinned wait future on user steering, so `jobs-local/registry.rs:837-875` waiter cleanup inside that future never executes; oracle passes combined cancellation into the registry wait.
10. **`JOBS-ERROR-IDENTITY` — major residual.** Candidate `jobs_factories.rs:337-400,759-815` converts coded errors to strings and maps every non-Requested kill outcome, including errors, to AlreadyFinished. Runtime unknown-job outputs were plain text.
11. **`JOBS-COMPLETION-BUSY-CLASSIFICATION` — major residual.** Candidate `jobs_factories.rs:821-876` computes idle from empty next-turn/next-step inboxes, misclassifying busy mid-turn agents; oracle `packages/jobs/tool-jobs/src/index.ts:357-413` uses live owner status.
12. **`PROC-KILL-ESCALATION` — critical residual.** Candidate `subprocess-local/src/local.rs:174-188,266-273` immediately SIGKILLs the process group; oracle `packages/subprocess/subprocess-local/src/spawn.ts:360-375` sends SIGTERM first and escalates after grace.

Full reproduction steps and oracle/candidate references are in `defects.json`.

## fleet45 overlap classification

Machine-readable mapping: `fleet45-overlap-classification.json`; supporting exact excerpts: `fleet45-fix-excerpts.txt`.

- Residual (9): `BASH-SCHEMA-BACKGROUND`, `BASH-BG-ACK-TEXT`, `BASH-CWD-PROJECTION`, `BASH-ENV-BUILTINS`, `BASH-SPILL-LOSS`, `JOBS-OUTPUT-CONCURRENCY`, `JOBS-WAITER-LEAK`, `JOBS-ERROR-IDENTITY`, `PROC-KILL-ESCALATION`.
- Fixed (3): `BASH-TIMEOUT-PROMOTION-MISSING`, `JOBS-KILL-LOCKOUT`, `JOBS-BASH-OUTCOME-DETAIL`.
- Fixed with residual successor behavior (2): `JOBS-PRODUCTION-NOTICE-WIRING` now has structural prompt/observer/subscription/delivery wiring but completion delivery is still wrong through `JOBS-COMPLETION-BUSY-CLASSIFICATION`; `PROC-PROCESS-GROUP-ESCAPE` now has process-group creation/signaling but termination is still wrong through `PROC-KILL-ESCALATION`.

## Positive rows / non-defects

- Desktop/GPUI composition seam remains structurally wired after the post-fleet55 desktop changes (`BG-00`).
- Controlled desktop-host runtime admits 41 tools including bash/jobs (`BG-00D`).
- Timeout promotion is present statically: foreground bash starts job-backed and `wait_on_bash_job` promotes on timeout at `sandbox_factories.rs:2037-2072` (`BG-09`), although owner admission can prevent the job in affected compositions.
- Unix process-group creation/signaling exists, although escalation is defective (`BG-11`/`BG-12`).
- Terminal outcome detail includes signal or exit-code information including zero (`BG-13`).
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
- `fleet45-overlap-classification.json`, `fleet45-fix-excerpts.txt` — fleet45 fixed/residual mapping and exact supporting source.
- `static-analysis.json`, `static_validate.py`, `candidate-excerpts.txt`, `oracle-excerpts.txt`, `headless-composition-excerpts.txt`, `relevant-diff-from-fleet55.txt`, `relevant-diff-detail.txt` — exact-source/oracle evidence.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-timestamps.txt`, `exact-commands.txt`, `runtime_probe_runner.py`, `runtime-probe-run.json` — freshness, serialization, and execution provenance.
- `headless-admission.jsonl`, `headless-admission.stderr`, `session-65af9ceb-799c-4997-89df-9522054f5e64-decompressed.jsonl`, `headless-analysis.json` — headless runtime evidence.
- `desktop_lifecycle_probe.py`, `desktop-lifecycle-result.json`, `desktop-lifecycle-analysis.json`, `desktop-host.stderr.log` — controlled desktop runtime evidence.

No binaries, `node_modules`, payload caches, target directories, `.tmp` extraction trees, or large runtime state were copied into artifacts. Isolated `/tmp` probe homes/workspaces were removed. The runtime lock is owned by another lane after this lane released it; this lane did not touch that subsequent ownership.
