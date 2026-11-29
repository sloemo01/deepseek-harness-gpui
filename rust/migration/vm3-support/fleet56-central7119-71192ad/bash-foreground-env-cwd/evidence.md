# fleet56 validation evidence — bash foreground env/cwd

Lane: `bash-foreground-env-cwd`

Candidate commit: `71192adb8480ad4c6102f808a241edc620829e61` (`Align standalone system prompt and Plugins action presentation`, committed `2026-11-29T04:54:52-08:00`).

Immediate prior baseline: fleet55 candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`.

TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; the oracle files used here are clean at that commit.

The mutable Rust parent checkout was not used as evidence. Exact Rust blobs were read with `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` and copied only as small line-numbered excerpts under `source-rust-71192ad/`.

## Verdict

Static verdict: **FAIL**. All five foreground-bash lane defects remain **residual** at exact candidate `71192adb`.

This is not a blind copy of fleet55: the lane re-read exact candidate blobs, extracted current line-numbered source, compared them mechanically with the immediate fleet55 commit and older fleet44/45/54 commits, rechecked the TypeScript oracle lines, and enumerated the 32 files changed from fleet55 to this candidate. Every lane-relevant production/composition blob is byte-identical between fleet55 and `71192adb`; the changed files are outside this lane (`fleet55-to-candidate-changed-files.txt`). The post-fleet55 work named in the fleet instructions (live Models/profile settings/GPUI baseline/Ask bubbles/Think rows/Web shortcuts/model accounting/Plugins artwork/preset persistence/transcript actions/system prompt presentation) does not intersect the production foreground bash path.

The decisive mechanical facts remain true (`static-analysis.json`):

- `workingDirectory`/`working_directory` does not occur in `sandbox_factories.rs`.
- `ExecutionFacts` is constructed with `profile: None` and `node_executable: None`.
- bash normalization hard-codes `stdout_spill: None` and `stderr_spill: None`.
- the timeout schema always says the executor "kills the command on expiry" even though promotion defaults on.
- null `exitCode` rendering uses `unwrap_or_default()` after an `as_i64` check.
- the output schema uses `number|null` for `exitCode` rather than oracle `integer|null`.

## Pass/fail matrix

| row | surface | result | classification | defect |
|---|---|---|---|---|
| `FG-CWD-01` | cwd fallback/current projection/ensure | **fail-static** | residual | BASH-CWD-PROJECTION |
| `FG-CWD-02` | relative workdir join mechanics for fixed cwd | pass-static | unchanged pass | — |
| `FG-ENV-01` | `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID` | pass-static-with-residuals | partial pass | — |
| `FG-ENV-02` | profile/install/Node managed facts | **fail-static** | residual | BASH-ENV-BUILTINS |
| `FG-SPILL-01` | bounded tail truncation mechanics | pass-static-with-residuals | partial pass | — |
| `FG-SPILL-02` | complete-output spill path/file | **fail-static** | residual | BASH-SPILL-LOSS |
| `FG-TEXT-01` | ordinary stdout/stderr/no-output/marker order | pass-static-with-residuals | unchanged pass except null edge | — |
| `FG-TEXT-02` | timeout/background/output schema oracle text | **fail-static** | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| `FG-TEXT-03` | null exitCode oracle text | **fail-static** | residual | BASH-NULL-EXIT-TEXT |
| `FG-PROMOTE-01` | timeout promotion control flow | pass-static-with-residuals | unchanged pass with schema/text residuals | — |
| `FG-RUNTIME-01` | foreground bash end-to-end runtime probe | inconclusive-auth-before-tool-then-lock-blocked | runtime not reached; static defects remain decisive | — |

Machine-readable copy: `matrix.json`.

## Defect evidence

### BASH-CWD-PROJECTION — critical / residual

**Surface:** foreground bash cwd fallback/current projection/ensure.

**Oracle expectation:** bash injects `workingDirectory`, awaits `workingDirectory.ensure(agent,signal)` before resolving workdir, and resolves relative workdir against the committed current projection; ensure validates existence and recovers/commits the original directory when the current one disappears.

**Candidate actual:** the native production bash factory requires only `tools`/`shell`/`systemPrompt`/`shellEnv`/`sandboxPolicy`, never references `workingDirectory` or `working_directory`, derives `session_cwd` from `agent.header().cwd` or `policy.workspace_root`, and directly joins relative input. `agent.header()` is explicitly the immutable session header snapshot. The working-directory row exists only as a legacy admission/service and is not consumed by this execution path.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:36`; `packages/shell/tool-bash/src/index.ts:176-183`; `packages/shell/tool-bash/src/index.ts:534-535`; `packages/session/working-directory/src/index.ts:156-189`.

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-704`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1349-1362`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1970-1976`; `rust/crates/core/agent/src/live.rs:468-471`; `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:718-721`; `rust/crates/bundle/base/oracle/cordis.patch.yml:170-174`.

**Reproduction:** create a session in `/tmp/a`, use the Host working-directory operation to move it to `/tmp/b` (durable `working-directory/change`), then run bash `pwd` with no workdir. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Delete the current directory: oracle ensure validates/recovers before spawn; candidate never runs that validation.

**fleet45 overlap:** residual — same integration omission as fleet45/fleet53/fleet54/fleet55; exact candidate blobs and line numbers rechecked.

### BASH-ENV-BUILTINS — major / residual

**Surface:** foreground bash managed environment facts.

**Oracle expectation:** `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable are supplied, then valid contributor overlays are applied.

**Candidate actual:** Rust shell-env can represent all facts and the launcher supplies a profile-context provider, but bash execution constructs `ExecutionFacts` with only `session_id` and hard-codes `profile` and `node_executable` to `None`. Home/shell/session facts are present; profile/install/Node facts are absent.

**Oracle refs:** `packages/shell/shell-env/src/index.ts:164-200`; `packages/shell/tool-bash/src/index.ts:536`.

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1977-1984`; `rust/crates/shell/shell-env/src/units/u114a/mod.rs:141-151`; `rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`; `rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-42`; `rust/apps/dsh/src/runtime_boot.rs:518-551`.

**Reproduction:** in a launched profile run bash `env | grep '^DSH_' | sort`. Oracle includes `DSH_PROFILE`, `DSH_PROFILE_DIR`, `DSH_INSTALL_DIR` and normally `DSH_NODE_EXECUTABLE`; candidate omits them while retaining `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID`.

**fleet45 overlap:** residual — candidate still passes `profile: None` and `node_executable: None`.

### BASH-SPILL-LOSS — critical / residual

**Surface:** foreground bash truncation complete-output spill.

**Oracle expectation:** bash-local requests collect mode with `spill.maxBytes` for both streams; truncation keeps the bounded in-memory tail and reports a complete-stream `spillPath` when available.

**Candidate actual:** production mounts `SandboxBashExecutor`. Its `CollectedOutput` and integrated `OutputRead` have no spill path, final collection emits only text/truncated, `NormalizedShellResult::from_bash` hard-codes `stdout_spill`/`stderr_spill` to `None`, and job output projection hard-codes `spill_path: None`. The generic renderer can print a spill path and pwsh can carry one, but bash never supplies one. The newer bash-local collector implements spill, yet is not the production executor mounted by the base/native rows.

**Oracle refs:** `packages/subprocess/subprocess/src/types.ts:21-29`; `packages/subprocess/subprocess/src/types.ts:38-52`; `packages/subprocess/subprocess/src/types.ts:123-132`; `packages/shell/bash-local/src/index.ts:37-63`; `packages/shell/bash-local/src/index.ts:100-106`; `packages/shell/bash-local/src/index.ts:157-166`; `packages/shell/bash-local/src/index.ts:370-382`; `packages/shell/tool-bash/src/render.ts:11-15`.

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:940-968`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1003-1066`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1428-1443`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-681`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:1295-1299`; `rust/crates/subprocess/subprocess/src/execution.rs:60-65`; `rust/crates/subprocess/subprocess/src/execution.rs:73-106`; `rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`; `rust/crates/shell/bash-local/src/units/u110b/process.rs:123-136`.

**Reproduction:** run foreground bash producing more than `maxOutputBytes` (default 64,000; a 2,048-byte config override also demonstrates it) on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` with a complete spill file; candidate renders `[output truncated; full output: (unavailable)]` and no complete stream is recoverable.

**fleet45 overlap:** residual — spill-capable bash-local remains disconnected from production; production sandbox/subprocess blobs are byte-identical to fleet55/fleet54/fleet45.

### BASH-TIMEOUT-SCHEMA-TEXT — major / residual

**Surface:** bash timeout/run_in_background/output schema oracle text.

**Oracle expectation:** with `promoteOnTimeout` true (default) and jobs composed, `timeoutMs` says expiry moves the command to a background job instead of being killed; the schema advertises `run_in_background` according to composition/registration; `exitCode` is `integer|null`.

**Candidate actual:** the schema always says the executor "kills the command on expiry" even though `promote_on_timeout` defaults true and the implementation contains the job promotion path. `run_in_background` schema text remains non-oracle and is statically present rather than following job-backed/foreground-only registration. `exitCode` is still `number|null` rather than `integer|null`.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:426-435`; `packages/shell/tool-bash/src/index.ts:449-520`; `packages/shell/tool-bash/src/index.ts:558-601`.

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:770-860`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1364-1399`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1985-2094`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2222-2285`.

**Reproduction:** inspect the bash tool schema in the default jobs composition. The model is told timeout kills the command; execution instead starts/waits on a job and returns promoted when the wait expires.

**fleet45 overlap:** residual with narrowed subitem — disabled-background error text remains corrected, but schema/oracle text mismatches remain.

### BASH-NULL-EXIT-TEXT — major / residual

**Surface:** foreground bash oracle text for null exitCode.

**Oracle expectation:** null exitCode interpolates literally as `[exit code: null]`; preparation timeout is production-reachable in the job-backed path and returns exitCode null/signal null/timedOut true.

**Candidate actual:** the candidate checks `as_i64() != Some(0)`, then renders `unwrap_or_default()`, so null becomes `[exit code: 0]`, falsely reporting success for a process that never exited.

**Oracle refs:** `packages/shell/tool-bash/src/render.ts:52-61`; `packages/shell/tool-bash/src/index.ts:365-381`; `packages/shell/tool-bash/tests/tools.spec.ts:971`; `packages/shell/tool-bash/tests/background.spec.ts:395`.

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1068-1178`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1746-1770`.

**Reproduction:** pure input `{kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100,stdout/stderr empty}`: oracle emits `[timed out after 100ms]` then `[exit code: null]`; candidate emits `[timed out after 100ms]` then `[exit code: 0]`. See `null-exit-oracle-diff.txt`.

**fleet45 overlap:** residual — first reported as new in fleet44, residual in fleet45/fleet53/fleet54/fleet55, still unchanged at `71192adb`.

## Mechanical fleet55-to-candidate check

`fleet55-to-candidate-blob-comparison.json` records blob ids for the decisive production files. `all_lane_relevant_blobs_same` is `true`. Examples:

- `sandbox_factories.rs`: fleet55 blob `98fbe2b386c7f07d91a2304f1412169eece7fb67` == candidate blob `98fbe2b386c7f07d91a2304f1412169eece7fb67`
- `bash-sandbox/mod.rs`: fleet55/candidate blob `3013c19091f31813a1620cd5adbafcd7ce2a05bf`
- `subprocess/execution.rs`: fleet55/candidate blob `0de1b81fc0d149f95475b6ee697b7fdb60690d6e`
- `bash-local/process.rs`: fleet55/candidate blob `efed69f0401413d35a07bc3a8023b1f0d74317ee`
- `shell-env/mod.rs`: fleet55/candidate blob `ff064260f661047cf9bdf09afa6aa74b3c1cfef4`
- `runtime_boot.rs`: fleet55/candidate blob `995b657a8d24508ffb92331f8f4bd1e4a9d8caca`

The 32 changed files in `fleet55-to-candidate-changed-files.txt` are GPUI/Web/client/model/plugin-manager/agent-loop/official-bundle files plus `Cargo.lock`; none is the bash tool factory, bash executor, subprocess execution, shell-env collector, working-directory inventory, base bash composition row, or launcher profile-context seam used by this lane.

## Runtime method and observations

`runtime_probe.py` verifies `/Users/devin/dsh-fleet56-runtime/dsh` against `/Users/devin/dsh-fleet56-runtime/build-manifest.json` before launch, uses only the manifest binary, atomically acquires `/tmp/dsh56-runtime-lock` with `mkdir`, runs in an isolated temporary `DSH_HOME`/workspace under `/tmp/dsh56-bash-foreground-env-cwd-runtime`, sets `DSH_RUNTIME_DIR=/Users/devin/dsh-central-baea`, asks the model to run one exact bash command, and parses NDJSON `tool_call`/`tool_result` events. No secret value is written.

Freshness evidence:

- manifest candidate commit: `71192adb8480ad4c6102f808a241edc620829e61` — matched
- manifest `built_at`: `2026-11-29T13:05:31.842708+00:00`
- binary mtime: `2026-11-29T13:05:31.650681Z`
- binary size: `60550000` — matched
- binary sha256: `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649` — matched
- first verification: `2026-11-29T13:06:20.548201Z`
- first launch: `2026-11-29T13:06:20.549527Z`, pid `71157`
- first process exit: `2026-11-29T13:06:22.849319Z`, return code `1`
- screenshot time: not applicable (headless CLI probe; no GUI driven)

The first attempt acquired the runtime lock immediately and launched the correct binary, but the org `DEEPSEEK_API_KEY` was rejected by the remote service with HTTP 401 before any tool call. NDJSON therefore contains no bash call and no environmental measurements (`runtime-logs/runtime-result.json`, `runtime-logs/headless.stdout.ndjson`, `runtime-logs/headless.stderr.log`). This is a harness-lane credential limitation, not counted as a product defect.

A second attempt was prepared with the native `nvidia-nim` default-model patch (`runtime-logs/nvidia-retry-patch-not-launched.yml`) and `NVIDIA_NIM_API_KEY` supplied only to the child environment. It started at approximately `2026-11-29T13:07:56Z`, never acquired the serialized runtime lock because other fleet lanes held it (`workspace-relaunch-autoselect-rpc`, then `right-sidebar-panels-residual`), and was terminated at approximately `2026-11-29T13:10:05Z` before launching any product process. It did not overwrite the first runtime result. No foreign lock was stolen or removed. The lane temp tree is absent/clean.

Runtime conclusion: no end-to-end runtime measurement was obtained. This does not weaken the decisive exact-source static evidence: the lane-relevant implementation is byte-identical to the immediate baseline and the mechanical mismatch predicates remain true.

## Artifact map

- `defects.json` — machine-readable defect records and classifications
- `matrix.json` — lane pass/fail matrix
- `static-analysis.json` — mechanical exact-source facts and fleet44/45/54 blob continuity
- `fleet55-to-candidate-blob-comparison.json` — immediate-baseline blob identity check
- `fleet55-to-candidate-changed-files.txt` — complete changed-file list between fleet55 and candidate
- `static-extract.stdout.json` / `static-extract.stderr.log` — extraction result and diagnostics
- `static-diff-check.txt` — older fleet blob continuity and focused diff output
- `null-exit-oracle-diff.txt` — oracle-vs-candidate null-exit branch comparison
- `source-rust-71192ad/` — small exact-candidate excerpts
- `source-oracle/` — small TypeScript oracle excerpts
- `key-rust-excerpts-combined.txt` — combined quick-review excerpt bundle
- `build-manifest.json` and `runtime-logs/binary-verification.json` — binary freshness evidence
- `runtime-logs/runtime-attempts.json` — exact runtime attempt chronology
- `runtime-logs/` — runtime driver inputs/logs/NDJSON/event projection
- `commands.log` — exact command/constraint record
- `timestamps.txt` — extraction/launch timing evidence
