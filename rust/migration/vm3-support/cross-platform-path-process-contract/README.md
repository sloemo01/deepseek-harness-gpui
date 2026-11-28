# Cross-platform path/process contract

Lane: `cross-platform-path-process-contract`  
Purpose: extract the TypeScript oracle's operating-system contract for paths, user-data locations, shell selection, process spawn/kill semantics, environment inheritance, and terminal behavior so Rust/GPUI implementation owners can validate parity without rediscovering it.

## Inputs and provenance

- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` when inspected.
- Read-only Rust target checkout: `/Users/devin/repos/deepseek-harness-gpui` at `0d376f500048e17aebc1cd098b1e34ea8d4f93a0` when inspected.
- No production implementation, manifest, lockfile, test, or original TypeScript file was modified.

## Artifacts

- `contract-matrix.json` — authoritative machine-readable validation matrix. Every row marks oracle facts as `verified-oracle`; recommendations are probes, not claims about current correctness.
- `contract-matrix.csv` — spreadsheet/diff-friendly projection of the same rows.
- `target-snapshot.json` — read-only observations of the Rust checkout at the inspected commit, separated into verified observations and inference/risk notes.
- `validate_contract_matrix.py` — self-contained artifact consistency checker. It validates matrix shape, citation line ranges, required needles, and CSV/JSON row parity; it does not build or run Rust code.

## Highest-risk oracle facts

1. **Children do not inherit credentials or harness facts implicitly.** `scrubbedParentEnv()` removes names matching `KEY|PASSWORD|SECRET|TOKEN` case-insensitively and all `DSH_*` names case-insensitively; explicit spawn environment entries are the only deliberate restoration path (`packages/subprocess/subprocess/src/index.ts:47-87`).
2. **Windows environment overrides are case-insensitive.** Explicit keys remove same-name inherited keys ignoring case; `undefined` is a tombstone (`packages/subprocess/subprocess-local/src/spawn.ts:36-54`).
3. **Harness home is one root, not platform XDG directories.** Precedence is explicit config, then nonblank `$DSH_HOME`, then `~/.dsh`; category paths are `$DSH_HOME/{config,data,state,cache,backup}` (`packages/util/home-paths/src/index.ts:124-214`). The category names are XDG-inspired but the contract does not place them in platform-specific XDG locations.
4. **POSIX fallback spawns are detached process groups; Windows uses hidden non-detached processes.** POSIX signalling targets `-pid`; Windows tree teardown uses `taskkill /PID <pid> /T /F` (`packages/subprocess/subprocess-local/src/spawn.ts:92-157`, `:462-481`).
5. **Managed range quiescence is stronger than direct-child exit.** Linux prefers user-systemd scopes, Windows ordinary processes prefer a private Job runner, and macOS/other unsupported platforms use a documented weaker fallback (`packages/subprocess/subprocess-local/src/index.ts:250-290`).
6. **Termination is TERM then KILL after `graceMs` at the common lifecycle layer, but Windows native owners treat either signal as immediate termination.** The public oracle comments explicitly say POSIX owners stage TERM before KILL while Windows owners terminate immediately (`packages/subprocess/subprocess-local/src/spawn.ts:1-8`, `:360-388`; `packages/subprocess/subprocess-local/src/windows-job.ts:95-127`).
7. **PowerShell and bash are different shell domains.** Bash commands use `bash -c`; PowerShell commands use a resolved executable with `-NoLogo -NoProfile -NonInteractive -Command` and a UTF-8 preamble, with Windows-specific executable probing and PowerShell 5.1 fallback (`packages/shell/bash-local/src/index.ts:187-189`; `packages/shell/pwsh-local/src/resolve.ts:21-79`; `packages/shell/pwsh-local/src/index.ts:193-195`).
8. **Terminal behavior is not ordinary pipes.** The terminal primitive owns node-pty allocation, foreground process groups, exact process identity, signals, output rendering, scrollback, and whole-session quiescence (`packages/subprocess/subprocess/src/index.ts:118-123`; `packages/subprocess/subprocess-local/src/terminal.ts:50-58`).
9. **Windows terminal signals are materially different.** SIGINT is delivered as a `\x03` input write; SIGTSTP and SIGHUP are unsupported; the shell pid is a pseudo process-group; Job/ConPTY behavior differs (`packages/subprocess/subprocess-local/src/terminal.ts:196-220`; `packages/subprocess/subprocess-local/src/windows-inspector.ts:85-133`).
10. **Desktop POSIX launches rehydrate a login-shell environment; Windows does not.** Windows GUI launches return the inherited environment unchanged, while POSIX probes the account login shell before `/bin/zsh`, `/bin/bash`, `/bin/sh`, excluding probe/session and launcher-owned variables (`apps/desktop/src/login-shell-environment.ts:61-69`, `:89-103`, `:163-185`).

## Rust target snapshot summary

The inspected Rust checkout is still an incomplete migration snapshot, so this lane does **not** score final parity. Verified observations and inference are separated in `target-snapshot.json`. The most important verified observations are:

- `rust/crates/util/home-paths/src/units/u075b/mod.rs:1-3`, `rust/crates/terminal/terminal-bash/src/units/u113c/mod.rs:1-3`, `rust/crates/shell/shell-env/src/units/u114a/mod.rs:1-3`, and `rust/crates/util/launch-environment/src/units/u078a/mod.rs:1-3` are placeholders at the inspected commit.
- `rust/crates/subprocess/subprocess-local/src/local.rs:17-19` explicitly describes the current local provider as unconfined; Unix stop requests kill the process group immediately and other platforms stop only the direct child.
- `rust/crates/subprocess/subprocess/src/execution.rs:109-122` defines `SpawnSpec.env` as explicit-only and `rust/crates/subprocess/subprocess-local/src/local.rs:30-43` clears the environment then installs that explicit map. This is not itself proof of a final product gap because another layer could supply a scrubbed base, but no such completed layer was verified in the placeholder crates above.
- `rust/crates/fs/fs-local/src/local.rs:32-85` already contains host filesystem display-path and canonicalization logic, but the oracle's platform-specific tilde and parent-traversal semantics still need explicit Windows/macOS/Linux probes.

## How to use the matrix

Prioritize rows in this order:

1. `ENV-*` and `PROC-*`: credential containment, termination, and process quiescence are security/correctness invariants.
2. `PATH-*`: user-data placement and filesystem identity affect every durable feature.
3. `SHELL-*` and `TERM-*`: model-visible behavior and cross-platform interactive semantics.
4. `PLAT-*`: platform inspection matrices that expose subtle differences rather than forcing false uniformity.

Each row's `target_probe` is a recommended validation case. Rows intentionally avoid prescribing Rust type names; implementation owners should map behavior to their owned scopes. A row is complete only when the probe passes on every platform in `platform_scope` or the implementation documents and enforces the oracle's platform-specific divergence.

## Verification performed here

- Read-only source extraction from the TypeScript oracle and Rust target checkouts listed above.
- `python3 -m py_compile validate_contract_matrix.py` was run only on this lane's owned Python artifact.
- `python3 validate_contract_matrix.py` was run; it validated 48 matrix rows across environment, paths, platform, process, shell, and terminal domains.
- `jq empty` was run on both JSON artifacts as a syntax check.
- No compilation, workspace-wide build, git mutation, or production-file edit was performed.
