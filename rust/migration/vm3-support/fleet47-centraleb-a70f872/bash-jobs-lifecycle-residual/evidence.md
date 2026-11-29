# fleet47 bash/jobs lifecycle residual evidence

Generated: `2026-11-29T07:03:57.484676Z`  
Candidate/central commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

FAIL — all 14 fleet45 bash/jobs lifecycle defects are **residual** at exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`. No relevant defect was fixed, none became stale, and no additional lane-scope defect was counted.

This is not a blind copy of fleet45. I re-inspected exact candidate blobs with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>`, regenerated oracle/candidate excerpts, mechanically compared the TypeScript oracle, and computed byte continuity. Although `rust/apps/web/src/backend.rs` changed overall after fleet45, every behavior-owning section for this lane is byte-identical to fleet45: `bash_result_text`, `BashTempFiles`, `native_tool_cwd`, native bash process/job creation, `start_native_bash_job`, `register_native_bash_tool`, direct jobs composition, and `BrowserJobsRegistryFacade`. The three jobs implementation crates are byte-identical whole files. See `blob-continuity.json`.

## Runtime status

Static-only, not blocked. Runtime execution was unnecessary because exact candidate source is independently decisive for each mismatch. The fleet47 binary manifest was present and matched candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`; both binary sha256 and size values matched (`binary-verification.json`). No `dsh`/`dsh-gpui` process was launched, no screenshot was taken, and `/tmp/dsh47-runtime-lock` was never acquired. During artifact generation the lock was observed held by other lanes; see `runtime-lock-evidence.txt`.

## Key exact-candidate facts

- `rust/apps/web/src/backend.rs:2364` still says only `Run this command as a background job and return its job id.`; oracle `packages/shell/tool-bash/src/index.ts:433-435` requires collect/kill/no-timeout text.
- `rust/apps/web/src/backend.rs:2366` still advertises `output_schema {"type":"object","additionalProperties":true}`; oracle `packages/shell/tool-bash/src/index.ts:449-512` is a closed oneOf including promoted output and spillPath.
- `rust/apps/web/src/backend.rs:1701-1750` has no background-kind render branch; oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`.
- `rust/apps/web/src/backend.rs:2424-2435` registers a job only for explicit `run_in_background`; `2478-2514` kills foreground timeout instead of oracle promotion (`packages/shell/tool-bash/src/index.ts:553-567`).
- `rust/apps/web/src/backend.rs:2274-2278` holds the child mutex across `wait`; `2315-2322` uses `try_lock` in cancel and silently succeeds even when no signal is sent.
- No `process_group`, `pre_exec`, `setsid`, or `SIGTERM` exists in the direct bash implementation (`excerpts/production-process-grep.txt`).
- `rust/apps/web/src/backend.rs:2926-3032` only forwards registry events to API/UI consumers. `3205-3218` directly registers tools. `deliver_settlement` and `.handle_event(` are absent from backend.rs; the full plugin wiring in `jobs_factories.rs:511-630` is not on this production direct path.
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs`, `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs`, and `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs` are byte-identical to fleet45, preserving the job_output concurrency, waiter cleanup, and error-identity defects.

## Defect classification matrix

| defect | severity | fleet47 classification | title |
|---|---:|---|---|
| BASH-SCHEMA-BACKGROUND | major | residual | bash run_in_background schema and output schema are not oracle-exact |
| BASH-BG-ACK-TEXT | critical | residual | background start acknowledgement renders bogus no-output/exit-zero text |
| BASH-CWD-PROJECTION | critical | residual | bash cwd ignores the working-directory projection/ensure contract |
| BASH-ENV-BUILTINS | major | residual | managed DSH_* bash environment is incomplete and incorrect |
| BASH-SPILL-LOSS | critical | residual | large output lacks durable complete-output spill paths and is silently truncated/destroyed |
| JOBS-OUTPUT-CONCURRENCY | major | residual | job_output is incorrectly marked concurrency-safe despite consuming output cursors/notices |
| JOBS-WAITER-LEAK | critical | residual | user-steered/aborted job_output waits leak registry waiter ids and corrupt exactly-once settlement delivery |
| JOBS-ERROR-IDENTITY | major | residual | job errors lose coded identity and kill failure is collapsed to already-finished |
| PROC-KILL-ESCALATION | critical | residual | cancel/kill/timeout lacks SIGTERM grace escalation |
| JOBS-PRODUCTION-NOTICE-WIRING | critical | residual | GPUI production direct composition does not wire jobs prompt or completion-notice delivery |
| BASH-TIMEOUT-PROMOTION-MISSING | critical | residual | foreground bash timeout is killed instead of promoted to a live background job in GPUI production |
| JOBS-KILL-LOCKOUT | critical | residual | job_kill normally cannot signal the child because the done future holds the child mutex |
| PROC-PROCESS-GROUP-ESCAPE | critical | residual | bash descendants escape timeout/cancel/kill because no managed process group/tree exists |
| JOBS-BASH-OUTCOME-DETAIL | major | residual | bash terminal outcome detail omits zero exit codes and signal facts |

Detailed reproduction steps, oracle refs, and candidate refs are in `defects.json`; the pass/fail matrix is in `matrix.json`.

## Artifact index

- `result.json` — machine-readable lane verdict.
- `matrix.json` — BG-01..BG-16 pass/fail matrix.
- `defects.json` — 14 residual defect records with oracle/candidate refs and reproduction steps.
- `static-mechanical-checks.json` — exact expected/actual fragments and boolean presence facts.
- `blob-continuity.json` — whole-file and behavior-section byte continuity from fleet45 to fleet47 candidate.
- `binary-verification.json` — fleet47 manifest and sha256/size verification.
- `excerpts/` — exact candidate and TypeScript oracle numbered source excerpts plus grep evidence.
- `commands.log` — exact logical commands/extractions used by the generator.
- `runtime-lock-evidence.txt` — serialization evidence; this lane did not acquire the lock.
- `timestamps.txt` — manifest/binary/artifact timestamps.
