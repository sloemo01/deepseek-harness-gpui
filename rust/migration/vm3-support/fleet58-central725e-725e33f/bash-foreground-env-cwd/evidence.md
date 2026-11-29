# fleet58 `bash-foreground-env-cwd` evidence

Candidate under validation: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`gpui-rust-rewrite` direct central snapshot). TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged from fleet57).

This lane revalidates foreground Bash cwd/ensure, managed environment facts, truncation/spill, timeout promotion, and oracle-visible text. All Rust source evidence was read with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` or exact blob comparison, never the mutable parent checkout. Numbered exact excerpts are in `source-rust-725e33f/`; oracle excerpts are in `source-oracle/`.

## Binary/runtime freshness

Manifest `build-manifest.copy.json` names exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built at `2026-11-29T14:26:27.184922+00:00`.

- `dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size `62089632`, mtime `2026-11-29T14:26:26.971022Z`; matches manifest.
- `dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size `60798768`, mtime `2026-11-29T14:26:27.045220Z`; matches manifest.

Machine-readable verification is in `binary-verification-both.json`. The lane verified `dsh` again immediately before launch at `2026-11-29T14:42:52.692750Z`, acquired `/tmp/dsh58-runtime-lock` at `2026-11-29T14:43:10.667050Z` after waiting 17.97s without stealing foreign locks, launched exact binary `/Users/devin/dsh-fleet58-runtime/dsh` as desktop-host at `2026-11-29T14:43:10.668163Z`, reached ready at `2026-11-29T14:43:22.344312Z`, completed collection at `2026-11-29T14:43:26.367272Z`, released the lock, killed the process tree, and cleaned lane temp state. This was a headless RPC probe, so no GUI screenshot exists; `runtime-postanalysis.json` records the exact timing and cleanup facts. The NVIDIA credential itself was independently validated with a sanitized 200-response preflight (`nvidia-credential-preflight.json`); no secret value is recorded.

## What changed since fleet57 in this lane

`fleet57-to-candidate-changed-files.txt` lists 40 changed files. No decisive foreground-Bash implementation file changed:

- `rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs` is byte-identical to the fleet57 candidate blob (`92171bf61b917ebd007d7259f3cea9c9af332c10`).
- `bash-sandbox`, integrated `subprocess` execution, `shell-env`, `bash-local`, `core/agent/live.rs`, `inventory.rs`, `profile_context.rs`, and the base patch are also byte-identical (`static-analysis.json` / `static-diff-check.txt`).
- `rust/apps/dsh/src/runtime_boot.rs` changed only to pass `deepseekAuth` into the agent-plane bridge.
- `rust/crates/boot/app-boot/src/units/u093a/mod.rs` changed only by adding `mod deepseek_auth_bridge;`, shifting the schema boot test one line.

The complete lane-adjacent diffs are in `post-fleet57-lane-adjacent-diffs.txt`. Thus fleet57 conclusions were not blindly copied: the decisive implementation was mechanically compared at exact candidate and found unchanged, while the actually changed adjacent files were inspected and ruled out for this lane.

## Exact runtime confirmation

The completed desktop-host RPC probe used NVIDIA NIM (`nvidia/nemotron-3.5-bolt-e4b`; profile override recorded in `runtime-logs/profile-patch.yml`) and observed exactly one Bash call (`runtime-logs/bash-calls-results.json`). The model ran the requested byte-truncation/environment command verbatim. Durable result seq 18 shows:

- `PWD=/private/tmp/dsh58-bashprobe-ewe1ee73/workspace`, matching the launch workspace `/tmp/dsh58-bashprobe-ewe1ee73/workspace` after macOS `/tmp` -> `/private/tmp` canonicalization. This confirms only initial cwd behavior; it does not test the missing working-directory projection/ensure path.
- managed variables exactly `DSH_HOME`, `DSH_SESSION_ID`, and `DSH_SHELL`; `DSH_PROFILE`, `DSH_PROFILE_DIR`, `DSH_INSTALL_DIR`, and `DSH_NODE_EXECUTABLE` are absent, confirming `BASH-ENV-BUILTINS`.
- `[output truncated; full output: (unavailable)]`, confirming `BASH-SPILL-LOSS`.

The durable `request/header` (`runtime-logs/bash-tool-runtime-schema.json`) proves the runtime Bash request schema has the oracle promotion timeout sentence, the exact oracle Bash `run_in_background` sentence, no top-level `additionalProperties`, and the initial jobs-composed conditional surface. Runtime schema evidence does not resolve the static output `integer` mismatch or dynamic registration gap. `runtime-logs-attempt1-model-misrouted/` preserves an initial exact-binary attempt that lacked the agent-default-model override and therefore routed to uncredentialed `deepseek-official`; it is probe harness evidence only and is superseded by the completed NVIDIA run.

## Defect matrix summary

| Row | Surface | Result |
| --- | --- | --- |
| FG-CWD-01 | cwd fallback/current projection/ensure | **FAIL static; residual** |
| FG-CWD-02 | relative workdir join mechanics for a fixed cwd | pass static |
| FG-ENV-01 | `DSH_HOME`/`DSH_SHELL`/`DSH_SESSION_ID` | partial pass static/runtime-confirmed |
| FG-ENV-02 | profile/install/Node managed facts | **FAIL static/runtime-confirmed; residual** |
| FG-SPILL-01 | bounded in-memory tail mechanics | pass static |
| FG-SPILL-02 | complete-output spill path/file | **FAIL static/runtime-confirmed; residual** |
| FG-TEXT-01 | ordinary stdout/stderr/no-output/marker order | pass static except null edge |
| FG-TEXT-02 | timeout/background/output schema oracle text | **FAIL static; request-schema fixes runtime-confirmed, residual unchanged** |
| FG-TEXT-03 | null exitCode oracle text | **FAIL static; residual** |
| FG-PROMOTE-01 | timeout promotion control flow | pass static with schema/text residuals |
| FG-RUNTIME-01 | end-to-end runtime probe | **completed; confirms schema fixes plus env/spill defects and canonical cwd** |

Machine-readable rows are in `matrix.json`; full defect records and reproduction steps are in `defects.json`.

## Defect evidence details

### 1. `BASH-CWD-PROJECTION` — critical residual

Oracle `tool-bash` injects `workingDirectory` (`packages/shell/tool-bash/src/index.ts:36`), awaits `ctx.workingDirectory.ensure(exec.agent, exec.signal)` before constructing the shell request (`index.ts:534-535`), and resolves relative overrides against that ensured current directory (`index.ts:176-183`). Oracle `ensure` reads the projection and validates/recovering-commits the original directory when needed (`packages/session/working-directory/src/index.ts:155-188`).

The candidate production factory requires only `tools`, `shell`, `systemPrompt`, `shellEnv`, and `sandboxPolicy` (`sandbox_factories.rs:697-708`); the string `workingDirectory`/`working_directory` is absent from the file. It derives cwd once per call from `agent.header().cwd` or `policy.workspace_root` (`sandbox_factories.rs:1984-1990`), while `agent.header()` is explicitly the immutable session-header snapshot (`rust/crates/core/agent/src/live.rs:468-471`). The relative join itself is mechanically correct for a fixed fallback (`sandbox_factories.rs:1363-1376`), but there is no projection read and no ensure. `working-directory` remains only a legacy admission (`inventory.rs:714-717`) mounted in the base patch (`cordis.patch.yml:170-171`).

Reproduction: create a session in `/tmp/a`, use the Host working-directory operation to move it to `/tmp/b`, then run Bash `pwd` without `workdir`. Oracle prints `/tmp/b`; candidate remains anchored at `/tmp/a`. If the current directory is deleted, oracle `ensure` validates/recovers before spawn; candidate never performs that validation.

Classification: **residual** from fleet45/fleet57; decisive file byte-identical at exact candidate.

### 2. `BASH-ENV-BUILTINS` — major residual

Oracle shell environment collection supplies `DSH_HOME`, `DSH_SHELL=1`, normally `DSH_NODE_EXECUTABLE`, `DSH_SESSION_ID`, and `DSH_PROFILE`/`DSH_PROFILE_DIR`/`DSH_INSTALL_DIR` from `profileContext` before contributor overlays (`packages/shell/shell-env/src/index.ts:164-200`).

The Rust collector can represent every one of those facts (`shell-env/.../mod.rs:141-150`) and writes them when supplied (`mod.rs:334-362`). Launcher profile facts exist (`profile_context.rs:21-42`; `runtime_boot.rs:518-535`). But production Bash constructs `ExecutionFacts` with only `session_id` and hard-codes `profile: None` and `node_executable: None` (`sandbox_factories.rs:1991-1998`).

Reproduction: run `env | grep '^DSH_' | sort` through Bash in a launched profile. Oracle includes profile/install/Node facts; candidate omits them while retaining home/shell/session facts.

Classification: **residual**. `runtime_boot.rs` changed after fleet57 only for DeepSeek auth bridge wiring, not shell facts.

### 3. `BASH-SPILL-LOSS` — critical residual

Oracle captured streams carry optional `spillPath` (`packages/subprocess/subprocess/src/types.ts:21-29,123-132`); bash-local requests spill-capable collect mode for both streams (`packages/shell/bash-local/src/index.ts:157-166`) and final output propagates the path (`index.ts:56-63,370-382`). Oracle truncation text therefore names a complete output file when available (`tool-bash/src/render.ts:11-15`).

Candidate production uses `bash-sandbox`, not the separate spill-capable bash-local implementation. Production `OutputRead` has only `bytes/next_offset/lossy` (`subprocess/execution.rs:60-65`); `CollectedOutput` has only `text/truncated` (`bash-sandbox/.../mod.rs:663-668`); final collection drops everything else (`mod.rs:1295-1299`); `NormalizedShellResult::from_bash` hard-codes `stdout_spill: None` and `stderr_spill: None` (`sandbox_factories.rs:953-976`); job reads hard-code `spill_path: None` (`sandbox_factories.rs:1439-1458`). The separate bash-local collector implements spill (`bash-local/process.rs:74-113,123-136`), but it is not the production executor mounted by the base/native rows.

Reproduction: emit more than `maxOutputBytes` on stdout or stderr. Oracle renders `[output truncated; full output: <path>]`; candidate renders `[output truncated; full output: (unavailable)]`, and no complete stream is recoverable.

Classification: **residual**; all decisive production blobs are byte-identical to fleet57.

### 4. `BASH-TIMEOUT-SCHEMA-TEXT` — major, partially fixed before fleet57 but residual unchanged

Fixed/narrowed already present at exact candidate:

- The default jobs composition advertises the oracle timeout-promotion sentence verbatim (`sandbox_factories.rs:786-790`, selected at `2169-2173`).
- The foreground-only shape advertises the oracle kill sentence.
- Bash `run_in_background` uses the exact oracle sentence (`sandbox_factories.rs:791-794`).
- The model-facing Bash parameter object is reconstructed without top-level `additionalProperties` (`sandbox_factories.rs:2174-2186`), with a boot assertion at `u093a/mod.rs:489`.
- `run_in_background` is removed when no jobs service exists at initial plugin apply (`sandbox_factories.rs:2174-2186`).

Residual mismatch:

- Oracle foreground output `exitCode` is `integer|null` (`packages/shell/tool-bash/src/index.ts:471-475`); candidate remains `number|null` (`sandbox_factories.rs:853-858`).
- Oracle dynamically unregisters/re-registers foreground-only and job-backed tool definitions as `jobs` loads/unloads (`index.ts:583-601`). Candidate captures `jobs` once during plugin apply and creates one static registration (`sandbox_factories.rs:2252-2305`), so later jobs lifecycle changes cannot produce the oracle schema/behavior transition.

Classification: **partially fixed before fleet57; residual unchanged at 725e33f** because `sandbox_factories.rs` is byte-identical.

### 5. `BASH-NULL-EXIT-TEXT` — major residual

Oracle JavaScript interpolation prints null literally: a preparation timeout result with `exitCode: null` renders `[exit code: null]` (`render.ts:52-61`; production shape at `index.ts:365-381`). Candidate has the same production-reachable null shape (`sandbox_factories.rs:1755-1784`), but its renderer tests `as_i64() != Some(0)` and formats `unwrap_or_default()` (`sandbox_factories.rs:1174-1183`). Null therefore becomes `[exit code: 0]`, falsely reporting success for a process that never exited. `null-exit-oracle-diff.txt` shows the exact pure-renderer contrast.

Classification: **residual**.

## Static artifact guide

- `static-analysis.json` — mechanical predicates and blob continuity.
- `static-diff-check.txt` — blob hashes plus complete fleet57->candidate `sandbox_factories.rs` diff (empty because the blob is identical).
- `post-fleet57-lane-adjacent-diffs.txt` — complete diffs for the two lane-adjacent files that did change.
- `oracle-schema-comparison.json` — exact oracle/candidate schema-text comparison.
- `mechanical-oracle-comparison.json` — executable predicate comparison produced by `compare_oracle.py`.
- `runtime-postanalysis.json` — canonicalized runtime pwd, timing, cleanup, and runtime confirmation facts.
- `defects.json` — machine-readable defect records with reproduction steps.
- `matrix.json` — pass/fail matrix.
- `source-rust-725e33f/`, `source-oracle/` — numbered exact source excerpts.
- `commands.log`, `timestamps.txt` — principal commands and timing.
