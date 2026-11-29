# bash-foreground-env-cwd validation evidence

Candidate: `94dca89161d346718661593dcac0d0b06be36273` (`central028` integration). Oracle: TypeScript checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**Fail — 5 defects, all residual from fleet44.** This was revalidated mechanically at the exact candidate, not copied from fleet44. `static-diff-check.txt` compares the relevant fleet44 `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` blobs with candidate `94dca89161d346718661593dcac0d0b06be36273`: every relevant file is byte-identical except `sandbox_factories.rs`, and that file's only diff is an unrelated `ApprovalAgent.identity()` addition at former line 1227. None of the wave26/central028 changes repairs the foreground bash seams below.

Runtime validation was **not run**: `/tmp/dsh45-runtime-lock` remained owned by lane `memory-payload-node-attribution` throughout six atomic mkdir attempts from `2026-11-29T06:04:36Z` through `2026-11-29T06:05:26Z` and at the final `2026-11-29T06:06:18Z` observation (`runtime-lock.log`). This lane never stole the lock, launched no `dsh`/`dsh-gpui` process, and had no process tree to kill. The exact fresh runtime manifest and both binary hashes were verified at `2026-11-29T06:03:33Z` (`binary-verification.txt`); because they were unused, `binary_built_at` is empty in `result.json` while the manifest build time is retained as `binary_manifest_built_at`.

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
| FG-TEXT-03 | null exitCode oracle text | fail | residual | BASH-NULL-EXIT-TEXT |
| FG-PROMOTE-01 | timeout promotion control flow | pass-static-with-residuals | unchanged pass with residuals | — |

Machine-readable copies: `matrix.json`, `defects.json`, `result.json`.

## Defects

### 1. BASH-CWD-PROJECTION — residual, critical

Oracle `packages/shell/tool-bash/src/index.ts:36` injects `workingDirectory`; `:534-535` awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before `resolveWorkdir`; `:176-183` resolves a relative override against that current directory. Oracle `packages/session/working-directory/src/index.ts:155-189` reads the committed projection, validates existence, writes missing initial projection, and recovers to the original directory with a durable commit/notice.

Candidate `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-702` requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy`; no `workingDirectory`. At `:1932-1938` it derives `session_cwd` from immutable `agent.header().cwd` or `policy.workspace_root`, then resolves relative input against that stale value. `inventory.rs:546-549` still admits legacy `@deepseek-ai/dsh-working-directory`, but the native bash path never consumes any working-directory service. Although a Rust working-directory crate now exists elsewhere in the tree, exact-candidate grep/source inspection shows no integration into this bash execution path.

Reproduction: create a session in `/tmp/a`, move it to `/tmp/b` with the Host working-directory operation (durable `working-directory/change`), then run bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Deleting the current directory likewise bypasses oracle `ensure` validation/recovery.

### 2. BASH-ENV-BUILTINS — residual, major

Oracle `packages/shell/shell-env/src/index.ts:164-181` constructs `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable; `:183-200` then overlays valid contributors. Oracle tool execution passes the complete `ToolExecution` at `packages/shell/tool-bash/src/index.ts:536`.

Candidate `sandbox_factories.rs:1939-1946` calls `shell_env.collect` with `profile: None` and `node_executable: None`. The Rust shell-env implementation can represent all those facts (`rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`), and the launcher has the necessary profile/Node data (`u093b/profile_context.rs:23-39`; `rust/apps/dsh/src/runtime_boot.rs:447-450`). This is an integration omission.

Reproduction: run bash `env | grep '^DSH_' | sort` in a launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can supply only home/shell/session facts.

### 3. BASH-SPILL-LOSS — residual, critical

Oracle subprocess collect mode explicitly couples bounded tails with full-output spill files (`packages/subprocess/subprocess/src/types.ts:21-29,38-52,123-132`). Oracle bash-local configures `maxSpillBytes` (`packages/shell/bash-local/src/index.ts:100-106`) and requests spill for both streams (`:157-166`); foreground results carry `spillPath` (`:370-382`) and the renderer prints it (`packages/shell/tool-bash/src/render.ts:11-15`).

Candidate production mounts `SandboxBashExecutor` (`sandbox_factories.rs:599-605`). Its config row has no `maxSpillBytes` (`sandbox_factories.rs:90-98`); its stream/result types have no spill field (`bash-sandbox/src/units/u112b/mod.rs:663-681`); final collection emits only text/truncated (`bash-sandbox ...:1295-1299`); the underlying integrated `OutputRead` has no spill field (`subprocess/src/execution.rs:60-65`); and the tool normalization hard-codes both spill fields to `None` (`sandbox_factories.rs:913-940`). A newer `bash-local` collector does implement spilling (`rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`), but it is not the production executor mounted here.

Reproduction: run foreground bash producing >64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` and preserves the complete stream; candidate can only render `(unavailable)`.

### 4. BASH-TIMEOUT-SCHEMA-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:426-435` makes `timeoutMs` text composition-dependent. With default `promoteOnTimeout` and jobs, it says expiry moves the command to a background job instead of killing it. Candidate `sandbox_factories.rs:767-778` always says the executor “kills the command on expiry”, while `:1337-1368` defaults `promote_on_timeout` to true and `:1999-2034` implements the promotion path. The model-facing schema therefore directly contradicts actual foreground behavior. The same schema surface still has non-oracle `run_in_background` text/advertising and `exitCode` as `number` rather than oracle `integer`; those are folded into this schema-surface defect.

### 5. BASH-NULL-EXIT-TEXT — residual, major

Oracle renderer `packages/shell/tool-bash/src/render.ts:53-60` interpolates the actual `exitCode`; for `null` it emits `[exit code: null]`. This shape is production-reachable: oracle `packages/shell/tool-bash/src/index.ts:365-381` returns `exitCode: null, signal: null, timedOut: true` for a preparation timeout.

Candidate renderer `sandbox_factories.rs:1133-1142` checks `as_i64() != Some(0)` and then uses `unwrap_or_default()`, so `exitCode: null` becomes `[exit code: 0]`. That falsely reports success for a process that never exited. Fleet44 first reported this edge as new; because it is unchanged at fleet45, it is now classified residual.

Pure reproduction input: `{kind:"foreground", exitCode:null, signal:null, timedOut:true, stdout/stderr empty}`. Oracle emits `[timed out after Nms]\n[exit code: null]`; candidate emits `[timed out after Nms]\n[exit code: 0]`. See `null-exit-oracle-diff.txt`.

## Artifact map

- `binary-verification.txt`, `build-manifest.json` — fresh exact-candidate binary hash evidence.
- `static-diff-check.txt` — fleet44-to-candidate byte/hash continuity and complete one-hunk diff for `sandbox_factories.rs`.
- `source-oracle/` — line-numbered oracle excerpts.
- `source-rust-94dca89/` — line-numbered exact-candidate excerpts obtained with `git show 94dca89161d346718661593dcac0d0b06be36273:path` (no checkout mutation), including production base-profile bash rows.
- `workingdir-integration-grep.txt` — exact-candidate search showing no `workingDirectory` reference in `sandbox_factories.rs`; the only GPUI hit is an unrelated file-workspace UI projection test.
- `null-exit-oracle-diff.txt` — focused renderer mismatch.
- `runtime-lock.log` — serialization evidence; no runtime launch occurred.
- `runtime-logs/headless-patch.yml`, `probe-task.txt`, `probe-command.txt` — prepared small runtime probe inputs, unused because the lock never became available.
- `commands.log`, `timestamps.txt`, `matrix.json`, `defects.json`, `result.json`.

No product source was edited; no commits, pushes, or PRs; no cargo build/test/dependency install; no binaries, node_modules, payload caches, `.tmp` trees, target dirs, or large runtime state copied here. No lane temp extraction tree was created, so no temp cleanup beyond the absent lock acquisition was required.
