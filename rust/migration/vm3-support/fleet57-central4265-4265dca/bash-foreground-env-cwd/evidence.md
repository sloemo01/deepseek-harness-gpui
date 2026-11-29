# fleet57 `bash-foreground-env-cwd` evidence

Candidate under validation: `4265dcaee0524760e053106a80a1dab890e3831f` (`gpui-rust-rewrite` direct central snapshot). TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

This lane revalidates foreground Bash cwd/ensure, managed environment facts, truncation/spill, timeout promotion, and oracle-visible text. All Rust source evidence below was read with `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` or exact blob diffing, never the mutable parent checkout. Small numbered excerpts are in `source-rust-4265dca/`; oracle excerpts are in `source-oracle/`.

## Binary/runtime freshness

Manifest `build-manifest.copy.json` names exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built at `2026-11-29T13:44:49.602918+00:00`.

- `dsh`: sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`, mtime `2026-11-29T13:44:49.457772Z`; matches manifest.
- `dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`, mtime `2026-11-29T13:44:49.500071Z`; matches manifest.

The lane verified `dsh` again at `2026-11-29T14:05:57.748543Z` (`runtime-logs/binary-verification.json`), acquired `/tmp/dsh57-runtime-lock` at `2026-11-29T14:08:57.511942Z` after waiting 179.76s without stealing foreign locks, launched the exact binary as desktop-host at `2026-11-29T14:08:57.512961Z`, reached ready at `14:09:10.173467Z`, completed collection at `14:09:12.189059Z`, released the lock, killed the process tree, and cleaned lane temp state. The NVIDIA NIM credential itself was independently validated with a sanitized 200-response preflight (`nvidia-credential-preflight.json`); no secret value is recorded.

## What changed since fleet56 in this lane

`fleet56-to-candidate-changed-files.txt` lists 27 changed files. The only direct foreground-Bash implementation file among them is `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs`; `runtime_boot.rs`, `inventory.rs`, and `u093a/mod.rs` changed for remote-connection/schema-test reasons outside the decisive cwd/env/spill/null-exit behavior. `static-diff-check.txt` contains the complete fleet56->candidate `sandbox_factories.rs` diff. Its lane-relevant functional changes are limited to request-schema construction:

1. `timeoutMs` now chooses the oracle's promotion sentence when job-backed promotion is available and the kill sentence otherwise (`sandbox_factories.rs:786-790`, selected at `2169-2173`).
2. Bash `run_in_background` now uses the exact oracle sentence (`sandbox_factories.rs:791-794`).
3. The model-visible Bash parameter object is reconstructed without top-level `additionalProperties`, and a boot test pins that shape plus both oracle strings (`u093a/mod.rs:483-497`).
4. `run_in_background` is removed when no jobs service exists at initial plugin apply (`sandbox_factories.rs:2174-2186`).

These are real fixes/narrowing since fleet56. They do **not** close the whole schema defect because the registration remains single/static rather than following jobs load/unload as the oracle does (`oracle index.ts:583-601` versus candidate `sandbox_factories.rs:2252-2305`), and the foreground output schema still says `exitCode` `number|null` rather than oracle `integer|null` (`candidate sandbox_factories.rs:857`; oracle `index.ts:474`).

## Exact runtime confirmation

The completed desktop-host RPC probe used NVIDIA NIM (`nvidia/nemotron-3.5-bolt-e4b`) and observed exactly one Bash call (`runtime-logs/bash-calls-results.json`). The model ran the requested byte-truncation/environment command verbatim. Durable result seq 18 shows:

- `PWD=/private/tmp/dsh57-bashprobe-t7un0xg_/workspace`, matching the launch workspace after macOS `/tmp` canonicalization. This confirms only initial cwd behavior; it does not test the missing working-directory projection/ensure path.
- managed variables exactly `DSH_HOME`, `DSH_SESSION_ID`, and `DSH_SHELL`; `DSH_PROFILE`, `DSH_PROFILE_DIR`, `DSH_INSTALL_DIR`, and `DSH_NODE_EXECUTABLE` are absent, confirming `BASH-ENV-BUILTINS`.
- `[output truncated; full output: (unavailable)]`, confirming `BASH-SPILL-LOSS`.

The first durable `request/header` (`runtime-logs/bash-tool-runtime-schema.json`) proves the runtime Bash request schema now has the oracle promotion timeout sentence, the exact oracle Bash `run_in_background` sentence, no top-level `additionalProperties`, and the expected initial jobs-composed conditional surface. This runtime evidence supports the narrowed classification of `BASH-TIMEOUT-SCHEMA-TEXT`; it does not resolve the static output `integer` mismatch or dynamic registration gap.

## Defect matrix summary

| Row | Surface | Result |
| --- | --- | --- |
| FG-CWD-01 | cwd fallback/current projection/ensure | **FAIL static; residual** |
| FG-CWD-02 | relative workdir join mechanics for a fixed cwd | pass static |
| FG-ENV-01 | `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID` | partial pass static/runtime-pending |
| FG-ENV-02 | profile/install/Node managed facts | **FAIL static; residual** |
| FG-SPILL-01 | bounded in-memory tail mechanics | pass static |
| FG-SPILL-02 | complete-output spill path/file | **FAIL static; residual** |
| FG-TEXT-01 | ordinary stdout/stderr/no-output/marker order | pass static except null edge |
| FG-TEXT-02 | timeout/background/output schema oracle text | **FAIL static; partially fixed, residual narrowed** |
| FG-TEXT-03 | null exitCode oracle text | **FAIL static; residual** |
| FG-PROMOTE-01 | timeout promotion control flow | pass static with schema/text residuals |
| FG-RUNTIME-01 | end-to-end runtime probe | **completed; confirms schema fixes plus env/spill defects** |

Machine-readable rows are in `matrix.json`; full defect records and reproduction steps are in `defects.json`.

## Defect evidence details

### 1. `BASH-CWD-PROJECTION` — critical residual

Oracle `tool-bash` injects `workingDirectory` (`packages/shell/tool-bash/src/index.ts:36`), awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` (`index.ts:534`), then resolves relative overrides against that current committed directory (`index.ts:176-183`). `ensure` reads the projection and validates/recovers it (`packages/session/working-directory/src/index.ts:155-189`).

Candidate production Bash has no `workingDirectory`/`working_directory` reference. Its required services are only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy` (`sandbox_factories.rs:697-708`). It chooses `agent.header().cwd` or the sandbox workspace root (`sandbox_factories.rs:1984-1990`), while `Agent::header()` is explicitly an immutable session-header snapshot (`rust/crates/core/agent/src/live.rs:468-471`). `resolve_tool_workdir` merely joins a relative override to that immutable fallback (`sandbox_factories.rs:1363-1376`). The shipped working-directory row remains a legacy admission (`inventory.rs:714-717`) and is mounted in the base patch (`cordis.patch.yml:170-171`), but native Bash never consumes it.

Reproduction: create a session in `/tmp/a`, use the Host working-directory operation to move it to `/tmp/b`, then run Bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. If the current directory is deleted, oracle `ensure` validates/recovers before spawn; candidate performs no such validation.

### 2. `BASH-ENV-BUILTINS` — major residual

Oracle shell environment collection supplies `DSH_HOME`, `DSH_SHELL=1`, normally `DSH_NODE_EXECUTABLE`, `DSH_SESSION_ID`, and `DSH_PROFILE`/`DSH_PROFILE_DIR`/`DSH_INSTALL_DIR` from `profileContext` before contributor overlays (`packages/shell/shell-env/src/index.ts:164-200`).

The Rust collector can represent every one of those facts (`shell-env/.../mod.rs:141-150`) and writes them when supplied (`mod.rs:334-362`). Launcher profile facts exist (`profile_context.rs:21-42`; `runtime_boot.rs:518-535`). But production Bash constructs `ExecutionFacts` with only `session_id` and hard-codes `profile: None` and `node_executable: None` (`sandbox_factories.rs:1991-1998`).

Reproduction: run `env | grep '^DSH_' | sort` through Bash in a launched profile. Oracle includes profile/install/Node facts; candidate omits them while retaining home/shell/session facts.

### 3. `BASH-SPILL-LOSS` — critical residual

Oracle captured streams carry optional `spillPath` (`packages/subprocess/subprocess/src/types.ts:21-29,123-132`); bash-local requests spill-capable collect mode for both streams (`packages/shell/bash-local/src/index.ts:157-166`) and final output propagates the path (`index.ts:56-63,370-382`). Oracle truncation text therefore names a complete output file when available (`tool-bash/src/render.ts:11-15`).

Candidate production uses `bash-sandbox`, not the separate spill-capable bash-local implementation. Production `OutputRead` has only `bytes/next_offset/lossy` (`subprocess/execution.rs:60-65`); `CollectedOutput` has only `text/truncated` (`bash-sandbox/.../mod.rs:663-668`); final collection drops everything else (`mod.rs:1295-1299`); `NormalizedShellResult::from_bash` hard-codes `stdout_spill: None` and `stderr_spill: None` (`sandbox_factories.rs:953-976`); job reads hard-code `spill_path: None` (`sandbox_factories.rs:1439-1458`). The candidate's separate bash-local collector does implement spill (`bash-local/process.rs:74-113,123-136`), but it is not the production executor mounted by the base/native rows.

Reproduction: emit more than `maxOutputBytes` on stdout or stderr. Oracle renders `[output truncated; full output: <path>]`; candidate renders `[output truncated; full output: (unavailable)]`, and no complete stream is recoverable.

### 4. `BASH-TIMEOUT-SCHEMA-TEXT` — major, partially fixed but residual narrowed

Fixed/narrowed at exact candidate:

- The default jobs composition now advertises the oracle timeout-promotion sentence verbatim.
- The foreground-only shape now advertises the oracle kill sentence.
- Bash `run_in_background` now uses the exact oracle sentence.
- The top-level `additionalProperties` member is no longer exposed in the model-facing parameter object.
- A boot test pins these exact request-schema strings (`u093a/mod.rs:483-497`).

Residual mismatch:

- Oracle foreground output `exitCode` is `integer|null` (`index.ts:471-475`); candidate remains `number|null` (`sandbox_factories.rs:853-858`).
- Oracle dynamically unregisters/re-registers foreground-only and job-backed tool definitions as `jobs` loads/unloads (`index.ts:583-601`). Candidate captures `jobs` once during plugin apply and creates one static registration (`sandbox_factories.rs:2252-2305`), so later jobs lifecycle changes cannot produce the oracle schema/behavior transition.

### 5. `BASH-NULL-EXIT-TEXT` — major residual

Oracle JavaScript interpolation prints null literally: a preparation timeout result with `exitCode: null` renders `[exit code: null]` (`render.ts:52-61`; production shape at `index.ts:365-381`). Candidate has the same production-reachable null shape (`sandbox_factories.rs:1755-1784`), but its renderer tests `as_i64() != Some(0)` and formats `unwrap_or_default()` (`sandbox_factories.rs:1174-1183`). Null therefore becomes `[exit code: 0]`, falsely reporting success for a process that never exited. `null-exit-oracle-diff.txt` shows the exact pure-renderer contrast.

## Static artifact guide

- `static-analysis.json` — mechanical predicates and blob continuity.
- `static-diff-check.txt` — blob hashes plus complete fleet56->candidate `sandbox_factories.rs` diff.
- `oracle-schema-comparison.json` — exact oracle/candidate schema-text comparison.
- `defects.json` — machine-readable defect records with reproduction steps.
- `matrix.json` — pass/fail matrix.
- `source-rust-4265dca/`, `source-oracle/` — numbered exact source excerpts.
- `commands.log`, `timestamps.txt` — principal commands and timing.
