# fleet53 central6839 background-jobs lifecycle residual validation

Lane: `bash-jobs-lifecycle-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact scope: validation/evidence only; no product source edits, commits, pushes, PRs, branch switching, cargo builds, dependency installs, or extra worktrees.

## Verdict

**FAIL — 10 counted defects.**

Central `6839679c` materially changed the production composition seam. The fleet52 composition defect cannot simply be copied forward: the direct desktop path now passes booted profile tooling into `BrowserBackend`. Several previously dormant implementation fixes are therefore composition-reachable. Nevertheless, exact-source mechanical comparison still shows **9 residual background-jobs lifecycle defects**, and a fresh runtime probe exposes **1 new critical tool-admission defect** in the headless production profile.

Runtime completion/output/wait/kill/notice end-to-end validation was **blocked** by that admission defect: no model-visible tools appeared in the durable `request/header`, and no `tool/call`/`tool/result` events were committed. This runtime blocker is not used as a substitute for static oracle comparison; the residual defects above are independently decisive from exact source.

## Runtime freshness and serialization

Binary verification: `binary-verification.json`.

- Manifest candidate commit: `6839679c8d6163bd9a392e397c242a1b385b661f`
- Manifest `built_at`: `2026-11-29T10:56:56.692688+00:00`
- `dsh` sha256: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size `59119360` — matched manifest.
- `dsh-gpui` sha256: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size `59335328` — matched manifest.
- Verification time is recorded in `binary-verification.json`.
- This lane initially acquired runtime serialization lock `/tmp/dsh53-runtime-lock` and held it for the process launches described here, with owner/pid written inside. This lane did not steal another lane's lock.
- **Serialization incident:** while finalizing evidence, the lock owner file had already been overwritten by other lanes (first observed `right-sidebar-start-cards-residual`, then `stop-click-cancel-residual`). Because ownership no longer belonged to this lane, this lane did **not** remove the lock. This is an external lock-discipline violation/race that the coordinator must resolve.
- `dsh-gpui` was launched once and reached `backend Ready`; it spawned `/Users/devin/dsh-fleet53-runtime/dsh desktop-host ... --profile desktop` (evidence: `gpui-process.txt`). It was not driven through a full GUI/API interaction; this lane's process tree was killed during cleanup.

Exact commands: `exact-commands.txt`. Launch/probe timestamps: `runtime-launch-times.txt`.

## Runtime evidence

Files:

- `probe-job-list.jsonl` / `.stderr`
- `probe-bash.jsonl` / `.stderr`
- `probe-bash-kimi.jsonl` / `.stderr`
- `runtime-session-b561e9e0-decompressed.jsonl`
- `nvidia-model.patch.yml`

Findings:

1. The NVIDIA smoke corrected the launch syntax and reached completion.
2. The `job_list` probe produced no `tool_call`; the weak Nemotron model hallucinated a JSON array. This was not counted as valid job execution.
3. The `bash` probe produced no `tool_call`; output text `runtime-bash-ok` was not evidence of bash execution.
4. The decompressed durable session shows `request/header` at line/seq 7 containing `config.provider`/`config.model` but **no `tools` key**. The initial system prompt contains only identity/persona lines, not tool/jobs sections.
5. The stronger `moonshotai/kimi-k3.1-pro` probe explicitly concluded: `No bash tool is available in this session, so I could not execute the command or obtain a tool result.`
6. Headless NDJSON only projects committed durable `tool/call`/`tool/result` (`rust/crates/bundle/headless/src/units/u103a/json_stream.rs:400-431`). Their absence is therefore absence of committed tool use, not merely absent projection.
7. The request composer only writes `tools` when nonempty (`rust/crates/api/session-controller/src/units/u002/composer.rs:141-162`) and resolves scoped definitions at `composer.rs:2077-2091`.

This is counted as `HEADLESS-PROFILE-TOOLS-ABSENT`. It is precise as a fresh runtime headless production-profile defect; it is **not** overclaimed as proof that the GPUI interaction plane itself is toolless, because GPUI remote interaction was not completed.

## Composition changes since fleet52

These exact candidate source paths differ from fleet52 and close the old direct-composition hole structurally:

- `rust/apps/dsh/src/desktop.rs:187-205` obtains the booted profile `ToolRegistry`/`LiveAgentRegistry` and passes `Some((tools, agents))` into `install_desktop_remote`.
- `rust/apps/dsh/src/desktop_remote.rs:775-781` passes that as `profile_tooling` with `compose_plugin_manager: false` into `BrowserBackend::open_with_options`.
- `rust/apps/web/src/backend.rs:2559-2574` uses `profile.tools`/presets when supplied, and only falls back to the simplified native bash tool when absent.

Consequences:

- `GPUI-JOBS-COMPOSITION-ABSENT`: **fixed structurally**, not counted.
- `JOBS-PRODUCTION-NOTICE-WIRING`: **fixed structurally**, because `tool-jobs` plugin apply at `jobs_factories.rs:467-587` installs controller attachment, prompt section, inbox observer, session event linkage, registry settlement subscriber, and scoped tool registrations. Runtime end-to-end remains unverified due to `HEADLESS-PROFILE-TOOLS-ABSENT` and `JOBS-WAITER-LEAK`.
- `BASH-TIMEOUT-PROMOTION-MISSING`: **fixed structurally** because `sandbox_factories.rs:2037-2072` starts foreground work as a job and `wait_on_bash_job` promotes on timeout.
- `PROC-PROCESS-GROUP-ESCAPE`: **fixed** because `subprocess-local/src/local.rs:44-45` uses `process_group(0)` and `local.rs:174-188` signals the process group. This does **not** remove the separate SIGTERM-grace defect.
- `JOBS-KILL-LOCKOUT`: **fixed/stale mechanism** because `sandbox_factories.rs:1491-1594` uses a cancellation token and shared sandbox execution rather than the fleet45 child mutex.
- `JOBS-BASH-OUTCOME-DETAIL`: **fixed** because `sandbox_factories.rs:1447-1488` includes zero/nonzero exit detail and signal detail.

Byte continuity checks confirmed the core files for output wait/registry/subprocess/bash collection are unchanged since fleet52 where noted; `jobs_factories.rs` and `sandbox_factories.rs` primarily changed registration scoping and composition reachability, not the defect mechanisms below.

## Counted defects

Machine-readable details: `defects.json`. Pass/fail rows: `matrix.json`.

1. `HEADLESS-PROFILE-TOOLS-ABSENT` — critical/new. Fresh runtime headless profile admits no model-visible tools; durable `request/header` has no `tools`, no durable tool calls exist, and Kimi explicitly reports bash unavailable.
2. `BASH-SCHEMA-BACKGROUND` — critical/residual. `sandbox_factories.rs:779-820` paraphrases `run_in_background`; timeout still says killed despite promotion; `sandbox_factories.rs:835-890` diverges from oracle output schema including numeric rather than integer-or-null `exitCode`. Oracle: `packages/shell/tool-bash/src/index.ts:414-512`.
3. `BASH-BG-ACK-TEXT` — major/residual. Candidate renderer at `sandbox_factories.rs:1068-1078` emits `[running in background job ...]` rather than exact oracle `started background job ...` at oracle `index.ts:514-520`.
4. `BASH-CWD-PROJECTION` — critical/residual. Candidate reads immutable agent header cwd/workspace at `sandbox_factories.rs:1970-1976` rather than `workingDirectory.ensure(agent, signal)` at oracle `tool-bash/src/index.ts:524-542` and `packages/session/working-directory/src/index.ts:155-189`.
5. `BASH-ENV-BUILTINS` — major/residual. Candidate hard-codes `profile: None` and `node_executable: None` at `sandbox_factories.rs:1977-1984`; oracle expects complete execution facts (`packages/shell/shell-env/src/index.ts:101-114`, `164-200`).
6. `BASH-SPILL-LOSS` — critical/residual. `bash-sandbox/src/units/u112b/mod.rs:663-681` has no spill path in collected output; `sandbox_factories.rs:1425-1444` hard-codes job `spill_path: None`. Oracle durable spill expectations are `packages/shell/bash-local/src/index.ts:100-106`, `154-168`, `tool-bash/src/render.ts:97-117`, and `jobs/tool-jobs/src/render.ts:75-84`.
7. `JOBS-OUTPUT-CONCURRENCY` — major/residual. `jobs_factories.rs:637-659` marks `job_output` concurrency-safe despite consuming output/notice state; oracle registration is not safe (`packages/jobs/tool-jobs/src/index.ts:434-555`).
8. `JOBS-WAITER-LEAK` — critical/residual. `tool-jobs/execute.rs:194-224` drops a pinned wait future when user steering wins, so cleanup unregistering a waiter never runs; registry waiter/settlement behavior is in `jobs-local/registry.rs:815-875`, `1161-1180`. Oracle references: `packages/jobs/tool-jobs/src/index.ts:476-525`, `packages/jobs/jobs-local/src/index.ts:512-544`, `619-650`.
9. `JOBS-ERROR-IDENTITY` — major/residual. `jobs_factories.rs:337-400` converts registry errors to bare strings; `jobs_factories.rs:759-815` collapses any non-requested kill outcome including errors into already-finished. Oracle coded error/failure propagation is at `packages/jobs/jobs-local/src/index.ts:412-429`, `500-510`, and `packages/jobs/tool-jobs/src/index.ts:599-612`.
10. `PROC-KILL-ESCALATION` — critical/residual. `subprocess-local/src/local.rs:165-188` immediately sends SIGKILL to the process group/direct child; oracle requires managed-range SIGTERM then SIGKILL after grace (`packages/subprocess/subprocess/src/types.ts:84-98`, `packages/subprocess/subprocess-local/src/spawn.ts:340-390`).

## Reproduction summary

Static reproduction is mechanical comparison of exact candidate source extracted with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` against the TypeScript oracle line references above. Line-numbered source excerpts are under `static/` and focused excerpts under `excerpts/`.

Runtime reproduction for the admission blocker is in `exact-commands.txt`; no plaintext secrets appear in artifacts. The commands use only the hash-verified fleet53 runtime binaries.

## Artifact discipline and cleanup

No binaries, `node_modules`, payload caches, `.tmp` extraction trees, Rust target directories, or large runtime state were copied into artifacts. Artifacts contain only JSON, logs, small source excerpts, and one decompressed small session log.

Temporary state cleaned after evidence generation: lane-created `/tmp` probe copies and this lane's `dsh`/`dsh-gpui` process tree were removed/killed. The runtime lock directory `/tmp/dsh53-runtime-lock` was intentionally **not** removed because its owner file had been overwritten by other lanes; removing it would have stolen/corrupted another lane's active serialization state.

## Limitations

- GPUI web/desktop remote API automation was not completed; therefore `HEADLESS-PROFILE-TOOLS-ABSENT` is reported as a headless production-profile runtime defect, not as proven GPUI-specific absence.
- Completion notices, output pumping, wait release, and kill semantics were not runtime-exercised because the runtime admission blocker prevented all tool use. The matrix distinguishes static structural passes from unverified end-to-end behavior.
