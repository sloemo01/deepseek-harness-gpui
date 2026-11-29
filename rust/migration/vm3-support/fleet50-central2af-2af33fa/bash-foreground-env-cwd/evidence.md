# bash-foreground-env-cwd validation evidence

Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (direct central `gpui-rust-rewrite`). Oracle: TypeScript checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**Fail — 5 defects, all residual.** This was revalidated mechanically at the exact candidate, not copied from fleet45/47/48. `static-diff-check.txt` shows the decisive `bash-sandbox`, integrated `subprocess`, `shell-env`, and `sandbox-policy` files are byte-identical from fleet48 `95f4830e` (and the first three plus shell-env from fleet45 `94dca89`) to candidate `2af33fae`. `sandbox_factories.rs` changed, but the complete diff (`sandbox-factories-94dca89-to-2af33fa.diff`) is only JavaScript-trim blank-justification normalization plus the disabled-background error string; it does not touch cwd, env facts, spill, timeout schema text, or null-exit rendering. `inventory-diff-scan.txt` and `runtime-boot-diff-scan.txt` show the changed inventory/runtime files do not touch working-directory, profile-context, or Node-executable wiring relevant here.

Runtime validation was **not run**: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at `2026-11-29T08:41:39Z`, `08:45:41Z`, `08:48:57Z`, and `08:50:50Z`. A separate central2af release build was still compiling at the final check, but the mandated manifest-described exact-candidate binary did not exist. This lane therefore launched no `dsh`/`dsh-gpui` process, did not acquire `/tmp/dsh50-runtime-lock`, and did not use stale fleet49-or-older binaries. Static exact-candidate evidence is independently decisive for every reported defect.

## Pass/fail matrix

| row | surface | status | classification | defect |
|---|---|---:|---|---|
| FG-CWD-01 | cwd fallback/current projection/ensure plus sandbox workspace boundary | fail | residual | BASH-CWD-PROJECTION |
| FG-CWD-02 | relative workdir join mechanics for fixed cwd | pass-static | unchanged pass | — |
| FG-ENV-01 | DSH_HOME/DSH_SHELL/DSH_SESSION_ID | pass-static-with-residuals | partial pass | — |
| FG-ENV-02 | profile/install/node managed facts | fail | residual | BASH-ENV-BUILTINS |
| FG-SPILL-01 | bounded tail truncation mechanics | pass-static-with-residuals | partial pass | — |
| FG-SPILL-02 | complete-output spill path/file | fail | residual | BASH-SPILL-LOSS |
| FG-TEXT-01 | ordinary stdout/stderr/no-output/marker order | pass-static-with-residuals | unchanged pass, except null edge | — |
| FG-TEXT-02 | timeout/background/exitCode schema oracle text | fail | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| FG-TEXT-03 | null exitCode oracle text | fail | residual | BASH-NULL-EXIT-TEXT |
| FG-PROMOTE-01 | timeout promotion control flow | pass-static-with-residuals | unchanged pass with residuals | — |

Machine-readable copies: `matrix.json`, `defects.json`, `result.json`.

## Defects

### 1. BASH-CWD-PROJECTION — residual, critical

Oracle `packages/shell/tool-bash/src/index.ts:36` injects `workingDirectory`; `:534-535` awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before `resolveWorkdir`; `:176-183` resolves a relative override against that current directory. Oracle `packages/session/working-directory/src/index.ts:155-189` reads the committed projection, validates existence, writes missing initial projection, and recovers to the original directory with durable commit/notice. Oracle sandbox policy `packages/sandbox/sandbox-policy/src/index.ts:226-233` also uses `workingDirectory.get(session)` before header fallback for the workspace-write boundary.

Candidate `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-704` requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy`; no `workingDirectory`. At `:1970-1976` it derives `session_cwd` from immutable `agent.header().cwd` (`rust/crates/core/agent/src/live.rs:468-470`) or `policy.workspace_root`, then `:1349-1361` resolves relative input against that stale value. `rust/crates/sandbox/sandbox-policy/src/units/u106c/service.rs:194-218` likewise reads only `session.header().cwd` for `workspace_root`. Exact grep (`integration-grep.txt`) finds no `workingDirectory`/`working_directory` reference in either the bash factory or the sandbox-policy service. The compatibility inventory still admits `@deepseek-ai/dsh-working-directory` as a legacy plugin at `inventory.rs:718-721`, and a Rust crate exists, but neither is consumed by this native foreground bash path.

Reproduction: create a session in `/tmp/a`, move it to `/tmp/b` with the Host working-directory operation, then run foreground bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. In workspace-write mode the process sandbox boundary also remains the stale header root. Deleting the current directory bypasses oracle `ensure` validation/recovery.

### 2. BASH-ENV-BUILTINS — residual, major

Oracle `packages/shell/shell-env/src/index.ts:164-181` constructs `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable; `:183-200` overlays valid contributors. Oracle tool execution passes the complete `ToolExecution` at `packages/shell/tool-bash/src/index.ts:536`.

Candidate `sandbox_factories.rs:1977-1984` calls `shell_env.collect` with `profile: None` and `node_executable: None`. The Rust shell-env implementation can represent all those facts (`rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`), and the launcher has the necessary profile/Node data (`runtime_boot.rs:423-427`, `:1000-1004`, `:1128-1147`; `profile_context.rs:21-39`). This is an integration omission.

Reproduction: run bash `env | grep '^DSH_' | sort` in a launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can supply only home/shell/session facts.

### 3. BASH-SPILL-LOSS — residual, critical

Oracle subprocess collect mode explicitly couples bounded tails with full-output spill files (`packages/subprocess/subprocess/src/types.ts:21-29,38-52,123-132`). Oracle bash-local configures `maxSpillBytes` (`packages/shell/bash-local/src/index.ts:100-106`) and requests spill for both streams (`:157-166`); foreground results carry `spillPath` (`:370-382`) and the renderer prints it (`packages/shell/tool-bash/src/render.ts:11-15`).

Candidate production mounts `SandboxBashExecutor` (`sandbox_factories.rs:599-605`). Its config row has no `maxSpillBytes` (`:90-98`); `bash-sandbox` `CollectedOutput`/`BashRunResult` have no spill field (`bash-sandbox ...:663-681`); final collection emits only text/truncated (`:1295-1299`); integrated `OutputRead` has no spill field (`subprocess/src/execution.rs:60-65`); and normalization hard-codes both spill fields to `None` (`sandbox_factories.rs:940-953`). The newer `bash-local` collector implements spilling (`bash-local/src/units/u110b/process.rs:74-113`) but is not the production executor mounted here.

Reproduction: run foreground bash producing >64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` and preserves the complete stream; candidate can only render `(unavailable)`.

### 4. BASH-TIMEOUT-SCHEMA-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:426-435` makes `timeoutMs` text composition-dependent. With default `promoteOnTimeout` and jobs, it says expiry moves the command to a background job instead of killing it; `run_in_background` says no timeout applies. Oracle output `exitCode` is `integer|null` at `:471-479`.

Candidate `sandbox_factories.rs:794-805` always says the executor “kills the command on expiry” and uses non-oracle background text, while `:1364-1395` defaults `promote_on_timeout` to true and `:2037-2071` implements promotion. `:841-844` types `exitCode` as number rather than integer. `oracle-text-compare.json` records exact string comparison failures.

### 5. BASH-NULL-EXIT-TEXT — residual, major

Oracle renderer `packages/shell/tool-bash/src/render.ts:53-60` interpolates the actual `exitCode`; for `null` it emits `[exit code: null]`. This shape is production-reachable: oracle `packages/shell/tool-bash/src/index.ts:365-381` returns `exitCode: null, signal: null, timedOut: true` for a preparation timeout, and the oracle test at `packages/shell/tool-bash/tests/tools.spec.ts:960-972` pins the exact text.

Candidate renderer `sandbox_factories.rs:1148-1169` checks `as_i64() != Some(0)` and then uses `unwrap_or_default()`, so `exitCode: null` becomes `[exit code: 0]`. The candidate can still production-reach the null shape in its own preparation-timeout path at `:1759-1770`. See `null-exit-oracle-diff.txt` for the controlled comparison: oracle emits `[exit code: null]`; candidate emits `[exit code: 0]`.

## Artifact map

- `static-diff-check.txt` — fleet45/fleet48-to-candidate byte/hash continuity for relevant files.
- `sandbox-factories-94dca89-to-2af33fa.diff` — complete 67-line diff for the one relevant changed execution file.
- `inventory-diff-scan.txt`, `runtime-boot-diff-scan.txt` — proof their larger diffs do not touch this lane's wiring.
- `integration-grep.txt` — exact-candidate negative grep for working-directory integration and spill evidence scan.
- `source-oracle/` — line-numbered oracle excerpts.
- `source-rust-2af33fa/` — line-numbered exact-candidate excerpts obtained with `git show 2af33fae...:path` (no checkout mutation).
- `oracle-text-compare.json`, `null-exit-oracle-diff.txt` — focused model-facing text mismatches.
- `matrix.json`, `defects.json`, `result.json`, `commands.log`, `timestamps.txt`.

No product source was edited; no commits, pushes, or PRs; no cargo build/test/dependency install; no binaries, node_modules, payload caches, `.tmp` trees, target dirs, or large runtime state copied here. No runtime lock was acquired and no lane runtime temp tree was created.
