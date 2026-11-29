# fleet50 bash jobs lifecycle residual validation

- Lane: `bash-jobs-lifecycle-residual`
- Exact candidate/commit inspected: `2af33fae601a4cfcadca2582fa313f4737286564` via `git show` only; the mutable parent checkout was not switched or edited.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- fleet45 baseline consulted but not copied: `94dca89161d346718661593dcac0d0b06be36273`; fleet46-48 conclusions treated as stale inputs only.
- Evidence generated UTC: `2026-11-29T08:53:04.952076+00:00`.
- Runtime: initial probes found `/Users/devin/dsh-fleet50-runtime/build-manifest.json` absent; the exact-candidate manifest appeared at `2026-11-29T08:51:23.639205+00:00` and both binary hashes/sizes were verified. A serialized runtime probe is recorded separately in `runtime-result.json` when available; no old binary was used and `/tmp/dsh50-runtime-lock` was never stolen. Static exact-candidate composition evidence is independently decisive for the failures below.

## Verdict

**FAIL — 12 unique defects.** The central candidate contains substantial new native shell/jobs implementation work, and several fleet45 implementation defects are fixed inside that unwired native composition. However the GPUI production command plane does not compose it: `BrowserBackend` creates a fresh `ToolRegistry`, registers only a primitive foreground bash fallback, and desktop passes no booted `tools`/`jobs` services and no `legacy_tools` payload. Consequently production GPUI has no `run_in_background` schema field and no `job_output`, `job_list`, or `job_kill` tools at all. This is a new production regression relative to fleet45 and masks several residual library-level defects.

The decisive mechanical facts are in `static-mechanical-checks.json`:

- production `backend.rs`: `run_in_background`, `job_output`, `job_list`, and `job_kill` all absent; open output schema; no process group/SIGTERM logic;
- desktop composition: no extraction or forwarding of booted `tools`/`jobs`; `desktop_remote.rs` uses default backend options and never sets `legacy_tools`;
- unwired native shell: has `run_in_background` and timeout promotion, but schema/ack copy is not oracle exact, spill paths are dropped, cwd/env are incomplete;
- unwired native jobs: completion-notice wiring now exists, but `job_output` concurrency, waiter cleanup, and error identity remain residual.

## Fleet45 overlap classification

### Fixed only inside unwired native implementation (still failing in GPUI production)

- foreground timeout promotion branch exists (`sandbox_factories.rs:1690-1810`) but BrowserBackend bypasses it;
- native `ToolJobsPlugin` now wires prompt/subscription/settlement delivery (`jobs_factories.rs:459-620`) but BrowserBackend does not compose it;
- process-group SIGTERM→SIGKILL support exists in `bash-local/process.rs:215-470` but production uses plain `tokio::process::Command`;
- the fleet45 kill mutex lockout appears fixed in `start_bash_job` because the process mutex is not held across `execution.result().await` (`sandbox_factories.rs:1491-1620`);
- terminal outcome detail now includes zero exit codes/signals in `bash_job_outcome` (`sandbox_factories.rs:1447-1475`).

These are **not** counted as user-visible fixes because the production GPUI seam never reaches them.

### Residual or regressed defects

All 12 defects in `defects.json` remain active at exact candidate 2af33fae. `GPUI-JOBS-TOOLING-ABSENT` is a new production regression in shape; the others are residual or residual-changed as classified per defect.

## Pass/fail matrix

| row | surface | production status | classification | defects | native-library note |
|---|---|---|---|---|---|
| BG-01 | run_in_background schema advertisement and output schema | fail | residual-changed | GPUI-JOBS-TOOLING-ABSENT, BASH-SCHEMA-BACKGROUND | native schema has the fields but copy/output shape is not oracle-exact |
| BG-02 | background start acknowledgement | fail | residual-changed | BASH-BG-ACK-TEXT | native branch exists but emits wrong text |
| BG-03 | job registration, owner, output pump, durable registered/settled records | fail | new production regression | GPUI-JOBS-TOOLING-ABSENT | native jobs registry/pump exists but is not composed into GPUI production |
| BG-04 | job_output consuming cursor/result delivery | fail | new production regression | GPUI-JOBS-TOOLING-ABSENT | native tool exists but is not composed into GPUI production; see concurrency/wait residuals |
| BG-05 | job_output concurrency contract | fail | residual | JOBS-OUTPUT-CONCURRENCY | directly residual in candidate native tool definition |
| BG-06 | wait release and exactly-once completion settlement | fail | residual | JOBS-WAITER-LEAK | directly residual despite registry cancellation race improvement |
| BG-07 | job tool error identity and kill failure propagation | fail | residual | JOBS-ERROR-IDENTITY | directly residual in facade |
| BG-08 | completion notices and jobs system prompt in GPUI production composition | fail | residual-in-gpui | JOBS-PRODUCTION-NOTICE-WIRING, GPUI-JOBS-TOOLING-ABSENT | native plugin wiring exists but is unwired in production |
| BG-09 | foreground timeout promotion into background job | fail | residual-in-gpui | BASH-TIMEOUT-PROMOTION-MISSING | native branch implemented but not used by BrowserBackend |
| BG-10 | job_kill reaches running process | fail | fixed-in-unwired-native/new-production-absence | GPUI-JOBS-TOOLING-ABSENT | fleet45 mutex lockout appears fixed in start_bash_job: process mutex is not held across result wait; however no production job exists to kill |
| BG-11 | SIGTERM-to-SIGKILL termination escalation | fail | residual-in-gpui | PROC-SIGNAL-TREE-PRODUCTION | native bash-local implements escalation but production bypasses it |
| BG-12 | process-tree/managed-range termination | fail | residual-in-gpui | PROC-SIGNAL-TREE-PRODUCTION | native bash-local uses process_group(0)/negative pgid but production bypasses it |
| BG-13 | background bash terminal outcome detail in job_output/job_list/notices | fail | fixed-in-unwired-native/new-production-absence | GPUI-JOBS-TOOLING-ABSENT | bash_job_outcome includes exit code zero and signal details; production exposes no jobs |
| BG-14 | large-output spill path/drop notices for foreground and job output | fail | residual | BASH-SPILL-LOSS | collector exists but sandbox/job projections discard paths; production worse |
| BG-15 | background/foreground cwd projection feeding bash jobs | fail | residual | BASH-CWD-PROJECTION | native uses agent header cwd, not workingDirectory.ensure; production uses process cwd |
| BG-16 | managed DSH_* environment in bash jobs | fail | residual | BASH-ENV-BUILTINS | native partial collection omits profile/install/node facts; production no collection |

## Defect details

### GPUI-JOBS-TOOLING-ABSENT — The GPUI production command plane no longer exposes run_in_background or any job_output/job_list/job_kill tool: BrowserBackend creates a fresh ToolRegistry, registers only its primitive foreground bash fallback, and desktop never passes the booted tools/jobs services or a legacy_tools payload. (**critical**, new regression at the GPUI production seam)

fleet45 overlap: changed: fleet45 had broken but present background/job tools; exact candidate removes them from the production command-plane registry

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:1780-1795 (legacy_tools defaults None)`
- `rust/apps/web/src/backend.rs:1969-2085 (only native foreground bash fallback)`
- `rust/apps/web/src/backend.rs:2468-2499 (fresh registry + native bash + TurnCompositionServices)`
- `rust/apps/dsh/src/desktop.rs:168-190 (booted runtime extraction omits tools/jobs)`
- `rust/apps/dsh/src/desktop_remote.rs:760-767 (default options; no legacy_tools)`
- `excerpts/production-composition-grep.txt lines 1-13: all production job/background hooks NO MATCH`

Oracle refs:
- `packages/shell/tool-bash/src/index.ts:544-551`
- `packages/jobs/tool-jobs/src/index.ts:434-614`

Reproduction:
1. Inspect exact candidate production composition; the bash schema contains no run_in_background and backend.rs contains no job_output/job_list/job_kill registration.
2. In a live GPUI session, ask the model to use run_in_background or job_list: the tools are not in the model tool inventory. Runtime probe evidence is in runtime-result.json when available; static exact-candidate composition is independently decisive.

Impact: All background-job user behavior is absent in the shipped GPUI command plane, independent of the unwired native jobs implementation.

### BASH-SCHEMA-BACKGROUND — Neither the production fallback nor the unwired native shell composition is oracle-exact for bash schema/acknowledgement contracts. Production omits workdir/run_in_background and advertises an open object output schema; the native factory has run_in_background but paraphrases its description and keeps kill-on-expiry timeout text even when promotion is enabled. (**major**, residual-changed)

fleet45 overlap: residual but worse/changed: fleet45 advertised a flawed run_in_background schema; candidate production omits it entirely, while the unwired native shell factory uses non-oracle copy

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:1971-1979`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:779-870`
- `static-mechanical-checks.json production_backend.schema_has_run_in_background=false, native_shell_composition.schema_background_description_oracle_exact=false`

Oracle refs:
- `packages/shell/tool-bash/src/index.ts:414-435`
- `packages/shell/tool-bash/src/index.ts:449-512`

Reproduction:
1. Compare the exact candidate model-facing bash parameters/output schema with oracle text field-by-field.
2. Expected background text: "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."; candidate native text differs, production has no field.

Impact: Model-visible tool contract is not source-compatible with oracle clients/models even where the new native shell implementation exists.

### BASH-BG-ACK-TEXT — The exact oracle background acknowledgement `started background job <jobId>` is not implemented. The unwired native shell renderer emits `[running in background job <id>]`; the production fallback has no background result branch at all. (**critical**, residual-changed)

fleet45 overlap: residual in substance, changed in location: the fleet45 bogus no-output renderer is gone from native composition, but the new renderer still does not emit the oracle acknowledgement and production cannot start background jobs

Candidate/static evidence:
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1068-1078`
- `rust/apps/web/src/backend.rs:1868-1917`
- `static-mechanical-checks.json render_ack_oracle_exact=false`

Oracle refs:
- `packages/shell/tool-bash/src/index.ts:514-520`

Reproduction:
1. Start any bash call with run_in_background:true in a composition that reaches the native shell factory; inspect rendered model-facing text.
2. Compare with the oracle renderer; exact text differs.

Impact: Snapshot/model-visible transcript parity fails on the first background job acknowledgement.

### JOBS-OUTPUT-CONCURRENCY — job_output remains marked concurrency-safe even though reads consume output cursors and can withdraw completion notices. Oracle marks only job_list concurrency-safe. (**major**, residual)

fleet45 overlap: residual: the same incorrect marker survives in the candidate native job_output definition, though the GPUI production absence currently masks it

Candidate/static evidence:
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:635-656`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:726-741`

Oracle refs:
- `packages/jobs/tool-jobs/src/index.ts:434-547`
- `packages/jobs/tool-jobs/src/index.ts:549-555`

Reproduction:
1. Register the native jobs tools in a test composition, start a job with unread output, and issue parallel job_output calls. The scheduler may run consuming reads concurrently because is_concurrency_safe returns true.

Impact: Parallel model calls can race consuming cursors/notice withdrawal and lose ordering guarantees.

### JOBS-WAITER-LEAK — A user-steered job_output wait still leaks registry waiter_ids and corrupts exactly-once settlement delivery. run_job_output_wait polls the registry wait future; when user input wins it breaks out and drops that future. The waiter id removal is inside the dropped registry future, so it never runs. (**critical**, residual)

fleet45 overlap: residual: central registry cancellation improved one race, but user-steered waits still drop the pinned wait future before waiter cleanup executes

Candidate/static evidence:
- `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:837-865`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:661-695`

Oracle refs:
- `packages/jobs/tool-jobs/src/index.ts:476-525`
- `packages/jobs/jobs-local/src/index.ts:512-544`
- `packages/jobs/jobs-local/src/index.ts:619-650`

Reproduction:
1. In a native test composition, start a long job, call job_output wait:true, insert user-authored next-step input, then let the job settle without another wait.
2. The steered branch drops the wait future before registry.rs removes waiter_id; settlement is treated as awaited and completion notice delivery is suppressed.

Impact: Completion notices can be lost exactly once semantics are inverted; stale waiters affect settlement awaited state.

### JOBS-ERROR-IDENTITY — Native job facades convert coded registry failures into bare strings/type_error, and kill maps every non-Requested outcome—including producer cancel errors—to AlreadyFinished instead of propagating failure while leaving lifecycle state unchanged. (**major**, residual)

fleet45 overlap: residual: ComposedJobsFacade still strips JobError identity and collapses kill failures

Candidate/static evidence:
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:356-405`
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:786-807`
- `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:771-805`

Oracle refs:
- `packages/jobs/jobs-local/src/index.ts:412-429`
- `packages/jobs/jobs-local/src/index.ts:500-510`
- `packages/jobs/tool-jobs/src/index.ts:599-612`

Reproduction:
1. Call job_output or job_kill for an unknown/foreign job in the native composition, or make a producer cancel hook fail. Compare error name/code/outcome to oracle JobError semantics.

Impact: Clients cannot distinguish unknown/foreign jobs or failed cancellation; a failed kill is misreported as already finished.

### JOBS-PRODUCTION-NOTICE-WIRING — Completion notices and the tool:jobs system prompt are absent from the GPUI production command plane. The candidate added plausible native ToolJobsPlugin wiring, but BrowserBackend never composes that plugin/service into its fresh tool registry or live-agent registry. (**critical**, residual-in-gpui / fixed-only-in-unwired-native-plugin)

fleet45 overlap: residual for the GPUI production surface; the native ToolJobsPlugin now has prompt/subscription/delivery code, but it is not connected to BrowserBackend production agents

Candidate/static evidence:
- `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:459-620 (native wiring exists)`
- `rust/apps/web/src/backend.rs:2468-2499 (separate production registry/composition)`
- `rust/apps/dsh/src/desktop.rs:168-190 (booted jobs/tools are not passed)`
- `excerpts/production-composition-grep.txt lines 1-13`

Oracle refs:
- `packages/jobs/tool-jobs/src/index.ts:313-432`

Reproduction:
1. In the GPUI backend, start a short background bash job and do not call job_output. Because background/job tools are not even registered, no durable tool-jobs completion notice can be produced; the native plugin subscription is in a different/unused composition.

Impact: The model is neither instructed how to manage jobs nor notified when they finish in product GPUI sessions.

### BASH-TIMEOUT-PROMOTION-MISSING — Foreground bash timeout in production is not promoted to a live background job. The primitive backend path applies tokio::time::timeout to child.wait_with_output and returns timedOut without any registry job; the central native promotion branch never feeds this registry. (**critical**, residual-in-gpui / implemented-only-in-unwired-native-shell)

fleet45 overlap: residual for GPUI production; native shell composition now has a promotion branch, but the production fallback still executes outside the jobs registry and timeout-kills

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:2012-2058`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1690-1810`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2048-2075`

Oracle refs:
- `packages/shell/tool-bash/src/index.ts:383-397`
- `packages/shell/tool-bash/src/index.ts:553-567`
- `packages/shell/tool-bash/src/render.ts:77-82`

Reproduction:
1. Run foreground `sleep 5` with timeoutMs:100 in GPUI. Oracle returns kind promoted with a live jobId; production returns a foreground timeout and no job id.

Impact: Long-running foreground commands cannot be collected or managed after timeout in product GPUI.

### PROC-SIGNAL-TREE-PRODUCTION — The production fallback spawns /bin/bash as a plain tokio child with no process_group/setsid, no SIGTERM grace phase, and no managed process-tree/range termination. kill_on_drop/timeout can at most target the direct shell process. (**critical**, residual-in-gpui)

fleet45 overlap: residual for the production execution path; native bash-local support now has process groups and escalation, but BrowserBackend bypasses it

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:2007-2023`
- `rust/apps/web/src/backend.rs:2042-2058`
- `static-mechanical-checks.json production_backend.has_process_group_or_setsid=false and has_sigterm_or_sigkill_logic=false`
- `rust/crates/shell/bash-local/src/units/u110b/process.rs:215-320 and 387-470 show the fixed but bypassed native support`

Oracle refs:
- `packages/subprocess/subprocess/src/types.ts:84-98`
- `packages/subprocess/subprocess-local/src/spawn.ts:126-157`
- `packages/subprocess/subprocess-local/src/spawn.ts:360-390`
- `packages/subprocess/subprocess-local/src/spawn.ts:456-500`

Reproduction:
1. Run `(sleep 60; echo child-done) & wait` or a SIGTERM-trapping command through production bash and timeout/cancel it. Oracle signals the detached group with SIGTERM then SIGKILL; production has no group or grace mechanism.

Impact: Descendant processes can survive cancellation/timeouts and cleanup traps cannot run in GPUI production.

### BASH-SPILL-LOSS — Large-output spill behavior remains non-oracle. The production fallback exposes no spillPath, does not render truncation notices, reads the leading bytes rather than the tail, and deletes stdout/stderr files on drop. The native bash-local collector supports spill files, but bash-sandbox projections omit them and bash job sources hard-code spill_path None. (**critical**, residual)

fleet45 overlap: residual and changed: production now caps the first 64KiB rather than preserving oracle tail semantics, still deletes temp files; unwired native implementation also drops spill paths at sandbox/job projections

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:1943-1965`
- `rust/apps/web/src/backend.rs:2059-2078`
- `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:665-700`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1438-1445`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:947-967`

Oracle refs:
- `packages/shell/bash-local/src/index.ts:100-106`
- `packages/shell/bash-local/src/index.ts:154-168`
- `packages/shell/tool-bash/src/render.ts:11-15`
- `packages/shell/tool-bash/src/render.ts:97-117`
- `packages/jobs/tool-jobs/src/render.ts:75-84`

Reproduction:
1. Produce >64KiB stdout in production foreground bash and inspect result/render/temp files. In the native composition, inspect BashRunResult and job output spillPaths after ring loss. Neither exposes the oracle durable complete-output paths.

Impact: Complete output is irrecoverable or invisible; the model receives silently misleading truncated/head output.

### BASH-CWD-PROJECTION — Bash cwd still bypasses the oracle working-directory projection/ensure contract. Production ignores the session cwd entirely and uses process current_dir. The unwired native shell composition uses agent.header().cwd plus manual relative resolution, with no projection state, existence validation, or recovery commit. (**critical**, residual)

fleet45 overlap: residual and worsened in production: fallback now uses process current_dir; native remediation uses immutable agent header cwd rather than workingDirectory.ensure

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:2007-2015`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1347-1363`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1970-1976`

Oracle refs:
- `packages/shell/tool-bash/src/index.ts:534-535`
- `packages/session/working-directory/src/index.ts:155-189`

Reproduction:
1. Create a session in /tmp/a, move workspace root to /tmp/b through the host, then run `pwd` without workdir. Oracle resolves/ensures /tmp/b; production uses the app process cwd and native code reads only the session header.

Impact: Commands execute in the wrong directory after workspace moves or directory recovery.

### BASH-ENV-BUILTINS — The production fallback performs no managed DSH_* environment collection at all. The unwired native shell composition calls shell_env.collect but passes profile:None and node_executable:None, so DSH_PROFILE/DSH_PROFILE_DIR/DSH_INSTALL_DIR/DSH_NODE_EXECUTABLE are missing even before considering contributors. (**major**, residual)

fleet45 overlap: residual and worsened in production: fallback injects no managed DSH_* environment; native collects shellEnv but omits profile/install/node facts

Candidate/static evidence:
- `rust/apps/web/src/backend.rs:2012-2023 (no env setup)`
- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1977-1988`
- `rust/crates/shell/shell-env/src/units/u114a/mod.rs:331-370`

Oracle refs:
- `packages/shell/shell-env/src/index.ts:159-200`
- `packages/shell/tool-bash/src/index.ts:536-542`

Reproduction:
1. Run `env | grep ^DSH_ | sort` through production bash and compare with oracle shellEnv.collect for the same session/profile. In native composition inspect omitted profile/node keys.

Impact: Model shell commands receive incorrect harness facts and contributor-dependent behavior diverges.

## Runtime freshness/serialization record

- First manifest check: `2026-11-29T08:45:02Z` (manifest absent).
- Additional machine-recorded probes: `runtime-polls.jsonl`.
- Manifest present by `2026-11-29T08:53:16Z`; binary build time `2026-11-29T08:51:23.639205+00:00`; sha256/size verification passed for both `dsh` and `dsh-gpui` in `binary-verification.json`.
- Runtime probe launch/lock details: `runtime-result.json` records **blocked**. The exact binary was hash/size-verified, but `/tmp/dsh50-runtime-lock` was continuously held/reacquired by other fleet50 lanes; this lane polled without stealing it, never acquired it, launched no product process, and stopped its waiter before finalizing. Runtime lock owner examples are in `runtime-polls.jsonl` and `runtime-result.json`.
- Screenshot time: none; this lane validates command-plane/model-visible behavior rather than pixels.

## Artifact guide

- `static-mechanical-checks.json` — boolean mechanical evidence.
- `source-index.json` — exact candidate/oracle line anchors.
- `blob-continuity.json` — fleet48-to-candidate hash continuity for behavior-owning files.
- `matrix.json` — machine-readable pass/fail matrix.
- `defects.json` — machine-readable defect records with refs and reproduction steps.
- `binary-verification.json` and `runtime-polls.jsonl` — runtime freshness/blocking evidence.
- `excerpts/` — small exact source excerpts only; no binaries, node_modules, payload caches, target dirs, or runtime state.
- `commands.log` — reproducible read-only command set.
