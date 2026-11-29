# bash-foreground-env-cwd validation evidence

Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`central26c6` integration). Oracle: TypeScript checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**Fail — 5 defects (4 residual, 1 new).** Exact-candidate static mechanical comparison is decisive. The relevant foreground bash implementation blobs are byte-identical between fleet40 `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` and candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`static-diff-check.txt`). Central26c6 did add/retain a spill-capable `bash-local` implementation, but production mounts `SandboxBashExecutor`, so that implementation is not user-visible on the integrated path.

Runtime validation was **not run**: `/tmp/dsh44-runtime-lock` remained continuously owned by other fleet lanes through the final observation (`runtime-lock.log`). This lane never stole the lock and launched no `dsh`/`dsh-gpui` process. The exact fresh runtime manifest and both binary hashes were verified at `2026-11-29T05:20:13Z` (`binary-verification.txt`); because they were unused, `binary_built_at` is empty in `result.json` while the manifest build time is retained as `binary_manifest_built_at`.

## Pass/fail matrix

| row | surface | status | classification | defect |
|---|---|---:|---|---|
| FG-CWD-01 | cwd fallback/current projection/ensure | fail | residual | BASH-CWD-PROJECTION |
| FG-CWD-02 | relative workdir join mechanics for fixed cwd | pass-static | unchanged pass | — |
| FG-ENV-01 | DSH_HOME/DSH_SHELL/DSH_SESSION_ID | pass-static-with-residuals | partial pass | — |
| FG-ENV-02 | profile/install/node managed facts | fail | residual | BASH-ENV-BUILTINS |
| FG-SPILL-01 | bounded tail truncation mechanics | pass-static-with-residuals | partial pass | — |
| FG-SPILL-02 | complete-output spill path/file | fail | residual | BASH-SPILL-LOSS |
| FG-TEXT-01 | ordinary stdout/stderr/no-output/marker order | pass-static-with-residuals | unchanged pass, except null edge | — |
| FG-TEXT-02 | timeout schema oracle text | fail | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| FG-TEXT-03 | null exitCode oracle text | fail | new | BASH-NULL-EXIT-TEXT |
| FG-PROMOTE-01 | timeout promotion control flow | pass-static-with-residuals | unchanged pass with residuals | — |

Machine-readable copies: `matrix.json`, `defects.json`, `result.json`.

## Defects

### 1. BASH-CWD-PROJECTION — residual, critical

Oracle `packages/shell/tool-bash/src/index.ts:36` injects `workingDirectory`; `:534-535` awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before `resolveWorkdir`; `:176-183` resolves a relative override against that current directory. Oracle `packages/session/working-directory/src/index.ts:155-189` reads the committed projection, validates existence, writes missing initial projection, and recovers to the original directory with a durable commit/notice.

Candidate `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-702` requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy`; no `workingDirectory`. At `:1928-1934` it derives `session_cwd` from immutable `agent.header().cwd` or `policy.workspace_root`, then resolves relative input against that stale value. `inventory.rs:546-549` still admits legacy `@deepseek-ai/dsh-working-directory`, but the native bash path never consumes any working-directory service.

Reproduction: create a session in `/tmp/a`, move it to `/tmp/b` with the Host working-directory operation (durable `workspace-root/change`), then run bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Deleting the current directory likewise bypasses oracle `ensure` validation/recovery.

### 2. BASH-ENV-BUILTINS — residual, major

Oracle `packages/shell/shell-env/src/index.ts:164-181` constructs `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable; `:183-200` then overlays valid contributors.

Candidate `sandbox_factories.rs:1935-1942` calls `shell_env.collect` with `profile: None` and `node_executable: None`. The Rust shell-env implementation can represent all those facts (`rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`), and the launcher has the necessary profile/Node data (`u093b/profile_context.rs:23-39`; `rust/apps/dsh/src/runtime_boot.rs:447-450,1020`). This is an integration omission.

Reproduction: run bash `env | grep '^DSH_' | sort` in a launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can supply only home/shell/session facts.

### 3. BASH-SPILL-LOSS — residual, critical

Oracle subprocess collect mode explicitly couples bounded tails with full-output spill files (`packages/subprocess/subprocess/src/types.ts:21-29,38-52,123-132`). Oracle bash-local configures `maxSpillBytes` (`packages/shell/bash-local/src/index.ts:100-106`) and requests spill for both streams (`:157-166`); foreground results carry `spillPath` (`:370-382`) and the renderer prints it (`packages/shell/tool-bash/src/render.ts:11-15`).

Candidate production mounts `SandboxBashExecutor` (`sandbox_factories.rs:599-605`). Its config row has no `maxSpillBytes` (`sandbox_factories.rs:90-98`); its stream/result types have no spill field (`bash-sandbox/src/units/u112b/mod.rs:663-681`); final collection emits only text/truncated (`bash-sandbox ...:1295-1299`); the underlying integrated `OutputRead` has no spill field (`subprocess/src/execution.rs:60-65`); and the tool normalization hard-codes both spill fields to `None` (`sandbox_factories.rs:913-940`). A newer `bash-local` collector does implement spilling (`rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`), but it is not the production executor mounted here.

Reproduction: run foreground bash producing >64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` and preserves the complete stream; candidate can only render `(unavailable)`.

### 4. BASH-TIMEOUT-SCHEMA-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:426-435` makes `timeoutMs` text composition-dependent. With default `promoteOnTimeout` and jobs, it says expiry moves the command to a background job instead of killing it. Candidate `sandbox_factories.rs:767-778` always says the executor “kills the command on expiry”, while `:1333-1364` defaults `promote_on_timeout` to true and `:1995-2030` implements the promotion path. The model-facing schema therefore directly contradicts actual foreground behavior. The same schema surface still has non-oracle `run_in_background` text/advertising and `exitCode` as `number` rather than oracle `integer`; those are folded into this schema-surface defect.

This is the foreground-visible subset of fleet40 `BASH-SCHEMA-BACKGROUND`; it remains residual.

### 5. BASH-NULL-EXIT-TEXT — new, major

Oracle renderer `packages/shell/tool-bash/src/render.ts:53-60` interpolates the actual `exitCode`; for `null` it emits `[exit code: null]`. This shape is production-reachable: oracle `packages/shell/tool-bash/src/index.ts:365-381` returns `exitCode: null, signal: null, timedOut: true` for a preparation timeout.

Candidate renderer `sandbox_factories.rs:1133-1142` checks `as_i64() != Some(0)` and then uses `unwrap_or_default()`, so `exitCode: null` becomes `[exit code: 0]`. That falsely reports success for a process that never exited. Fleet40's broad FG-01 pass missed this edge; classified **new**.

Pure reproduction input: `{kind:"foreground", exitCode:null, signal:null, timedOut:true, stdout/stderr empty}`. Oracle emits `[timed out after Nms]\n[exit code: null]`; candidate emits `[timed out after Nms]\n[exit code: 0]`. See `null-exit-oracle-diff.txt`.

## Artifact map

- `binary-verification.txt`, `build-manifest.json` — fresh exact-candidate binary hash evidence.
- `static-diff-check.txt` — relevant blob continuity from fleet40 to candidate.
- `source-oracle/` — line-numbered oracle excerpts.
- `source-rust-2675a9d/` — line-numbered exact-candidate excerpts obtained with `git show 2675a9da...:path` (no checkout mutation).
- `null-exit-oracle-diff.txt` — focused renderer mismatch.
- `runtime-lock.log` — serialization evidence; no runtime launch occurred.
- `runtime-logs/headless-patch.yml`, `probe-task.txt`, `probe-command.txt` — prepared small runtime probe inputs, unused because the lock never became available.
- `commands.log`, `timestamps.txt`, `matrix.json`, `defects.json`, `result.json`.

No product source was edited; no commits, pushes, or PRs; no cargo build/test/dependency install; no binaries, node_modules, payload caches, `.tmp` trees, target dirs, or large runtime state copied here. `/tmp/dsh44-bash-fg-env-cwd` was removed.
