# bash-jobs-lifecycle-residual — central43a8 validation

Generated: `2026-11-29T09:38:26.959552Z`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (all candidate source evidence obtained with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` from `/Users/devin/repos/deepseek-harness-gpui`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**FAIL — 14 active defects.** Central43a8 is not a clean remediation for background jobs. It now contains a substantially richer native-profile jobs/bash implementation, but the direct GPUI production path bypasses that implementation and composes only a foreground-only `bash` shim. The native-profile implementation itself still has oracle mismatches in exact schema text, ack text, cwd projection, environment facts, spill retention, concurrency metadata, waiter release, error identity, termination escalation, and completion-notice routing.

## Runtime status

No `dsh`/`dsh-gpui` process was launched. The required mkdir serialization lock `/tmp/dsh51-runtime-lock` was continuously occupied by other lanes at each check (`memory-payload-node-attribution`, `workspace-relaunch-autoselect`, then `file-glob-grep-tools-residual`; final observation at 2026-11-29T09:40:10Z remained locked by pid 95719). The manifest described exact commit `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; both binary SHA-256 values and sizes matched. File mtimes did not match the manifest exactly (`binary-verification.json`), another reason no unverified launch was attempted. Because this report is static-only, structured `binary_built_at` is empty even though the manifest records `2026-11-29T09:24:01.185045+00:00`.

## Architecture split that controls interpretation

1. **GPUI production path:** `rust/apps/web/src/backend.rs:1776-1795` defaults `legacy_tools` to `None`; `backend.rs:2469-2476` creates a fresh registry and registers the built-in bash shim; `backend.rs:2496-2499` passes that registry into turn composition; `rust/apps/dsh/src/desktop_remote.rs:760-765` uses those defaults. That shim at `backend.rs:1969-2085` accepts only `description`, `command`, and `timeoutMs`.
2. **Native profile composition:** base bundle includes jobs/tool-bash/tool-jobs (`rust/crates/bundle/base/oracle/cordis.patch.yml:96-98,284-297`). This implementation is much closer than fleet45 and now includes job-backed timeout promotion (`sandbox_factories.rs:1702-1791`) plus completion delivery wiring (`jobs_factories.rs:467-564`). It is nevertheless not the GPUI path and still has the defects below.

## Pass/fail matrix

| id | fleet45 overlap | status | severity | finding |
|---|---:|---:|---:|---|
| GPUI-JOBS-TOOLING-ABSENT | new | FAIL | critical | The direct GPUI BrowserBackend composes a fresh ToolRegistry, registers its built-in bash shim, and leaves legacy/native profile tooling inactive. Its schema accepts only description/command/timeoutMs and there are no job_output/job_list/job_kill registrations or completion-notice subscriptions. This supersedes several fleet45 partial mismatches with total feature absence in the user-visible GPUI path. |
| BASH-SCHEMA-BACKGROUND | residual | FAIL | high | The native profile implementation now has run_in_background and a closed output union, but the exact text is still not the oracle: background copy is paraphrased, and timeout copy is the non-promotion kill text even though promotion is configured. The GPUI production shim is worse: it omits run_in_background, workdir, sandbox_permissions/justification and uses an open object output schema. |
| BASH-BG-ACK-TEXT | residual | FAIL | medium | Native profile rendering returns "[running in background job <id>]" while the oracle returns exactly "started background job <id>". In the GPUI path no background result exists at all. |
| BASH-CWD-PROJECTION | residual | FAIL | high | Native execution resolves the session cwd from agent.header().cwd and falls back to the sandbox workspace root; it does not call the oracle working-directory service that can materialize/persist the authoritative session workspace. The GPUI shim uses the host process current working directory. |
| BASH-ENV-BUILTINS | residual | FAIL | medium | The shell-env service supports DSH_HOME/DSH_SHELL/DSH_SESSION_ID/profile/install/node facts, but the bash call site passes only session_id and hard-codes profile/node executable facts to None, losing oracle profile/install/node facts. The GPUI shim performs no shell-env collection at all. |
| BASH-SPILL-LOSS | residual | FAIL | high | The production native bash job source hard-codes spill_path None, foreground normalization hard-codes stdout_spill/stderr_spill None, and the production subprocess provider is bounded in-memory collection without oracle private spill files. The GPUI shim writes temporary files but reads only the first 64 KiB and deletes them in Drop, with no spillPath. |
| JOBS-OUTPUT-CONCURRENCY | residual | FAIL | medium | job_output consumes the model output cursor and may withdraw completion notices, so parallel calls race and lose output. Candidate still marks it concurrency-safe true. Oracle marks only job_list concurrency-safe and leaves job_output unsafe by omission. |
| JOBS-WAITER-LEAK | residual | FAIL | high | Although jobs-local now removes waiter ids if its async wait reaches cleanup, the tool layer pins the wait future and simply drops it when user input wins its 25ms polling loop or when the outer abort select wins. Dropping before polling completion means the post-select cleanup never runs. The stale waiter id makes settlement report awaited=true, so the tool-jobs controller suppresses the completion notice. |
| JOBS-ERROR-IDENTITY | residual | FAIL | medium | The candidate JobsFacade converts JobError to a bare message, so JOB_NOT_FOUND, JOB_FOREIGN_SESSION, and wait-abort identity cannot reach the typed oracle boundary. Its kill facade maps every non-Requested outcome—including errors—to AlreadyFinished, so unknown/foreign jobs can be reported as already finished. |
| PROC-KILL-ESCALATION | residual | FAIL | high | The generic subprocess-local provider actually used by the composed bash sandbox creates process groups but stop_child immediately sends SIGKILL to the group; no SIGTERM grace stage exists. A separate more faithful bash-local implementation exists, but it is not the provider used in this composition. GPUI kill_on_drop likewise has no staged tree termination. |
| JOBS-PRODUCTION-NOTICE-WIRING | residual | FAIL | high | Central43a8 now wires completion delivery in the native profile ToolJobsPlugin, but the direct GPUI BrowserBackend does not compose that plugin at all: no system-prompt section, no registry subscription, no followup/inject notice delivery, and no job tools. Thus the fleet45 direct-production defect remains in the target surface even though the unused/native-profile implementation improved. |
| BASH-TIMEOUT-PROMOTION-MISSING | residual | FAIL | high | The native profile implementation now attaches jobs and returns kind=promoted when a foreground wait expires, so that part is materially fixed outside GPUI. The GPUI shim still returns a foreground timedOut result and drops/kills the child. In addition, native schema text still says timeout kills the command even when promotion exists. |
| PROC-PROCESS-GROUP-ESCAPE | residual | FAIL | high | The production native subprocess provider now uses process_group(0) and group termination, fixing this class in the native profile. The GPUI shim spawns /bin/bash directly with tokio kill_on_drop, with no process-group creation or tree termination, so descendants outside the direct child can survive timeout/abort. |
| JOBS-COMPLETION-IDLE-STATUS | new | FAIL | medium | The oracle delivers completion notices with followup only when owner.status is exactly idle; a busy owner receives inject. The candidate has an exact Agent.status() method but instead treats empty next-turn/next-step inboxes as idle. A running agent often has empty inboxes while a turn is in progress, so completion notices can be routed as waking follow-up turns rather than non-waking next-step injections, changing ordering and interruption behavior. |
| JOBS-KILL-LOCKOUT | fixed | PASS/static | medium | The fleet45 lockout is not reproduced in the central native implementation: job specs carry a CancellationToken into the executor before process publication, cancellation can reach the subprocess provider, and the race window after startup is explicitly handled. It is not runtime-proven because the runtime lock never became available, and GPUI absence is counted separately. |
| JOBS-BASH-OUTCOME-DETAIL | fixed | PASS/static | low | The native bash job outcome now mirrors oracle detail: killed jobs carry signal/killed-before-exit detail and completed jobs carry exit-code detail, including exit code 0. GPUI still exposes no jobs, counted separately. |

## Key oracle/candidate diffs

- Oracle exact background schema and ack: `packages/shell/tool-bash/src/index.ts:433-435` and `:514-520`; candidate native schema copy at `sandbox_factories.rs:802-805` is paraphrased and ack at `:1068-1078` is bracketed. GPUI lacks the field entirely (`backend.rs:1973-1977`).
- Oracle timeout promotion contract: `index.ts:428-430,553-566` and `render.ts:68-82`; native implementation now promotes (`sandbox_factories.rs:1785-1791`) but schema still uses kill text (`:794-797`), and GPUI still returns foreground `timedOut` (`backend.rs:2042-2053`).
- Oracle cwd/env: `index.ts:534-541`; candidate native uses header cwd and omits profile/node facts (`sandbox_factories.rs:1970-1984`), while GPUI uses host process cwd (`backend.rs:2007`).
- Oracle spill visibility: `render.ts:11-15,97-118`; candidate hard-codes no spill in job sources (`sandbox_factories.rs:1442`) and the GPUI shim deletes temporary capture files after keeping only the first 64 KiB (`backend.rs:1919-1967`).
- Oracle job_output consumes output and is not concurrency-safe (`oracle index.ts:434-547` versus explicit safe `job_list` at `:553-555`); candidate consumes cursor (`registry.rs:733-734`) and still declares safe (`jobs_factories.rs:656`).
- Oracle wait releases/cleans waiters (`jobs-local/src/index.ts:512-544`); candidate registry cleanup exists only if the wait future is polled to completion (`registry.rs:837-874`), while tool code drops the pinned future on user steer (`execute.rs:194-224`).
- Oracle subprocess termination uses SIGTERM then SIGKILL (`subprocess-local/src/spawn.ts:360-388`); candidate production provider uses immediate SIGKILL (`subprocess-local/src/local.rs:260-274`).
- Oracle completion wake routing checks owner idle status (`tool-jobs/src/index.ts:400-412`); candidate infers idleness from empty inbox lanes (`jobs_factories.rs:848`) even though `Agent.status()` exists (`core/agent/src/live.rs:594-599`).

## Artifact inventory

- `defects.json` — detailed defect records and reproduction/static proofs.
- `matrix.json` — machine-readable pass/fail matrix.
- `static-mechanical-checks.json` — exact-substring mechanical checks against exact-candidate source.
- `binary-verification.json` — manifest and sha256/size/mtime verification; no binary copied.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts.
- `commands.log` — commands/evidence-generation procedure.
- `static-evidence-generator.py`, `write-final-artifacts.py` — reproducible artifact generators.

No product source file was edited. No commit, push, PR, dependency installation, cargo build, broad test suite, or extra worktree was performed.
