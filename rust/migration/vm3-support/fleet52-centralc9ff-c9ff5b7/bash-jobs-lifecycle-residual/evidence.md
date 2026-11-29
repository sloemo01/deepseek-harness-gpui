# Bash/jobs lifecycle residual validation — fleet52 central c9ff5b7

Lane: `bash-jobs-lifecycle-residual`  
Verdict: **FAIL — 13 unresolved defects**  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Machine-readable outputs: `result.json`, `defects.json`, `matrix.json`, `static-mechanical-checks.json`, `binary-verification.json`

## Bottom line

Central `c9ff5b75` materially rewrote the app-boot shell/jobs implementation, but the GPUI production command plane does not compose that implementation. The production `BrowserBackend` still registers only a simplified foreground-only native bash tool. It exposes no `run_in_background` argument and no `job_output`, `job_list`, or `job_kill` tools, and it has no jobs controller/prompt/settlement delivery plane.

Consequently, most fleet45 background-jobs behavior is not end-to-end fixed even where the dormant replacement implementation improved. Two old mechanisms are **stale/replaced** in dormant code (`JOBS-KILL-LOCKOUT`, `JOBS-BASH-OUTCOME-DETAIL`), but they cannot count as user-visible fixed behavior because production jobs are absent.

## Production composition evidence

Exact candidate evidence, not mutable checkout evidence:

- `rust/apps/dsh/src/desktop_remote.rs:760-765`: `install_desktop_remote` opens `BrowserBackend` with `BrowserBackendOptions::default()`.
- `rust/apps/web/src/backend.rs:1827-1848`: default options include `legacy_tools: None`.
- `rust/apps/web/src/backend.rs:2020-2029`: production native bash schema is only `description`, `command`, and `timeoutMs`; there is no `run_in_background` or `workdir`, and output schema is permissive `additionalProperties`.
- `rust/apps/web/src/backend.rs:2063-2105`: production bash uses process cwd and plain `tokio::process::Command` with `kill_on_drop`; there is no process group, job registration, promotion, managed env construction, or spill exposure.
- `rust/apps/web/src/backend.rs:2523-2530`: backend creates a registry and registers this native bash tool; legacy tooling activation is conditional on `legacy_tools` and is `None` here.
- `rust/apps/web/src/backend.rs:2543-2566`: composition passes this registry into `TurnCompositionServices`/`NativeSessionComposition`; no jobs factories are introduced.
- `rust/apps/web/src/backend.rs` contains no production registration of `job_output`, `job_list`, `job_kill`, no jobs controller, and no settlement-delivery subscription on this BrowserBackend command plane.

Exact excerpts: `excerpts/rust-production-backend-native-bash-1915-2137.txt`, `excerpts/rust-production-backend-composition-2488-2628.txt`, `excerpts/rust-desktop-remote-backend-composition-748-824.txt`.

## Dormant replacement evidence

The app-boot implementation has genuine improvements:

- Background/promoted shell paths now exist (`sandbox_factories.rs:1997-2072`).
- The child-mutex kill lockout mechanism was replaced by shared execution plus cancellation token (`sandbox_factories.rs:1491-1594`; `bash-sandbox/mod.rs:1043-1112`).
- Terminal outcome detail now includes zero exits and signal detail (`sandbox_factories.rs:1447-1488`).
- Jobs prompt/controller/subscription/delivery logic now exists (`jobs_factories.rs:467-585`, `jobs_factories.rs:819-875`).

But the same dormant implementation still fails key oracle checks:

- Schema descriptions and closed-schema details are not oracle-exact; `exitCode` is `number` rather than oracle `integer` (`sandbox_factories.rs:769-890`).
- Background acknowledgement is `[running in background job <id>]`, not `started background job <id>` (`sandbox_factories.rs:1068-1078`; oracle `packages/shell/tool-bash/src/index.ts:542-547`).
- Cwd uses immutable header/workspace fallback rather than `workingDirectory.ensure` (`sandbox_factories.rs:1970-1976`).
- Shell env facts hard-code `profile: None` and `node_executable: None` (`sandbox_factories.rs:1977-1984`).
- Bash result/job source spill paths remain `None` (`sandbox_factories.rs:940-953`, `sandbox_factories.rs:1425-1444`; `bash-sandbox/mod.rs:663-681`).
- `job_output` is still incorrectly concurrency-safe (`jobs_factories.rs:635-657`).
- `ComposedJobsFacade` still strips coded errors to strings and maps any non-requested kill outcome/error to `AlreadyFinished` (`jobs_factories.rs:337-400`, `jobs_factories.rs:757-810`).
- User-steered wait release drops the pinned registry wait future before registry cleanup, so waiter IDs can remain (`tool-jobs/execute.rs:194-224`; registry cleanup `registry.rs:815-875`).
- The local execution provider creates a process group but immediately uses group `SIGKILL`; it has no SIGTERM/grace escalation (`subprocess-local/local.rs:165-188`).

Exact excerpts are under `excerpts/`; mechanical true/false evidence is in `static-mechanical-checks.json`.

## Oracle comparison anchors

Key oracle contracts compared mechanically:

- Bash registration/promotion/background behavior: `packages/shell/tool-bash/src/index.ts:303-412`.
- Bash exact schema/output schema: `packages/shell/tool-bash/src/index.ts:414-512`.
- Bash truncation/spill/promotion/loss rendering: `packages/shell/tool-bash/src/render.ts:11-15`, `77-82`, `97-117`.
- Bash terminal outcome detail: `packages/shell/tool-bash/src/background.ts:43-64`.
- tool-jobs prompt/completion delivery: `packages/jobs/tool-jobs/src/index.ts:313-432`.
- `job_output`, `job_list`, `job_kill`: `packages/jobs/tool-jobs/src/index.ts:434-614`.
- Job ownership/errors/wait/settle: `packages/jobs/jobs-local/src/index.ts:412-429`, `500-544`, `619-650`.
- POSIX process group and SIGTERM escalation: `packages/subprocess/subprocess-local/src/spawn.ts:126-151`, `340-500`.

## Pass/fail matrix summary

13 rows fail:

1. `BG-PROD-01` — production job tool composition (**new**).
2. `BG-SCHEMA-01` — background schema/output schema (**changed**).
3. `BG-ACK-01` — background acknowledgement (**changed**).
4. `BG-CWD-01` — working-directory projection/ensure (**residual**).
5. `BG-ENV-01` — managed `DSH_*` environment (**residual**).
6. `BG-SPILL-01` — durable output spills (**residual**).
7. `OUT-01` — job output concurrency safety (**residual**).
8. `WAIT-01` — waiter cleanup under user steering/abort (**residual**).
9. `ERR-01` — coded job error identity (**residual**).
10. `KILL-01` — SIGTERM grace escalation (**residual**).
11. `NOTICE-01` — user-visible completion notices in production (**residual**).
12. `PROMOTE-01` — foreground timeout promotion (**residual**).
13. `TREE-01` — production process-tree termination (**residual**).

Two rows are static-stale/pass-in-dormant-replacement but production-unreachable:

- `KILLLOCK-01` — old child-mutex kill lockout mechanism removed/replaced.
- `OUTCOME-01` — zero-exit/signal terminal detail corrected in dormant implementation.

Full matrix: `matrix.json`; detailed reproduction and oracle refs: `defects.json`.

## Binary freshness and runtime status

Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json` names candidate `c9ff5b7565c004d124b2c523119c712b01256938` and `built_at` `2026-11-29T09:59:45.796335+00:00`.

Before deciding whether runtime could launch, both binaries were independently verified at `2026-11-29T10:10:32.505627Z`:

- `dsh`: sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size `58411904` — matched manifest.
- `dsh-gpui`: sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size `59335840` — matched manifest.

A serialized desktop-host request/header probe (`runtime_validate.py`) was prepared and started, but `/tmp/dsh52-runtime-lock` remained continuously owned by other fleet lanes. It was terminated **before lock acquisition**. Therefore:

- no `dsh`, `dsh-gpui`, or GUI process was launched by this lane;
- no runtime screenshots exist;
- no runtime state directory was created or retained;
- no other lane's lock was stolen;
- `binary_built_at` in final output is empty because this lane is static-only.

This is acceptable for the verdict because exact-source production composition is independently decisive: even a perfect runtime could not expose job tools through a composition path that statically never registers them. The runtime probe would have added confirmation, but it cannot change the fail verdict.

## Prior-defect reclassification

| fleet45 defect | fleet52 classification | unresolved? |
|---|---|---:|
| `BASH-SCHEMA-BACKGROUND` | changed | yes |
| `BASH-BG-ACK-TEXT` | changed | yes |
| `BASH-CWD-PROJECTION` | residual | yes |
| `BASH-ENV-BUILTINS` | residual | yes |
| `BASH-SPILL-LOSS` | residual | yes |
| `JOBS-OUTPUT-CONCURRENCY` | residual | yes |
| `JOBS-WAITER-LEAK` | residual | yes |
| `JOBS-ERROR-IDENTITY` | residual | yes |
| `PROC-KILL-ESCALATION` | residual | yes |
| `JOBS-PRODUCTION-NOTICE-WIRING` | residual | yes |
| `BASH-TIMEOUT-PROMOTION-MISSING` | residual | yes |
| `JOBS-KILL-LOCKOUT` | stale/replaced, production unreachable | no |
| `PROC-PROCESS-GROUP-ESCAPE` | residual | yes |
| `JOBS-BASH-OUTCOME-DETAIL` | stale/replaced, production unreachable | no |

Plus one new central defect: `GPUI-JOBS-COMPOSITION-ABSENT`.

## Artifact discipline

No product source was edited. No commits, pushes, PRs, builds, dependency installs, broad tests, or extra worktrees occurred. Artifacts contain scripts, JSON, text excerpts, and logs only. No binaries, node_modules, payload caches, target directories, or large runtime state were copied. Temporary `/tmp` inspection files and the runtime state directory were removed.
