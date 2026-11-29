# bash-foreground-env-cwd validation evidence

Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot). Oracle: TypeScript checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**Fail — 5 defects, all residual from fleet45.** This is an exact-candidate revalidation, not a copied fleet45 conclusion. `static-diff-check.txt` compares fleet45 `94dca89161d346718661593dcac0d0b06be36273` with candidate `c9ff5b7565c004d124b2c523119c712b01256938` for every relevant implementation file:

- byte-identical: `bash-sandbox`, subprocess `execution.rs`, bash-local `process.rs`, and shell-env implementation;
- changed: `sandbox_factories.rs`, but its complete diff is unrelated escalation-argument JavaScript-trim parity plus one disabled-background error-string change;
- changed: `inventory.rs`/`runtime_boot.rs`, but neither alters the native bash tool's missing `workingDirectory` dependency nor its `profile: None`/`node_executable: None` integration. The exact candidate still registers native `@deepseek-ai/dsh-tool-bash`, the base profile still mounts that row, and native resolution wins before legacy admission (`source-rust-c9ff5b7/base-profile-rows.txt`, `inventory-working-directory.txt`).

Central c9ff5b75 did add/retain a substantial native working-directory service elsewhere in the tree. That does not repair this lane: exact-candidate grep finds **no** `workingDirectory` or `working_directory` reference in `sandbox_factories.rs` (`workingdir-integration-grep.txt`), while the native bash executor still reads only `agent.header().cwd`.

## Runtime status

Runtime validation was **blocked/not-run**. `/tmp/dsh52-runtime-lock` was continuously owned by other fleet52 lanes at every atomic mkdir attempt/observation recorded in `runtime-lock.log` (`slash-catalog-residual`, `right-sidebar-start-cards-residual`, `memory-payload-node-attribution`, then `memory-base-light`). This lane never stole or removed the lock, launched no `dsh`/`dsh-gpui`/app process, and had no process tree to kill.

The fresh manifest and both binary hashes were verified before static extraction at `2026-11-29T10:00:49Z` (`binary-verification.txt`): manifest candidate and commit match exactly, `built_at=2026-11-29T09:59:45.796335+00:00`. Because the binaries were never launched, `binary_built_at` is empty in `result.json`; the verified manifest build time is preserved in `timestamps.txt` and `build-manifest.json`. Prepared headless probe inputs remain under `runtime-logs/` but were unused.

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
| FG-TEXT-02 | timeout/background/output schema oracle text | fail | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| FG-TEXT-03 | null exitCode oracle text | fail | residual | BASH-NULL-EXIT-TEXT |
| FG-PROMOTE-01 | timeout promotion control flow | pass-static-with-residuals | unchanged pass with residual schema mismatch | — |

Machine-readable copies: `matrix.json`, `defects.json`, `result.json`.

## Defects

### 1. BASH-CWD-PROJECTION — residual, critical

Oracle `packages/shell/tool-bash/src/index.ts:36` injects `workingDirectory`; `:534-535` awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before `resolveWorkdir`; `:176-183` resolves a relative override against that current directory. Oracle `packages/session/working-directory/src/index.ts:155-189` reads the committed projection, validates existence, writes missing initial projection, and recovers to the original directory with a durable commit/notice.

Candidate `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-703` requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy`; no `workingDirectory`. At `:1970-1976` it derives `session_cwd` from immutable `agent.header().cwd` or `policy.workspace_root`, then resolves relative input against that stale value at `:1349-1361`. Exact-candidate grep shows no working-directory reference anywhere in the native bash implementation. The candidate's native working-directory projection/service does exist (`source-rust-c9ff5b7/working-directory-service.txt`), including `workspace-root/change` folding and ensure recovery, but no code path connects it to foreground bash.

Reproduction: create a session in `/tmp/a`, move it to `/tmp/b` with the Host working-directory operation (durable `workspace-root/change`), then run bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Deleting the current directory likewise bypasses oracle `ensure` validation/recovery.

### 2. BASH-ENV-BUILTINS — residual, major

Oracle `packages/shell/shell-env/src/index.ts:164-181` constructs `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable; `:183-200` then overlays valid contributors. Oracle tool execution passes the complete `ToolExecution` at `packages/shell/tool-bash/src/index.ts:536`.

Candidate `sandbox_factories.rs:1977-1984` calls `shell_env.collect` with `profile: None` and `node_executable: None`. The Rust shell-env implementation can represent all those facts (`rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`), and the launcher has the necessary profile/Node data (`rust/apps/dsh/src/runtime_boot.rs:1009-1018`, `:1137-1170`; `u093b/profile_context.rs:21-42`). This is still an integration omission.

Reproduction: run bash `env | grep '^DSH_' | sort` in a launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can supply only home/shell/session facts from built-ins.

### 3. BASH-SPILL-LOSS — residual, critical

Oracle subprocess collect mode explicitly couples bounded tails with full-output spill files (`packages/subprocess/subprocess/src/types.ts:21-29,38-52,123-132`). Oracle bash-local configures `maxSpillBytes` (`packages/shell/bash-local/src/index.ts:100-106`) and requests spill for both streams (`:157-166`); the renderer prints the path (`packages/shell/tool-bash/src/render.ts:11-15`).

Candidate production mounts `SandboxBashExecutor` (`sandbox_factories.rs:599-605`). Its config row has no `maxSpillBytes` (`:90-98`); sandbox bash `CollectedOutput`/`BashRunResult` have no spill field (`bash-sandbox/src/units/u112b/mod.rs:663-681`); final collection emits only text/truncated (`:1295-1299`); the integrated subprocess `OutputRead` has no spill field (`subprocess/src/execution.rs:60-65`); and `NormalizedShellResult::from_bash` hard-codes both spill fields to `None` (`sandbox_factories.rs:940-953`). The newer bash-local collector implements spilling (`bash-local/src/units/u110b/process.rs:74-113`), but it is not the production executor mounted here. Consequently the candidate renderer at `sandbox_factories.rs:1050-1065` falls back to `(unavailable)` for truncated bash streams.

Reproduction: run foreground bash producing more than 64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` and preserves the complete stream; candidate renders `[output truncated; full output: (unavailable)]` and does not expose a complete per-stream file.

### 4. BASH-TIMEOUT-SCHEMA-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:426-435` makes `timeoutMs` text composition-dependent. With default `promoteOnTimeout` and jobs, it says expiry moves the command to a background job instead of killing it. Candidate `sandbox_factories.rs:794-797` always says the executor “kills the command on expiry”, while `:1364-1395` defaults `promote_on_timeout` to true and `:2037-2071` implements the promotion path. The model-facing schema therefore directly contradicts actual foreground behavior. The same schema surface still has non-oracle `run_in_background` text/advertising (`sandbox_factories.rs:802-804` vs oracle `:433-435`) and `exitCode` as `number` rather than oracle `integer` (`sandbox_factories.rs:843` vs oracle `:471-475`); those remain folded into this schema-surface defect.

### 5. BASH-NULL-EXIT-TEXT — residual, major

Oracle renderer `packages/shell/tool-bash/src/render.ts:53-60` interpolates the actual `exitCode`; for `null` it emits `[exit code: null]`. This shape is production-reachable: oracle `packages/shell/tool-bash/src/index.ts:365-381` returns `exitCode: null, signal: null, timedOut: true` for a preparation timeout.

Candidate renderer `sandbox_factories.rs:1160-1169` checks `as_i64() != Some(0)` and then uses `unwrap_or_default()`, so `exitCode: null` becomes `[exit code: 0]`. Candidate `sandbox_factories.rs:1746-1770` is production-reachable preparation-timeout evidence returning `exitCode: Value::Null`. The renderer falsely reports success for a process that never exited.

Pure reproduction input: `{kind:"foreground", exitCode:null, signal:null, timedOut:true, stdout/stderr empty}`. Oracle emits `[timed out after Nms]\n[exit code: null]`; candidate emits `[timed out after Nms]\n[exit code: 0]`. See `null-exit-oracle-diff.txt`.

## Artifact map

- `binary-verification.txt`, `build-manifest.json` — fresh exact-candidate binary hash evidence.
- `static-diff-check.txt` — fleet45-to-candidate byte/hash continuity and complete relevant `sandbox_factories.rs` diff.
- `source-oracle/` — line-numbered oracle excerpts.
- `source-rust-c9ff5b7/` — line-numbered exact-candidate excerpts obtained with `git show c9ff5b7565c004d124b2c523119c712b01256938:path` (no checkout mutation), including production base-profile rows and native working-directory service proof.
- `workingdir-integration-grep.txt` — exact-candidate search showing no `workingDirectory` reference in the native bash implementation.
- `null-exit-oracle-diff.txt` — focused renderer mismatch.
- `runtime-lock.log` — serialization evidence; no runtime launch occurred.
- `runtime-logs/headless-patch.yml`, `probe-task.txt`, `probe-command.txt` — prepared small runtime probe inputs, unused because the lock never became available.
- `commands.log`, `timestamps.txt`, `matrix.json`, `defects.json`, `result.json`.

No product source was edited; no commits, pushes, or PRs; no cargo build/test/dependency install; no binaries, node_modules, payload caches, `.tmp` trees, target dirs, or large runtime state copied here. No lane temp extraction tree was created, so no temp cleanup beyond the absent lock acquisition was required.
