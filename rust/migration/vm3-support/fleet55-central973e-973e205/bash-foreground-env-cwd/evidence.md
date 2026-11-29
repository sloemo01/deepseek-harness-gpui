# fleet55 validation evidence — bash foreground env/cwd

Lane: `bash-foreground-env-cwd`

Candidate commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`Render answered Ask questions in a separate native reply bubble`, 2026-11-29 04:09:52 -0800)

TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

The mutable Rust parent checkout was not used as evidence. Exact Rust blobs were read with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` and copied only as small line-numbered excerpts under `source-rust-973e205/`.

## Verdict

Static verdict: **FAIL**. All five foreground-bash lane defects remain residual at exact candidate 973e2052. This is not a copied fleet54 conclusion: the lane re-read exact candidate blobs and oracle lines, compared fleet54→candidate blob hashes mechanically, and checked the post-fleet54 runtime-boot changes. The decisive production file `sandbox_factories.rs` is byte-identical to fleet54; `bash-sandbox`, subprocess execution, bash-local process collection, shell-env, inventory, base composition, base patch rows, and profile-context type blobs are also byte-identical. `runtime_boot.rs` changed only for composed layer/provider-settings support; the profile-context provider remains present but nothing passes those facts into shell `ExecutionFacts` or connects `workingDirectory` to bash.

The post-fleet54 product changes named in the fleet instructions (desktop permission presets, browser models/plugin controls/shortcut dialog/settings/theme surfaces, event-broker user questions, Plugins bundle eligibility, and Ask reply bubbles) do not intersect this lane's production bash path. They are not treated as evidence either way for this lane.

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
| `FG-RUNTIME-01` | foreground bash end-to-end runtime probe | blocked-runtime-lock-before-launch | runtime does not weaken static verdict | — |

## Defect evidence

### BASH-CWD-PROJECTION — critical / residual

**Surface:** foreground bash cwd fallback/current projection/ensure

**Oracle expectation:** bash injects `workingDirectory`, awaits `workingDirectory.ensure(agent,signal)` before resolving workdir, and resolves relative workdir against the committed current projection; ensure validates existence and recovers/commits the original directory when the current one disappears.

**Candidate actual:** the native production bash factory requires only `tools`/`shell`/`systemPrompt`/`shellEnv`/`sandboxPolicy`, never references `workingDirectory` or `working_directory`, derives `session_cwd` from `agent.header().cwd` or `policy.workspace_root`, and directly joins relative input. `agent.header()` is explicitly the immutable session header snapshot. The working-directory row exists only as a legacy admission/service and is not consumed by this execution path.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:36`; `packages/shell/tool-bash/src/index.ts:176-183`; `packages/shell/tool-bash/src/index.ts:534-535`; `packages/session/working-directory/src/index.ts:156-189`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-704`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1349-1362`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1970-1976`; `rust/crates/core/agent/src/live.rs:468-471`; `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:718-721`; `rust/crates/bundle/base/oracle/cordis.patch.yml:170-174`

**Reproduction:** create a session in `/tmp/a`, use the Host working-directory operation to move it to `/tmp/b` (durable `working-directory/change`), then run bash `pwd` with no workdir. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Delete the current directory: oracle ensure validates/recovers before spawn; candidate never runs that validation.

**fleet45 overlap:** residual — same integration omission as fleet45/fleet53/fleet54; exact candidate blobs and line numbers rechecked.

### BASH-ENV-BUILTINS — major / residual

**Surface:** foreground bash managed environment facts

**Oracle expectation:** `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable are supplied, then valid contributor overlays are applied.

**Candidate actual:** Rust shell-env can represent all facts and the launcher supplies a profile-context provider, but bash execution constructs `ExecutionFacts` with only `session_id` and hard-codes `profile` and `node_executable` to `None`. Home/shell/session facts are present; profile/install/Node facts are absent.

**Oracle refs:** `packages/shell/shell-env/src/index.ts:164-200`; `packages/shell/tool-bash/src/index.ts:536`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1977-1984`; `rust/crates/shell/shell-env/src/units/u114a/mod.rs:141-151`; `rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`; `rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-42`; `rust/apps/dsh/src/runtime_boot.rs:518-551`

**Reproduction:** in a launched profile run bash `env | grep '^DSH_' | sort`. Oracle includes `DSH_PROFILE`, `DSH_PROFILE_DIR`, `DSH_INSTALL_DIR` and normally `DSH_NODE_EXECUTABLE`; candidate omits them while retaining `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID`.

**fleet45 overlap:** residual — candidate still passes `profile: None` and `node_executable: None`.

### BASH-SPILL-LOSS — critical / residual

**Surface:** foreground bash truncation complete-output spill

**Oracle expectation:** bash-local requests collect mode with `spill.maxBytes` for both streams; truncation keeps the bounded in-memory tail and reports a complete-stream `spillPath` when available.

**Candidate actual:** production mounts `SandboxBashExecutor`. Its `CollectedOutput` and integrated `OutputRead` have no spill path, final collection emits only text/truncated, `NormalizedShellResult::from_bash` hard-codes `stdout_spill`/`stderr_spill` to `None`, and job output projection hard-codes `spill_path: None`. The generic renderer can print a spill path and pwsh can carry one, but bash never supplies one. The newer bash-local collector implements spill, yet is not the production executor mounted by the base/native rows.

**Oracle refs:** `packages/subprocess/subprocess/src/types.ts:21-29`; `packages/subprocess/subprocess/src/types.ts:38-52`; `packages/subprocess/subprocess/src/types.ts:123-132`; `packages/shell/bash-local/src/index.ts:37-63`; `packages/shell/bash-local/src/index.ts:100-106`; `packages/shell/bash-local/src/index.ts:157-166`; `packages/shell/bash-local/src/index.ts:370-382`; `packages/shell/tool-bash/src/render.ts:11-15`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:940-968`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1003-1066`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1428-1443`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-681`; `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:1295-1299`; `rust/crates/subprocess/subprocess/src/execution.rs:60-65`; `rust/crates/subprocess/subprocess/src/execution.rs:73-106`; `rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`; `rust/crates/shell/bash-local/src/units/u110b/process.rs:123-136`

**Reproduction:** run foreground bash producing more than `maxOutputBytes` (default 64,000; a 2,048-byte config override also demonstrates it) on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` with a complete spill file; candidate renders `[output truncated; full output: (unavailable)]` and no complete stream is recoverable.

**fleet45 overlap:** residual — spill-capable bash-local remains disconnected from production; production sandbox/subprocess blobs are byte-identical to fleet54/fleet45.

### BASH-TIMEOUT-SCHEMA-TEXT — major / residual

**Surface:** bash timeout/run_in_background/output schema oracle text

**Oracle expectation:** with `promoteOnTimeout` true (default) and jobs composed, `timeoutMs` says expiry moves the command to a background job instead of being killed; the schema advertises `run_in_background` according to composition/registration; `exitCode` is `integer|null`.

**Candidate actual:** the schema always says the executor "kills the command on expiry" even though `promote_on_timeout` defaults true and the implementation contains the job promotion path. `run_in_background` schema text remains non-oracle and is statically present rather than following job-backed/foreground-only registration. `exitCode` is still `number|null` rather than `integer|null`.

**Oracle refs:** `packages/shell/tool-bash/src/index.ts:426-435`; `packages/shell/tool-bash/src/index.ts:449-520`; `packages/shell/tool-bash/src/index.ts:558-601`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:770-860`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1364-1399`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1985-2094`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:2222-2285`

**Reproduction:** inspect the bash tool schema in the default jobs composition. The model is told timeout kills the command; execution instead starts/waits on a job and returns promoted when the wait expires.

**fleet45 overlap:** residual with narrowed subitem — disabled-background error text remains corrected, but schema/oracle text mismatches remain.

### BASH-NULL-EXIT-TEXT — major / residual

**Surface:** foreground bash oracle text for null exitCode

**Oracle expectation:** null exitCode interpolates literally as `[exit code: null]`; preparation timeout is production-reachable in the job-backed path and returns exitCode null/signal null/timedOut true.

**Candidate actual:** the candidate checks `as_i64() != Some(0)`, then renders `unwrap_or_default()`, so null becomes `[exit code: 0]`, falsely reporting success for a process that never exited.

**Oracle refs:** `packages/shell/tool-bash/src/render.ts:52-61`; `packages/shell/tool-bash/src/index.ts:365-381`; `packages/shell/tool-bash/tests/tools.spec.ts:971`; `packages/shell/tool-bash/tests/background.spec.ts:395`

**Candidate refs:** `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1068-1178`; `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:1746-1770`

**Reproduction:** pure input `{kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100,stdout/stderr empty}`: oracle emits `[timed out after 100ms]` then `[exit code: null]`; candidate emits `[timed out after 100ms]` then `[exit code: 0]`. See `null-exit-oracle-diff.txt`.

**fleet45 overlap:** residual — first reported as new in fleet44, residual in fleet45/fleet53/fleet54, still unchanged at 973e2052.

## Mechanical static checks

`static-analysis.json` records exact booleans for decisive integration checks. All decisive mismatch predicates are true: production bash lacks `workingDirectory`; env facts hard-code `profile: None` and `node_executable: None`; bash normalization hard-codes both spill fields to `None`; timeout schema says kill; null exit rendering unwraps to zero; output schema uses number rather than integer.

`static-diff-check.txt` records fleet44/fleet45/fleet54/candidate blob continuity. In particular:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`: fleet54 blob `98fbe2b386c7f07d91a2304f1412169eece7fb67` == candidate blob `98fbe2b386c7f07d91a2304f1412169eece7fb67`
- `rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs`: fleet54/candidate blob `3013c19091f31813a1620cd5adbafcd7ce2a05bf` (also fleet45-identical)
- `rust/crates/subprocess/subprocess/src/execution.rs`: fleet54/candidate blob `0de1b81fc0d149f95475b6ee697b7fdb60690d6e` (also fleet45-identical)
- `rust/crates/shell/bash-local/src/units/u110b/process.rs`: fleet54/candidate blob `efed69f0401413d35a07bc3a8023b1f0d74317ee`
- `rust/crates/shell/shell-env/src/units/u114a/mod.rs`: fleet54/candidate blob `ff064260f661047cf9bdf09afa6aa74b3c1cfef4`
- `rust/apps/dsh/src/runtime_boot.rs` changed, but the focused diff is composed-layer/provider-settings support; the profile-context provider construction at lines 518-551 remains present and nothing connects it to shell execution facts.

`runtime-boot-fleet54-to-candidate.diff` is the complete focused runtime-boot diff used for that check.

`null-exit-oracle-diff.txt` is a behavior-preserving pure comparison of the exact conditional branches. It is not a production execution claim; it isolates text generation for identical input `{kind:"foreground",exitCode:null,signal:null,timedOut:true,timeoutMs:100}`.

## Runtime method

`runtime_probe.py` uses only `/Users/devin/dsh-fleet55-runtime/dsh`, verifies size/hash/commit against the manifest before launch, atomically acquires `/tmp/dsh55-runtime-lock` by `mkdir` only when free, runs in an isolated temporary `DSH_HOME`/workspace under `/tmp/dsh55-bash-foreground-env-cwd-runtime`, sets `DSH_RUNTIME_DIR=/Users/devin/dsh-central-baea`, asks the model to run a short exact bash command, parses NDJSON `tool_call`/`tool_result` payloads for pwd and `DSH_*` variables, and checks whether the truncation notice carries `(unavailable)`. No API key or secret value is written; the key exists only in the child process environment.

Because this fleet serializes 40 lanes behind one lock, runtime acquisition may be delayed or blocked. Static evidence above remains decisive independent of runtime reachability.

### Runtime observations

- Binary verification completed at `2026-11-29T12:19:08.876605Z`; commit/hash/size all matched the fleet55 manifest (`built_at` `2026-11-29T12:16:25.255056+00:00`, mtime `2026-11-29T12:16:25.071842Z`, sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`).
- Runtime lock waiting began at `2026-11-29T12:19:08Z`. Observed owners included `bash-jobs-lifecycle-residual` (12:19), `memory-base-light` (12:20), `double-escape-cancel-residual` (12:21), `stop-click-cancel-residual` (12:23), `workspace-relaunch-autoselect-rpc` (12:23), and `hero-session-list-visual` (12:24).
- At `2026-11-29T12:24:38Z` the lane recorded `runtime-logs/runtime-result.json` as `blocked-runtime-lock-before-launch` after approximately 330 seconds. The probe had not created `/tmp/dsh55-runtime-lock`; the owner remained another lane. It was terminated before any `/Users/devin/dsh-fleet55-runtime/dsh` process was launched; no foreign lock was stolen or removed.
- Because no product process launched, there is no launch time, no session id, no tool-call count from runtime, no runtime pwd/env/spill measurement, and no screenshot (headless lane). No temporary runtime tree was created.
- This runtime blockage is not counted as a product defect and does not weaken the five decisive exact-source findings.

## Artifact map

- `defects.json` — machine-readable defect records and classifications
- `matrix.json` — lane pass/fail matrix
- `static-analysis.json` — mechanical source facts
- `static-extract.stdout.json` / `static-extract.stderr.log` — extraction result and diagnostics
- `static-diff-check.txt` — blob identity and fleet54→candidate focused diff summary
- `runtime-boot-fleet54-to-candidate.diff` — complete focused runtime-boot diff
- `null-exit-oracle-diff.txt` — oracle-vs-candidate null-exit branch comparison
- `source-rust-973e205/` — small exact-candidate excerpts
- `source-oracle/` — small TypeScript oracle excerpts
- `build-manifest.json` and `runtime-logs/binary-verification.json` — binary freshness evidence
- `runtime-logs/` — runtime driver logs/result when available
- `commands.log` — exact commands and constraints
- `timestamps.txt` — extraction/launch timing evidence
