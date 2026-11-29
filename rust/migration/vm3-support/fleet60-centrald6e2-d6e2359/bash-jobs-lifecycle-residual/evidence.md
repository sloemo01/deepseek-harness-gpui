# bash-jobs-lifecycle-residual evidence

- Lane: `bash-jobs-lifecycle-residual`
- Exact central candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Oracle observed during validation: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Baseline treated only as prior evidence: fleet58 candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Outcome: **FAIL, 12 counted residual defects**
- Validation scope: exact-source static comparison plus fresh exact-binary headless and controlled desktop runtime. No product source was edited, committed, pushed, or branch-switched.

## Binary freshness and runtime serialization

`build-manifest-copy.json` and `binary-verification.json` record:

- manifest candidate commit: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- manifest `built_at`: `2026-11-29T15:20:18.665153+00:00`
- `/tmp/dshcentralrel-target/release/dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size `62089168`, exact manifest match
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size `60899936`, exact manifest match

The executable filesystem mtimes are about `15:09:53Z` and `15:10:09Z`, earlier than manifest `built_at`/`mtime` at `15:20:18Z`. The manifest notes unchanged artifacts reused from the immediately preceding exact-candidate build; sha256 and size are exact, so these binaries are the manifest-described candidate artifacts. Runtime was therefore not blocked.

Runtime serialization was obeyed. The lane waited for the shared mkdir lock, acquired `/tmp/dsh60-runtime-lock` at `2026-11-29T15:30:40.814294Z`, wrote its owner file, held the lock through both measurements, killed its process trees, removed temporary payload state, and released the lock at `2026-11-29T15:34:06.568798Z`. A later lock owner observed after lane completion belongs to another lane and was not stolen or touched.

Exact invocation shapes are in `exact-commands.txt`.

## Fresh runtime results

### Production headless admission: fail

Fresh launch times are in `runtime-probe-run.json`; parsed results are in `headless-analysis.json` and `session-ae177f11-5d00-4c8a-b6b6-bb40271c48d9-decompressed.jsonl`.

- launch: `2026-11-29T15:30:40.814911Z`
- exit: `2026-11-29T15:31:16.869517Z`, exit code 0
- `request/header` has **no `tools` key**
- zero durable tool calls/results
- assistant answered `runtime-bash-ok` without executing bash

This reproduces `HEADLESS-PROFILE-TOOLS-ABSENT` in production headless. It is independent evidence for the lane because background jobs cannot be model-invoked in that profile at all.

### Controlled desktop admission: pass, then lifecycle admission fails

`desktop-lifecycle-analysis.json`, `runtime-jobs-evidence-extract.json`, and `desktop-lifecycle-result.filtered.json` record the controlled desktop session.

- launch: `2026-11-29T15:31:19.577499Z`
- probe exit: `2026-11-29T15:34:06.543508Z`
- request/header `tool_count`: `41`
- required tools present: `bash`, `job_output`, `job_list`, `job_kill`
- exact bash timeout description: present
- exact bash background description: present
- bash parameter object advertised without `additionalProperties:false`
- job tool advertised parameter schemas match oracle names/descriptions/required keys in the request surface

This is the positive/changed row relative to fleet58: the controlled desktop now reaches a real NVIDIA-backed turn and invokes the first bash background call rather than stopping at a DeepSeek 401.

However, the only bash call was:

```json
{"description":"Start completion job","command":"printf completion-marker","run_in_background":true}
```

It returned at event seq 17:

```text
Error: session "session-b1a81752-6cb0-447e-adda-6668ce2e9f27" has no live agent (background job owner must be live)
```

with structured error `JobError` / `JOB_OWNER_NOT_LIVE`. There were zero `job/registered`, `job/settled`, or completion-notice events. Therefore no job id existed. The controlled prompt's downstream output/wait/kill/process-tree steps could not execute; absence of `sleep 987654` is only a negative control, not proof of correct process cleanup.

## Static exact-source results

`static_validate.py` used `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>`; it did not trust the mutable checkout. Results are in `static-analysis.json` and `static-validate-run.json`. `relevant-diff-from-fleet58-static.txt` compares relevant implementation files mechanically with fleet58.

Relevant lifecycle implementation files are byte-unchanged from fleet58: jobs integration, jobs-local registry, tool-jobs execution/controller, subprocess-local implementation, bash-sandbox execution, headless runner, and desktop host. The only relevant sandbox-factory source change is a visibility-only helper change; composer changes add a scope key to pre-step invocation and do not repair owner registration. Thus fleet58 conclusions were revalidated rather than copied.

Counted defects, with exact reproduction details, oracle refs, and candidate refs, are in `defects.json`:

1. `HEADLESS-PROFILE-TOOLS-ABSENT` — critical residual
2. `JOBS-OWNER-REGISTRY-CAPTURE` — critical residual
3. `BASH-SCHEMA-RESIDUAL-MISMATCH` — major residual
4. `BASH-BG-ACK-TEXT` — major residual
5. `BASH-CWD-PROJECTION` — major residual
6. `BASH-ENV-BUILTINS` — major residual
7. `BASH-SPILL-LOSS` — critical residual
8. `JOBS-OUTPUT-CONCURRENCY` — major residual
9. `JOBS-WAITER-LEAK` — critical residual
10. `JOBS-ERROR-IDENTITY` — major residual
11. `JOBS-COMPLETION-BUSY-CLASSIFICATION` — major residual
12. `PROC-KILL-ESCALATION` — critical residual

### Important exact references

Schema/ack/cwd/env/spill:

- oracle open schema/test: `packages/core/tools/src/schema.ts:445-459`, `packages/core/tools/tests/tools.spec.ts:2847-2850`
- oracle bash schema/render/runtime collection: `packages/shell/tool-bash/src/index.ts:426-542`
- oracle shell env facts: `packages/shell/shell-env/src/index.ts:159-201`
- oracle bash/subprocess spill/grace contracts: `packages/shell/bash-local/src/index.ts:90-105`, `packages/shell/bash-local/src/index.ts:149-173`, `packages/subprocess/subprocess/src/types.ts:77-107`
- candidate closed validation: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2169-2199`
- candidate `exitCode` uses number-or-null: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:849-864`
- candidate ack text `[running in background job ...]`: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1082-1091`
- candidate immutable header cwd: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1984-1990`
- candidate `profile: None`, `node_executable: None`: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1991-1998`
- candidate foreground/background spill paths forced to `None`: `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:953-967`, `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1439-1457`
- candidate output representation has no spill field: `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-695`

Jobs owner/output/wait/notices/errors:

- oracle owner registration lazily resolves live agents: `packages/jobs/jobs-local/src/index.ts:376-386`
- oracle wait cleanup: `packages/jobs/jobs-local/src/index.ts:512-543`
- oracle job tool concurrency/error/kill semantics: `packages/jobs/tool-jobs/src/index.ts:434-620`
- oracle completion delivery uses live owner status: `packages/jobs/tool-jobs/src/index.ts:372-413`
- candidate one-time captured agents registry: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:426-435`
- candidate owner lookup path: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:228-235`
- candidate `job_output` marked concurrency-safe: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:637-659`
- candidate uncancelled facade wait / steered drop: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:666-688`, `rust/crates/jobs/tool-jobs/src/units/u037b/execute.rs:194-224`
- candidate waiter cleanup is inside the wait future: `rust/crates/jobs/jobs-local/src/units/u039c/registry.rs:802-875`
- candidate kill collapse/error erasure: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:352-400`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:690-693`, `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:797-800`
- candidate busy/idle inference from empty inboxes: `rust/crates/boot/app-boot/src/units/u093a/jobs_factories.rs:821-876`

Process-tree termination:

- oracle SIGTERM then SIGKILL after grace: `packages/subprocess/subprocess-local/src/spawn.ts:360-375`
- candidate immediate process-group `Signal::KILL`: `rust/crates/subprocess/subprocess-local/src/local.rs:174-188`
- candidate file has no SIGTERM/grace escalation; its own test expects signal 9: `rust/crates/subprocess/subprocess-local/src/local.rs:266-273`

## Fleet45 overlap

`fleet45-overlap-classification.json` mechanically reclassifies fleet45 rows at exact candidate:

- residual: 9
- fixed-with-residual-successor: 2
- fixed: 3
- stale: 0
- new: 0

`BASH-TIMEOUT-PROMOTION-MISSING` remains fixed at schema/admission level and was positively confirmed in the controlled desktop request/header. `JOBS-KILL-LOCKOUT` and `JOBS-BASH-OUTCOME-DETAIL` remain statically fixed. `JOBS-PRODUCTION-NOTICE-WIRING` remains fixed only in the narrow wiring sense, with residual successor `JOBS-COMPLETION-BUSY-CLASSIFICATION`. `PROC-PROCESS-GROUP-ESCAPE` remains fixed only in the narrow process-group reachability sense, with residual successor `PROC-KILL-ESCALATION`.

## Pass/fail matrix

The matrix is machine-readable in `matrix.json`. Key rows:

- pass: exact binary hash/size verification
- pass: controlled desktop tool admission, 41 tools, exact timeout/background copy
- pass: advertised bash/job parameter surfaces in the desktop request/header
- fail: production headless exposes no model-visible tools
- fail: first background job admission returns `JOB_OWNER_NOT_LIVE`
- fail: schema residual, ack text, cwd/env, spill, output concurrency, waiter lifecycle, error identity, completion classification, immediate SIGKILL
- blocked by owner defect: dynamic output cursor behavior, wait behavior, kill behavior, completion notices, and process-tree cleanup
- partial: process-group signaling exists, but escalation semantics are wrong

## Artifact discipline and cleanup

No GUI screenshot is applicable to this lane: runtime evidence came from serialized CLI/headless output and controlled desktop-host JSON/session logs rather than an interactive GUI screenshot surface. Artifacts contain JSON, logs, small source excerpts, and lane-local probe scripts only. No binaries, node_modules, payload caches, target directories, or extraction trees were copied. Temporary runtime directories under `/tmp/dsh60-jobs-*` were removed by the lane probe. A 10 MB verbose raw runtime JSON was reduced to `desktop-lifecycle-result.filtered.json` plus `runtime-jobs-evidence-extract.json` and deleted inside the assigned artifact scope.

`desktop-host.stderr.log` contains benign bootstrap/build and model retry noise; the decisive controlled evidence is in `runtime-jobs-evidence-extract.json` and `desktop-lifecycle-analysis.json`.
