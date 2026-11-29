# bash-foreground-env-cwd validation evidence

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot). Oracle: TypeScript checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**Fail — 5 defects, all residual from fleet45.** This is an exact-candidate revalidation, not a copy of fleet45. `static-diff-check.txt` compares fleet45 `94dca89161d346718661593dcac0d0b06be36273` with candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`: `sandbox_factories.rs` changed only in unrelated escalation-validation/error-text hunks; `bash-sandbox`, `bash-local`, `shell-env`, and the integrated subprocess output type did not change. Central 43a8b500 did change the separate `rust/crates/shell/tool-bash` crate and working-directory/projection code, but exact dependency/integration evidence shows neither is connected to the production native bash factory: `app-boot` has no `dsh-shell-tool-bash` dependency, no non-persistent use of `dsh_shell_tool_bash` exists, and `sandbox_factories.rs` has no `workingDirectory`/`working_directory` match (`workingdir-integration-grep.txt`).

Runtime validation was **not run**. The mandatory mkdir serialization lock `/tmp/dsh51-runtime-lock` was owned by other lanes at the initial attempt and at every subsequent observation; see `runtime-lock.log`. This lane never stole the lock, launched no `dsh`/`dsh-gpui` process, and had no process tree to kill. The exact fresh runtime manifest and both binary hashes were verified at `2026-11-29T09:28:58Z` (`binary-verification.txt`); because they were unused, `binary_built_at` is empty in `result.json` while the manifest build time is retained as `binary_manifest_built_at`.

## Freshness

- Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`, candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, built at `2026-11-29T09:24:01.185045+00:00`, build exit 0.
- Verified binary hashes at `2026-11-29T09:28:58Z`:
  - `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`
  - `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`
- Binary verification time: `2026-11-29T09:28:58Z`; no launch time or screenshot time exists because runtime was lock-blocked.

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
| FG-TEXT-02 | timeout/background/exitCode schema oracle text | fail | residual | BASH-TIMEOUT-SCHEMA-TEXT |
| FG-TEXT-03 | null exitCode oracle text | fail | residual | BASH-NULL-EXIT-TEXT |
| FG-PROMOTE-01 | timeout promotion control flow | pass-static-with-residuals | unchanged pass with residuals | — |

Machine-readable copies: `matrix.json`, `defects.json`, `result.json`.

## Defects

### 1. BASH-CWD-PROJECTION — residual, critical

Oracle `packages/shell/tool-bash/src/index.ts:36` injects `workingDirectory`; `:534-535` awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before `resolveWorkdir`; `:176-183` resolves a relative override against that current directory. Oracle `packages/session/working-directory/src/index.ts:155-189` reads the committed projection, validates existence, writes missing initial projection, and recovers to the original directory with a durable commit/notice. The production base composition mounts both `working-directory` and `tool-bash` (`packages/bundle/base/cordis.patch.yml:170-172`, `:287-289`).

Candidate `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:692-704` requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy`; plugin apply at `:2222-2237` likewise never looks up `workingDirectory`. At `:1970-1976` it derives `session_cwd` from `agent.header().cwd` or `policy.workspace_root`, then resolves relative input against that stale value at `:1349-1362`; `rust/crates/core/agent/src/live.rs:468-471` explicitly documents the header as the immutable session header snapshot. Exact-candidate grep shows no `workingDirectory` or `working_directory` match in the file. Although central 43a8b500 has working-directory support elsewhere (`rust/crates/core/tools/src/units/u022a/js_mirror.rs:91-112` and the Rust working-directory service/projection at `rust/crates/session/working-directory/src/units/u030c/service.rs:270-280`, `:370-395`), that seam is not consumed by this bash execution path.

Reproduction: create a session in `/tmp/a`, move it to `/tmp/b` with the Host working-directory operation, then run bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. Deleting the current directory likewise bypasses oracle `ensure` validation/recovery.

### 2. BASH-ENV-BUILTINS — residual, major

Oracle `packages/shell/shell-env/src/index.ts:164-181` constructs `DSH_HOME`, `DSH_SHELL=1`, `DSH_SESSION_ID`, profile name/dir/install-dir facts, and the Node executable fact when applicable; `:183-200` then overlays valid contributors. Oracle tool execution passes the complete `ToolExecution` at `packages/shell/tool-bash/src/index.ts:536`.

Candidate `sandbox_factories.rs:1977-1984` calls `shell_env.collect` with `profile: None` and `node_executable: None`. The Rust shell-env implementation can represent all those facts (`rust/crates/shell/shell-env/src/units/u114a/mod.rs:334-377`), and the launcher has the necessary profile/Node data (`rust/apps/dsh/src/runtime_boot.rs:1000-1009`, `:1128-1147`; `rust/crates/boot/app-boot/src/units/u093b/profile_context.rs:21-42`). `managed-env-grep.txt` shows the production `ExecutionFacts` construction is only this bash call site outside tests.

Reproduction: run foreground bash `env | grep '^DSH_' | sort` in any launched profile. Oracle includes profile/install facts and normally the Node executable fact; candidate can only supply home/shell/session because profile and node facts are unconditionally absent.

### 3. BASH-SPILL-LOSS — residual, critical

Oracle `packages/shell/bash-local/src/index.ts:100-106` configures `maxSpillBytes`; `:157-166` asks the subprocess service to collect stdout/stderr with spill; `:370-382` returns stream objects carrying spill paths. Oracle render appends `[output truncated; full output: <path>]` when available (`packages/shell/tool-bash/src/render.ts:11-15`).

Candidate production config `sandbox_factories.rs:90-98` has no `maxSpillBytes`. The production factory mounts `SandboxBashExecutor` at `:599-605`. Its stream/result types (`rust/crates/shell/bash-sandbox/src/units/u112b/mod.rs:663-681`) and final conversion (`:1265-1299`) carry only text/truncated; integrated `OutputRead` (`rust/crates/subprocess/subprocess/src/execution.rs:60-65`) has no spill path. `NormalizedShellResult::from_bash` hard-codes both spill fields to `None` (`sandbox_factories.rs:948-953`). The separate Rust bash-local collector has spill machinery (`rust/crates/shell/bash-local/src/units/u110b/process.rs:74-113`), but it is not the production executor.

Reproduction: run foreground bash producing more than 64,000 bytes on stdout or stderr. Oracle renders `[output truncated; full output: <path>]` with a complete spill file; candidate renders `(unavailable)` and has no complete output file.

### 4. BASH-TIMEOUT-SCHEMA-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/index.ts:38-54` defaults `promoteOnTimeout` true and documents when it applies; `:426-430` therefore describes timeout as moving the command to a background job when promotion is available. Oracle exposes `run_in_background` only when background is enabled (`:433-435`) and types `exitCode` as integer/null (`:471-475`).

Candidate `sandbox_factories.rs:794-797` always says the executor “kills the command on expiry,” while `ShellToolConfig::default` sets `promote_on_timeout: true` (`:1370-1375`) and the implementation dispatches the promotion path (`:2037-2071`). Candidate always advertises `run_in_background` with non-oracle text (`:802-805`) and uses `number` rather than integer for `exitCode` (`:843`). `schema-oracle-diff.txt` records the exact text comparison.

Reproduction: inspect the bash tool schema in the default jobs composition. The model is told a timeout kills the command; execute instead promotes it to a background job.

### 5. BASH-NULL-EXIT-TEXT — residual, major

Oracle `packages/shell/tool-bash/src/render.ts:52-60` uses JavaScript template interpolation, so a null exit code is rendered literally as `[exit code: null]`; preparation timeout can production-reach `exitCode: null` (`packages/shell/tool-bash/src/index.ts:365-381`).

Candidate renderer `sandbox_factories.rs:1160-1169` tests `as_i64() != Some(0)` and then renders `unwrap_or_default()`. Null therefore becomes `[exit code: 0]`. The candidate production preparation-timeout path explicitly constructs `exitCode: Value::Null` at `:1759-1770`, so this is reachable. `null-exit-oracle-diff.txt` gives the focused output diff.

Reproduction: for `{kind:"foreground", exitCode:null, signal:null, timedOut:true, timeoutMs:1000, stdout/stderr empty}`, oracle emits `(no output)\n[timed out after 1000ms]\n[exit code: null]`; candidate emits `(no output)\n[timed out after 1000ms]\n[exit code: 0]`.

## Artifact index

- `binary-verification.txt`, `build-manifest.json`, `timestamps.txt` — exact-candidate freshness and hashes.
- `static-diff-check.txt` — fleet45-to-candidate changed-file list, complete `sandbox_factories.rs` diff, and non-integration proof for the changed Rust tool-bash crate.
- `workingdir-integration-grep.txt` — exact-candidate grep evidence for missing workingDirectory integration and contrary evidence elsewhere.
- `managed-env-grep.txt` — managed environment facts and `ExecutionFacts` construction grep.
- `schema-oracle-diff.txt`, `spill-oracle-diff.txt`, `null-exit-oracle-diff.txt` — focused oracle comparisons.
- `source-oracle/` — line-numbered oracle excerpts.
- `source-rust-43a8b50/` — line-numbered exact-candidate excerpts obtained with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:path` without checkout mutation.
- `runtime-lock.log` — serialization evidence; no runtime launch occurred.
- `commands.log`, `matrix.json`, `defects.json`, `result.json`.

No product source was edited; no commits, pushes, or PRs; no cargo build/test/dependency install; no binaries, node_modules, payload caches, `.tmp` trees, target dirs, or large runtime state copied here. No lane temp extraction tree was created, so no temp cleanup beyond the absent lock acquisition was required.
