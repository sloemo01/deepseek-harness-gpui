# fleet57 bash background-jobs lifecycle residual validation

Lane: `bash-jobs-lifecycle-residual`  
Exact central candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate prior baseline: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Verdict

**Fail — 12 counted defects remain.** Eleven behavior-owning background-jobs files are byte-unchanged from fleet56, and the one behaviorally relevant changed file (`sandbox_factories.rs`) only partially repairs the Bash schema. Fresh exact-binary runtime revalidates the two admission defects and adds runtime evidence for output concurrency and error identity: production headless exposes no model-visible tools; controlled desktop admits the tools but both background Bash starts fail `JOB_OWNER_NOT_LIVE`; adjacent consuming job-control calls are batched before results; unknown-job output/kill errors have no coded identity. Exact-source comparison revalidates acknowledgement, cwd/environment, spill, wait cancellation, completion classification, and subprocess escalation defects whose dynamic paths are blocked by the owner-admission failure.

The Bash schema defect is **changed, not merely residual**: the candidate now carries oracle-exact promoted-timeout and `run_in_background` copy, conditionally projects `run_in_background`, and no longer projects a closed parameter root in the advertised schema. It still fails because foreground `exitCode` is `number`-or-null rather than oracle `integer`-or-null, and executor-side validation still uses the closed pre-projection schema even though oracle parameter roots are implicitly open (`packages/core/tools/tests/tools.spec.ts:2847-2850`).

## Binary/runtime freshness and serialization

`/Users/devin/dsh-fleet57-runtime/build-manifest.json` was exact and complete:

- candidate commit: `4265dcaee0524760e053106a80a1dab890e3831f`
- built at: `2026-11-29T13:44:49.602918+00:00`
- `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`
- `dsh-gpui` sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`
- verification record: `binary-verification.json` at `2026-11-29T13:46:15.352337Z`; both hashes and sizes matched the manifest.
- runtime source worktree `/Users/devin/dsh-central-baea` was independently confirmed at `4265dcaee0524760e053106a80a1dab890e3831f` (`runtime-repo-verification.txt`).

**Runtime status: completed under the shared lock.** The lane waited without stealing or removing foreign locks while ownership rotated through other live fleet57 lanes; interim contention is recorded in `runtime-runner.stdout`, `runtime-runner-restart-note.txt`, and `runtime-blocked.json` (the latter is explicitly marked superseded). This lane then acquired `/tmp/dsh57-runtime-lock` at `2026-11-29T14:06:44.193541Z` as pid `33556` and held it through all launches.

Exact fresh-binary runtime timeline (`runtime-probe-run.json`):

- production headless launch: `2026-11-29T14:06:44.194103Z`
- production headless exit: `2026-11-29T14:07:54.288015Z`, exit code `0`
- controlled desktop probe launch: `2026-11-29T14:07:56.630318Z`
- controlled desktop probe exit: `2026-11-29T14:08:30.465857Z`, exit code `0`
- lock released after process-tree shutdown: `2026-11-29T14:08:30.470237Z`

There is no GUI screenshot time because this lane's evidence surface is durable/session JSON, request headers, tool results, and process state rather than pixels. Isolated homes/workspaces were temporary directories under `/tmp` and were removed by the probe scripts; artifact copies are bounded logs/JSON only.

Runtime highlights (`runtime-summary.json`):

- Production headless session `session-5cd2bac7-e90f-4184-8167-883151b453b0`: one request/header with **no `tools` key**, zero `tool/call` and zero `tool/result` durable events, and final assistant text saying it had no access to a bash tool.
- Controlled desktop-host session `session-c8ebfc66-9c7a-4bd0-ac8a-0ac6c901656c`: session creation succeeded and the request/header exposed 41 tools including `bash`, `job_output`, `job_list`, and `job_kill`.
- Both controlled-desktop `run_in_background` Bash starts failed `JOB_OWNER_NOT_LIVE`, so no job id existed; downstream output/wait/kill/completion/process-tree behavior could not be dynamically exercised beyond negative controls.
- The Bash request schema in that live header carried exact oracle timeout and `run_in_background` descriptions; root keys were only `type/properties/required`, with no advertised `additionalProperties`.
- Adjacent job-control calls were emitted before results in parallel batches, consistent with the static consuming-`job_output` concurrency defect.
- Unknown-job `job_output`/`job_kill` results were generic text (`Error: unknown job ...`) with `error:null`, confirming loss of coded error identity.
- No completion notices existed because no jobs started. `ps` for `sleep 987654` was empty as a negative control, not proof of correct process-tree termination.

## Exact-source comparison method and fleet56 delta

Static candidate evidence used `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>`, never the mutable parent checkout. Focused excerpts are in `candidate-excerpts.txt`, `candidate-spill-schema-excerpt.txt`, and `headless-composition-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`; mechanical checks are in `static-analysis.json`; defect details are in `defects.json`.

The complete fleet56→fleet57 diff has only 27 files (`full-diff-names.txt`). These behavior-owning files are byte-unchanged:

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
- `rust/apps/web/src/backend.rs`
- `rust/crates/bundle/headless/oracle/cordis.patch.yml`
- `rust/crates/bundle/base/oracle/cordis.patch.yml`

Changed lane-relevant paths are `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`, `rust/apps/dsh/src/desktop.rs`, and `rust/apps/dsh/src/desktop_remote.rs`. `relevant-diff-detail.txt` and `relevant-diff-assessment.json` show the desktop diffs are remote connection/pairing composition, while `sandbox_factories.rs` contains the Bash schema change described below. None repairs jobs owner resolution, output cursors, waits, kill errors, completion classification, spill paths, cwd/environment facts, or subprocess escalation.

## Defect findings

1. **`HEADLESS-PROFILE-TOOLS-ABSENT` — critical residual, fresh-runtime-confirmed.** Fresh production-headless runtime had no model-visible `tools` key, zero durable tool events, and a final assistant message explicitly denying bash-tool access. Static composition explains why: `runner.rs:1003-1049` still spawns the one-shot task from plugin apply and `composer.rs:143-164` still writes tools only when the composed header has them; runner/composer/profile rows are byte-unchanged and no fleet57 diff repairs them.
2. **`JOBS-OWNER-REGISTRY-CAPTURE` — critical residual, fresh-runtime-confirmed.** Oracle `packages/jobs/jobs-local/src/index.ts:371-386` resolves `agents.get(session)` lazily for every owned job start. Candidate `jobs_factories.rs:426-435` captures `ctx.get::<LiveAgentRegistry>("agents")` once at plugin apply and `registry.rs:927-945` uses a separate owner directory. Fresh controlled desktop runtime failed both background Bash starts with `JOB_OWNER_NOT_LIVE` for session `session-c8ebfc66-9c7a-4bd0-ac8a-0ac6c901656c`; no jobs were created.
3. **`BASH-SCHEMA-RESIDUAL-MISMATCH` — major changed residual.** Oracle `packages/shell/tool-bash/src/index.ts:426-435,449-520` uses promotion-aware timeout copy, exact background copy, integer-or-null `exitCode`, and implicit-open parameter roots. Candidate `sandbox_factories.rs:784-819,2169-2186` now matches the two description strings and conditional background projection, but `sandbox_factories.rs:849-904` still emits `exitCode` as number-or-null. `sandbox_factories.rs:907-914,2172-2183` validates against the closed pre-projection object while oracle validation permits extra keys (`packages/core/tools/src/schema.ts:450-459`; test `tools.spec.ts:2847-2850`). See `schema-comparison.json`.
4. **`BASH-BG-ACK-TEXT` — major residual.** Oracle `packages/shell/tool-bash/src/index.ts:514-520` renders exactly `started background job <jobId>`; candidate `sandbox_factories.rs:1082-1091` renders `[running in background job <jobId>]`.
5. **`BASH-CWD-PROJECTION` — critical residual.** Oracle `packages/shell/tool-bash/src/index.ts:524-542` resolves cwd through `workingDirectory.ensure` (`packages/session/working-directory/src/index.ts:155-189`); candidate `sandbox_factories.rs:1984-1990` reads immutable header/workspace cwd.
6. **`BASH-ENV-BUILTINS` — major residual.** Oracle `packages/shell/shell-env/src/index.ts:164-200` receives complete execution facts; candidate `sandbox_factories.rs:1991-1998` hard-codes `profile: None` and `node_executable: None`.
7. **`BASH-SPILL-LOSS` — critical residual.** Oracle couples bounded memory with complete stdout/stderr spill files (`packages/shell/bash-local/src/index.ts:90-106,151-168`). Candidate `bash-sandbox/mod.rs:663-681` has no spill path; `sandbox_factories.rs:959-967` hard-codes foreground spill fields to `None`, and `sandbox_factories.rs:1439-1457` hard-codes every bash job source `spill_path` to `None`.
8. **`JOBS-OUTPUT-CONCURRENCY` — major residual, runtime-consistent.** Oracle does not mark consuming `job_output` concurrency-safe (`packages/jobs/tool-jobs/src/index.ts:434-547`); candidate `jobs_factories.rs:637-659` does. Fresh runtime emitted adjacent job-control calls before their results in parallel batches (for example seq21/22 before seq23/24 and seq27/28/29 before seq30-32).
9. **`JOBS-WAITER-LEAK` — critical residual.** Candidate `tool-jobs/execute.rs:194-224` drops the pinned wait future on user steering, so `jobs-local/registry.rs:837-875` waiter cleanup inside that future never executes; oracle passes combined cancellation into the registry wait (`packages/jobs/tool-jobs/src/index.ts:476-544`).
10. **`JOBS-ERROR-IDENTITY` — major residual, fresh-runtime-confirmed.** Candidate `jobs_factories.rs:352-400` converts coded read/get/wait errors to strings and `jobs_factories.rs:377-385` maps every non-Requested kill outcome, including errors, to AlreadyFinished. Fresh unknown-job output/kill results were generic `Error: unknown job ...` text with `error:null`, confirming loss of oracle `JOB_NOT_FOUND` identity (`packages/jobs/jobs-local/src/index.ts:412-429`; `packages/jobs/tool-jobs/src/index.ts:599-612`).
11. **`JOBS-COMPLETION-BUSY-CLASSIFICATION` — major residual.** Candidate `jobs_factories.rs:821-876` computes idle from empty next-turn/next-step inboxes, misclassifying busy mid-turn agents; oracle `packages/jobs/tool-jobs/src/index.ts:372-413` uses live `owner.status === 'idle'`.
12. **`PROC-KILL-ESCALATION` — critical residual.** Candidate `subprocess-local/src/local.rs:174-188,266-273` immediately SIGKILLs the process group; oracle `packages/subprocess/subprocess-local/src/spawn.ts:360-375` sends SIGTERM first and escalates after `graceMs` (`packages/subprocess/subprocess/src/types.ts:84-98`).

Full reproduction steps and oracle/candidate references are in `defects.json`.

## fleet45 overlap classification

Machine-readable mapping: `fleet45-overlap-classification.json`.

- Residual (9): schema successor, acknowledgement, cwd, env, spill, output concurrency, waiter leak, error identity, process-kill escalation.
- Fixed (3): `BASH-TIMEOUT-PROMOTION-MISSING`, `JOBS-KILL-LOCKOUT`, `JOBS-BASH-OUTCOME-DETAIL`.
- Fixed with residual successor behavior (2): `JOBS-PRODUCTION-NOTICE-WIRING` has structural wiring but wrong busy/idle classification; `PROC-PROCESS-GROUP-ESCAPE` has process-group creation/signaling but wrong termination escalation.
- New/stale: no new fleet45-overlap defects; schema is residual with a narrowed successor rather than fixed.

## Positive rows / non-defects

- Desktop/GPUI composition seam remains wired at runtime (`BG-00`): controlled desktop admitted 41 tools including Bash and all three job tools; remoteConnection additions do not intersect jobs.
- Timeout promotion is present statically: foreground bash starts job-backed and `wait_on_bash_job` promotes on timeout at `sandbox_factories.rs:2051-2085` (`BG-09`).
- Unix process-group creation/signaling exists (`local.rs:44-46,174-188`), although escalation is defective (`BG-11`/`BG-12`).
- Terminal outcome detail includes signal or exit-code information including zero (`sandbox_factories.rs:1461-1502`, `BG-13`).
- Basic jobs registry/pump/session-event and consuming cursor mechanics exist (`BG-04`), but owner admission, concurrency, wait, error, completion, and spill defects remain counted.
- The post-fleet56 oracle Bash request-schema patch genuinely landed in part: exact timeout/background description strings and conditional `run_in_background` projection are now present.

## Pass/fail matrix

Machine-readable matrix: `matrix.json` (20 rows). Rows whose downstream dynamic behavior could not be reached because every background job failed owner admission are marked static-decisive/runtime-blocked-by-owner rather than passed.

## Artifact inventory

- `result.json` — machine-readable final verdict.
- `defects.json` — 12 counted defects with oracle/candidate refs and reproduction.
- `matrix.json` — pass/fail matrix.
- `fleet45-overlap-classification.json` — fleet45 fixed/residual mapping.
- `schema-comparison.json` — exact changed/residual Bash schema comparison.
- `static-analysis.json`, `static_validate.py`, `candidate-excerpts.txt`, `candidate-spill-schema-excerpt.txt`, `oracle-excerpts.txt`, `headless-composition-excerpts.txt`, `full-diff-names.txt`, `relevant-diff-detail.txt`, `relevant-diff-assessment.json` — exact-source/oracle evidence.
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-repo-verification.txt`, `exact-commands.txt`, `runtime_probe_runner.py`, `desktop_lifecycle_probe.py`, `postprocess_runtime.py`, `runtime-probe-run.json`, `runtime-summary.json`, `headless-analysis.json`, `headless-admission.jsonl`, `session-5cd2bac7-e90f-4184-8167-883151b453b0-decompressed.jsonl`, `desktop-lifecycle-result.json`, `desktop-lifecycle-analysis.json`, `desktop-host.stderr.log`, `runtime-blocked.json` (superseded pre-acquisition contention snapshot), `foreign-lock-state.json`, `runtime-runner.stdout`, `runtime-runner.stderr`, `runtime-runner-restart-note.txt` — freshness, serialization, runtime evidence, and execution provenance.
- `artifact-hashes.json` — small-file integrity manifest.

No binaries, `node_modules`, payload caches, target directories, `.tmp` extraction trees, or large runtime state were copied into artifacts. No product source was edited; there were no commits, pushes, branches, or PRs.
