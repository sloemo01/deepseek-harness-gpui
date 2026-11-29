# fleet53 validation evidence — bash foreground env/cwd

Lane: `bash-foreground-env-cwd`

Candidate commit: `6839679c8d6163bd9a392e397c242a1b385b661f` (`Assemble the Standard prompt in its preset scope`, 2026-11-29 02:48:41 -0800)

TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

Mutable Rust parent checkout was not used as evidence. Exact Rust blobs were read with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` and copied only as small excerpts under `source-rust-6839679/`.

## Verdict

Static verdict: **FAIL**. All five fleet45-relevant lane defects remain residual at exact candidate 6839679c. Central remediation changed nearby validation/registration/presentation code, but did not connect the production foreground bash path to working-directory ensure/projection, managed environment facts, or durable output spills, and did not correct timeout/null-exit model-facing text.

Runtime verdict: **inconclusive end-to-end**. The exact fresh binary launched twice under the serialized lock. The first invocation using `--permission-mode workspace-write` exited before a model turn because the candidate headless composition lacked `permissionPresets` (preserved as `runtime-result-permission-mode-failure.json`). The corrected invocation without that option created session `session-af88adb3-f881-43bb-a30a-dbacd552eddb` and reached the model request path, but the provider returned AUTH/401 (`api key ...U3bO invalid`) before any tool call. Therefore runtime neither confirms nor refutes foreground bash cwd/env/spill behavior; the exact-source static evidence remains decisive.

## Binary and worktree freshness

- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`, copied to `build-manifest.json`
- Manifest `candidate_commit`: `6839679c8d6163bd9a392e397c242a1b385b661f`
- Manifest `built_at`: `2026-11-29T10:56:56.692688+00:00`
- `/Users/devin/dsh-fleet53-runtime/dsh`: sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59119360
- `/Users/devin/dsh-fleet53-runtime/dsh-gpui`: sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59335328
- Runtime source checkout `/Users/devin/dsh-central-baea` was separately reported by the manifest as the exact candidate commit.

## Pass/fail matrix

| row | surface | status | classification | defect |
|---|---:|---|---|---|
| `FG-CWD-01` | cwd fallback/current projection/ensure | **fail-static** | residual | BASH-CWD-PROJECTION |
| `FG-CWD-02` | relative workdir join mechanics for fixed cwd | **pass-static** | unchanged pass | — |
| `FG-ENV-01` | DSH_HOME/DSH_SHELL/DSH_SESSION_ID | **pass-static-with-residuals** | partial pass | — |
| `FG-ENV-02` | profile/install/Node managed facts | **fail-static** | residual | BASH-ENV-BUILTINS |
| `FG-SPILL-01` | bounded tail truncation mechanics | **pass-static-with-residuals** | partial pass | — |
| `FG-SPILL-02` | complete-output spill path/file | **fail-static** | residual | BASH-SPILL-LOSS |
| `FG-TEXT-01` | ordinary stdout/stderr/no-output/marker order | **pass-static-with-residuals** | unchanged pass except null edge | — |
| `FG-TEXT-02` | timeout/background/output schema oracle text | **fail-static** | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| `FG-TEXT-03` | null exitCode oracle text | **fail-static** | residual | BASH-NULL-EXIT-TEXT |
| `FG-PROMOTE-01` | timeout promotion control flow | **pass-static-with-residuals** | unchanged pass with schema/text residuals | — |

## Defect evidence

### BASH-CWD-PROJECTION — critical / residual

**Surface:** foreground bash cwd fallback/current projection/ensure

**Oracle expectation:** bash injects workingDirectory, awaits workingDirectory.ensure(agent,signal) before resolving workdir, and resolves relative workdir against the committed current projection; ensure validates existence and recovers/commits the original directory when the current one disappears.

**Candidate actual:** the native production bash factory requires only tools/shell/systemPrompt/shellEnv/sandboxPolicy, never references workingDirectory, derives a immutable session_cwd from agent.header().cwd or policy.workspace_root, and directly joins relative input. The working-directory row exists only as a legacy service and is not consumed by this execution path.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:36`; `packages/shell/tool-bash/src/index.ts:176-183`; `packages/shell/tool-bash/src/index.ts:534-535`; `packages/session/working-directory/src/index.ts:155-189`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-703`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1349-1361`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1970-1976`; `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:718-721`; `rust/crates/bundle/base/oracle/cordis.patch.yml:170-171`

**Reproduction:** create a session in /tmp/a, use the Host working-directory operation to move it to /tmp/b (durable working-directory/change), then run bash pwd with no workdir. Oracle prints /tmp/b; candidate remains anchored at /tmp/a. Delete the current directory: oracle ensure validates/recovers before spawn; candidate never runs that validation.

**fleet45 overlap:** residual: same integration omission as fleet45; not a copied conclusion — exact candidate blobs and lines rechecked

### BASH-ENV-BUILTINS — major / residual

**Surface:** foreground bash managed environment facts

**Oracle expectation:** DSH_HOME, DSH_SHELL=1, DSH_SESSION_ID, profile name/dir/install-dir facts, and the Node executable fact when applicable are supplied, then valid contributor overlays are applied.

**Candidate actual:** Rust shell-env can represent all facts and the launcher supplies profileContext, but bash execution constructs ExecutionFacts with only session_id and hard-codes profile and node_executable to None. Home/shell/session facts are present; profile/install/Node facts are absent.

**Oracle refs:** `packages/shell/shell-env/src/index.ts:164-181`; `packages/shell/shell-env/src/index.ts:183-200`; `packages/shell/tool-bash/src/index.ts:536`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1977-1984`; `rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`; `rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-42`; `rust/apps/dsh/src/runtime_boot.rs:490-510`

**Reproduction:** in a launched profile run bash: env | grep '^DSH_' | sort. Oracle includes DSH_PROFILE, DSH_PROFILE_DIR, DSH_INSTALL_DIR and normally DSH_NODE_EXECUTABLE; candidate omits them while retaining DSH_HOME/DSH_SHELL/DSH_SESSION_ID.

**fleet45 overlap:** residual: candidate still passes profile: None and node_executable: None

### BASH-SPILL-LOSS — critical / residual

**Surface:** foreground bash truncation complete-output spill

**Oracle expectation:** bash-local requests collect mode with spill.maxBytes for both streams; truncation keeps the bounded in-memory tail and reports a complete-stream spillPath when available.

**Candidate actual:** production mounts SandboxBashExecutor. Its CollectedOutput and integrated OutputRead have no spill path, final collection emits only text/truncated, and NormalizedShellResult::from_bash hard-codes stdout_spill/stderr_spill to None. The generic renderer can print a spill path and pwsh can carry one, but bash never supplies one. The newer bash-local collector implements spill, yet is not the production executor mounted by the base/native rows.

**Oracle refs:** `packages/subprocess/subprocess/src/types.ts:21-29`; `packages/subprocess/subprocess/src/types.ts:38-52`; `packages/subprocess/subprocess/src/types.ts:123-132`; `packages/shell/bash-local/src/index.ts:100-106`; `packages/shell/bash-local/src/index.ts:157-166`; `packages/shell/bash-local/src/index.ts:370-382`; `packages/shell/tool-bash/src/render.ts:11-15`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:920-968`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1003-1066`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:644-681`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:1295-1299`; `rust/crates/subprocess/subprocess/src/execution.rs:60-65`; `rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`

**Reproduction:** run foreground bash producing more than maxOutputBytes (default 64,000; a 2,048-byte config override also demonstrates it) on stdout or stderr. Oracle renders [output truncated; full output: <path>] with a complete spill file; candidate renders [output truncated; full output: (unavailable)] and no complete stream is recoverable.

**fleet45 overlap:** residual: the spill-capable bash-local implementation remains disconnected from production; the production sandbox executor blob is byte-identical to fleet45

### BASH-TIMEOUT-SCHEMA-TEXT — major / residual

**Surface:** bash timeout/run_in_background/output schema oracle text

**Oracle expectation:** with promoteOnTimeout true (default) and jobs composed, timeoutMs says expiry moves the command to a background job instead of being killed; the schema advertises run_in_background according to composition/registration; exitCode is integer|null.

**Candidate actual:** the schema always says the executor "kills the command on expiry" even though promote_on_timeout defaults true and the implementation contains the job promotion path. run_in_background schema text remains non-oracle and is statically present rather than following job-backed/foreground-only registration. exitCode is still number|null rather than integer|null.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:47-54`; `packages/shell/tool-bash/src/index.ts:303-305`; `packages/shell/tool-bash/src/index.ts:426-435`; `packages/shell/tool-bash/src/index.ts:449-520`; `packages/shell/tool-bash/src/index.ts:558-567`; `packages/shell/tool-bash/src/index.ts:583-601`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:779-849`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1364-1395`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2037-2073`

**Reproduction:** inspect the bash tool schema in the default jobs composition. The model is told timeout kills the command; execution instead starts/waits on a job and returns promoted when the wait expires.

**fleet45 overlap:** residual with a narrowed subitem: the disabled-background error text was corrected at 6839679c, but schema/oracle text mismatches remain

### BASH-NULL-EXIT-TEXT — major / residual

**Surface:** foreground bash oracle text for null exitCode

**Oracle expectation:** null exitCode interpolates literally as [exit code: null]; preparation timeout is production-reachable in the job-backed path and returns exitCode null/signal null/timedOut true.

**Candidate actual:** the candidate checks as_i64() != Some(0), then renders unwrap_or_default(), so null becomes [exit code: 0], falsely reporting success for a process that never exited.

**Oracle refs:** `packages/shell/tool-bash/src/render.ts:53-60`; `packages/shell/tool-bash/src/index.ts:365-381`; `packages/shell/tool-bash/tests/tools.spec.ts:971; packages/shell/tool-bash/tests/background.spec.ts:395`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1148-1169`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1746-1770`

**Reproduction:** pure input {kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100,stdout/stderr empty}: oracle emits [timed out after 100ms] then [exit code: null]; candidate emits [timed out after 100ms] then [exit code: 0]. See null-exit-oracle-diff.txt.

**fleet45 overlap:** residual: first reported as new in fleet44, residual in fleet45, still unchanged at 6839679c

## Mechanical static checks

`static-analysis.json` records exact booleans for the decisive integration checks. All decisive mismatch predicates are true: production bash lacks `workingDirectory`; cwd derives only from agent header/workspace; env facts hard-code `profile: None` and `node_executable: None`; production bash stream shapes lack spill paths; normalization hard-codes both spill fields to `None`; timeout schema says kill; null exit rendering unwraps to zero.

`static-diff-check.txt` records fleet45 (`94dca891`) blob continuity and the focused fleet45→candidate diff for `sandbox_factories.rs`. The production bash sandbox blob is byte-identical. The factory blob changed only in nearby ways (notably scoped registration, JS whitespace validation, and the disabled-background message); none closes this lane’s defects.

`null-exit-oracle-diff.txt` is a behavior-preserving pure comparison of the exact conditional branches. It is not a production execution claim; it isolates text generation for identical input `{kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100}`.

## Runtime method

`runtime_probe.py` uses only `/Users/devin/dsh-fleet53-runtime/dsh`, verifies size/hash/commit against the manifest before launch, atomically acquires `/tmp/dsh53-runtime-lock`, runs in an isolated temporary `DSH_HOME`/workspace under `/tmp/dsh53-bash-foreground-env-cwd-runtime`, sets `DSH_RUNTIME_DIR=/Users/devin/dsh-central-baea`, asks the model to run a short exact bash command, parses NDJSON `tool_call` payloads for pwd and `DSH_*` variables, and checks whether the truncation notice carries `(unavailable)`. No API key or secret value is written; the key exists only in the child process environment.

Because this fleet serializes 40 lanes behind one lock, runtime acquisition may be delayed or blocked. Static evidence above remains decisive independent of runtime reachability.

### Runtime observations

- First launch: 2026-11-29T11:12:34.358506Z, finished 2026-11-29T11:12:37.377632Z, exit 1. NDJSON contained one error: `headless --permission-mode requires the permissionPresets service`. This is recorded as a composition/runtime bootstrap observation, not counted as a lane defect because it is outside foreground-bash oracle semantics and the corrected invocation could proceed without the option.
- Second launch: 2026-11-29T11:15:47.784676Z, finished 2026-11-29T11:15:49.325349Z, exit 1. NDJSON events: session, four status events, final AUTH error. `tool_call_count=0`, `bash_call_count=0`, `tool_result_count=0`. No foreground bash process ran, so no runtime pwd/env/spill/truncation facts were collected.
- The launch cwd was `/tmp/dsh53-bash-foreground-env-cwd-runtime/work`; the session event projected `/private/tmp/dsh53-bash-foreground-env-cwd-runtime/work` (macOS `/tmp` symlink canonicalization). This is only session-header evidence, not bash cwd evidence.
- Runtime stderr includes `permission: the mounted bash executor does not confine (no sandboxMode)` and several legacy bridge warnings; these are cross-lane integration observations, not needed for this lane’s five decisive static residuals.
- The probe never wrote the API key. Logs contain only the provider-masked suffix. Temporary runtime state `/tmp/dsh53-bash-foreground-env-cwd-runtime` was removed and the lane did not retain the lock after process exit.


## Artifact map

- `defects.json` — machine-readable defect records and classifications
- `matrix.json` — lane pass/fail matrix
- `static-analysis.json` — mechanical source facts
- `static-extract.stdout.json` / `static-extract.stderr.log` — extraction result and diagnostics
- `static-diff-check.txt` — blob identity and fleet45→candidate focused diff summary
- `null-exit-oracle-diff.txt` — oracle-vs-candidate null-exit branch comparison
- `source-rust-6839679/` — small exact-candidate excerpts with blob hashes
- `source-oracle/` — small TypeScript oracle excerpts
- `binary-verification.txt` / `binary-verification.json` — binary freshness evidence
- `runtime-logs/` — runtime driver logs/result when available
- `commands.log` — exact commands and constraints
- `timestamps.txt` — extraction/launch/screenshot timing evidence
