# fleet58 bash/jobs lifecycle residual validation

Lane: `bash-jobs-lifecycle-residual`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Oracle: TypeScript/React checkout at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation mode: evidence only. No product source edited, committed, pushed, or branch-switched.

## Binary freshness and serialization

`/Users/devin/dsh-fleet58-runtime/build-manifest.json` was copied to `build-manifest-copy.json`. It names candidate commit `725e33f29b3c3e336fa9aade145c7de68d95701b` and `built_at` `2026-11-29T14:26:27.184922+00:00`.

`binary-verification.json` records exact sha256/size matches:

- `dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size `62089632`, built `2026-11-29T14:26:26.971022+00:00`
- `dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size `60798768`, built `2026-11-29T14:26:27.045220+00:00`

The first runtime probe acquired `/tmp/dsh58-runtime-lock` at `2026-11-29T14:31:56.929396Z`, launched headless at `14:31:56.930038Z`, exited it at `14:32:37.946814Z`, launched controlled desktop at `14:32:40.365698Z`, exited it at `14:33:01.808332Z`, and released the lock at `14:33:01.810417Z` (`runtime-probe-run.json`). A second controlled-desktop rerun was prepared after pinning the isolated profile model to NVIDIA; it never launched while this report was finalized because other fleet lanes continuously held the required mkdir lock. It was terminated before acquiring the lock, so no foreign lock was stolen or removed.

## Runtime findings

### Production headless: fail, fresh evidence

`headless-analysis.json` and `session-4e644da5-dfc8-49a9-8c47-3bf0923bde02-decompressed.jsonl` are fresh exact-binary evidence. The only `request/header` had provider `nvidia-nim`, model `moonshotai/kimi-k3.1-pro`, but **no `tools` key**. There were zero `tool/call` and zero `tool/result` events. The final assistant text was `runtime-bash-ok` even though the prompt required bash and explicitly said not to answer from memory. This reconfirms `HEADLESS-PROFILE-TOOLS-ABSENT` at the exact candidate.

### Controlled desktop: tool admission pass; lifecycle invocation not completed in first run

`desktop-lifecycle-analysis.json` is fresh exact-binary evidence. The controlled desktop `request/header` at seq 10 had 41 tools, including `bash`, `job_output`, `job_list`, and `job_kill`. It also exposed the exact oracle Bash timeout/background descriptions:

- timeout: `Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed.`
- background: `Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies.`

However, the first controlled desktop turn made no tool calls: it used profile default `deepseek-official`/`deepseek-flash` and received HTTP 401 for the available DeepSeek credential before model tool execution (`desktop-lifecycle-result.json`, events seq 14-16). Consequently the first run did not dynamically re-test owner admission, output cursors, waits, kills, completion notices, or process-tree cleanup. This is a runtime evidence limitation, not a pass. The static defects below remain exact-source confirmed independent of that model failure.

## Static exact-candidate findings

`candidate-excerpts.txt` was generated exclusively from `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>`. `oracle-excerpts.txt` contains the corresponding oracle excerpts. `static-analysis.json` mechanically records all predicate outcomes. Relevant implementation files are byte-unchanged since fleet57 except composition/backend files (`composer.rs`, `desktop_remote.rs`, `backend.rs`).

Residual/changed defects confirmed:

1. `HEADLESS-PROFILE-TOOLS-ABSENT` — fresh runtime failure above.
2. `JOBS-OWNER-REGISTRY-CAPTURE` — `jobs_factories.rs:426-435` captures `ctx.get::<LiveAgentRegistry>("agents")` once at plugin apply; `required_services` is empty and `JobsService::start` uses the captured option at lines 228-235. Oracle `packages/jobs/jobs-local/src/index.ts:376-386` lazily resolves the agents service on each start.
3. `BASH-SCHEMA-RESIDUAL-MISMATCH` — oracle copy/projection improved and runtime confirms exact timeout/background descriptions, but `sandbox_factories.rs:849-904` still declares foreground `exitCode` as number-or-null instead of oracle integer-or-null; lines 2169-2199 validate the pre-projection closed schema containing `additionalProperties:false` while the oracle parameter root is implicitly open (`packages/core/tools/src/schema.ts:445-459`, test lines 2847-2850).
4. `BASH-BG-ACK-TEXT` — `sandbox_factories.rs:1082-1091` returns `[running in background job <id>]`; oracle `packages/shell/tool-bash/src/index.ts:514-520` returns exactly `started background job <id>`.
5. `BASH-CWD-PROJECTION` — candidate lines 1984-1990 use immutable agent header cwd/workspace fallback; oracle lines 534-535 calls `workingDirectory.ensure` before workdir resolution.
6. `BASH-ENV-BUILTINS` — candidate lines 1991-1998 hard-code `profile: None` and `node_executable: None`; oracle shell env materializes those facts.
7. `BASH-SPILL-LOSS` — `bash-sandbox` collected output has no spill path; candidate normalization/background source hard-code spill paths `None`, losing durable complete-output paths.
8. `JOBS-OUTPUT-CONCURRENCY` — `jobs_factories.rs:637-659` marks consuming `job_output` concurrency-safe; oracle only marks `job_list` safe (`packages/jobs/tool-jobs/src/index.ts:549-569`).
9. `JOBS-WAITER-LEAK` — `execute.rs:194-224` returns early on user steering and drops the pinned registry wait; cleanup is inside that dropped future at `registry.rs:837-875`. Oracle uses `AbortSignal.any` so cancellation reaches the wait itself.
10. `JOBS-ERROR-IDENTITY` — `jobs_factories.rs:352-400` stringifies coded registry errors and maps every non-`Requested` kill outcome to `AlreadyFinished`.
11. `JOBS-COMPLETION-BUSY-CLASSIFICATION` — completion delivery infers idle solely from empty `next_turn`/`next_step` inboxes at `jobs_factories.rs:821-876`; oracle checks live `owner.status === 'idle'`.
12. `PROC-KILL-ESCALATION` — `subprocess-local/src/local.rs:174-188` immediately SIGKILLs the process group. Oracle `packages/subprocess/subprocess-local/src/spawn.ts:360-375` sends SIGTERM, waits for grace, then escalates to SIGKILL.

## Fixed or positive rows

- Desktop controlled profile still advertises all required bash/jobs tools with exact schema copy (fresh runtime).
- Job tool parameter/output schemas and renderers in `rust/crates/jobs/tool-jobs/src/units/u037b/schema.rs:55-183` are mechanically aligned for the inspected surface.
- Unix process-group creation/signaling exists (`local.rs:44-45`, `174-188`), so the fleet45 process-group escape remains fixed, though the SIGTERM-grace successor defect remains.
- Bash foreground timeout promotion remains present (`static-analysis.json` positive rows), and outcome detail still includes exit/signal information.

## Fleet45/fleet57 overlap

`fleet45-overlap-classification.json` records fleet45 mapping after exact-candidate re-inspection: 9 residual, 2 fixed-with-residual-successor, 3 fixed, 0 new, 0 stale. `BASH-SCHEMA-BACKGROUND` is still residual but narrowed: timeout/background copy and advertised projection are fixed; exitCode type and executor openness remain wrong.

## Artifact index

- `result.json` — final machine-readable lane outcome
- `matrix.json` — pass/fail/partial matrix
- `defects.json` — counted defects with oracle/candidate refs and reproduction notes
- `static-analysis.json`, `schema-comparison.json` — exact mechanical comparisons
- `candidate-excerpts.txt`, `oracle-excerpts.txt` — line-numbered exact source evidence
- `binary-verification.json`, `build-manifest-copy.json` — freshness evidence
- `runtime-probe-run.json`, `headless-analysis.json`, `desktop-lifecycle-analysis.json`, `desktop-lifecycle-result.json`, logs/session excerpts — runtime evidence
- `exact-commands.txt` — commands and invocation shapes

## Cleanup / scope

No binaries, node_modules, target directories, payload caches, or extraction trees were copied into artifacts. Runtime used temporary isolated homes/workspaces under `/tmp`; the probe scripts remove them on normal completion. No product source files were modified.
