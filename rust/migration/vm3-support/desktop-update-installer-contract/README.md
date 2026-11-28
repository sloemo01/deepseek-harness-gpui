# Desktop update/installer contract lane

Lane: `desktop-update-installer-contract`  
Scope: extraction of the TypeScript/Electron oracle contract for desktop update, install, launch, restart, version/channel, signing, packaging, migration, and failure/recovery behavior, plus a smoke matrix and platform risk report for the Rust/GPUI rewrite.

This lane is intentionally disjoint from `launch-packaging-validation`: it does **not** re-run broad CLI/launch validation. It is a contract and acceptance-evidence extraction focused on update/installer behavior.

## Artifacts

- `desktop-update-installer-contract.json` — machine-readable oracle contract entries with exact citations and migration implications.
- `smoke-matrix.csv` — release-oriented smoke/qualification matrix by platform, including fault-injection and operator-only cases.
- `platform-risk-report.json` — current Rust/GPUI verified facts, inference-labelled platform risks, and oracle open qualification gaps.
- `validate_desktop_contract.py` — self-contained static sentinel validator for oracle presence and current Rust gaps.
- `validation-report.json` — output produced by that validator in this workspace.

## Fact discipline

`verified` means directly observed in cited source/docs during this lane. It does **not** mean the subagent executed packaging, an installer, a signed update, or a live service flow. `inference` is used only for risk conclusions derived from those verified facts. No compilation or broad build was run.

## Critical extraction conclusions

1. The oracle update lifecycle is not “check then install.” It is a version-bound state machine: quiet coalesced checks, explicit download authorization, verification/readiness, a separate install/restart confirmation, task inspection, admission locking, drain, clean Host teardown, then `quitAndInstall` handoff.
2. The Windows installer’s central safety contract is sibling `.new-<guid>` extraction, `.old-<guid>` backup, bounded rename retries, restoration on failure, and durable extraction/directory diagnostics. Power-loss residue is explicitly possible.
3. Mandatory update policy is fail-closed. Only a fresh valid no-force response clears a known block; transport, JSON, authentication and protocol failures retain it.
4. Channel switching is transactional: persist first, invalidate stale generations, settle and retire the old target/cache, then check the new feed. Cleanup failure suspends updates.
5. Failure recovery is part of the feature. Install failure after Host shutdown must restore the Host and reload boot state; fatal recovery, bounded diagnostics, and cross-restart update journals are required evidence surfaces.
6. The current Rust/GPUI checkout has no implemented desktop update/installer contract: generated desktop crates are placeholders, binaries are `0.0.0`/`publish=false`, desktop-host is Unix-gated, update-tasks is a false-returning stub, and no updater integration was found in `dsh-gpui` by static scan.

## Highest-priority smoke blockers

Before claiming parity, the Rust rewrite needs at minimum:

- SMK-UPD-010 through SMK-UPD-013: real task detection, admission locking, graceful teardown, and install-failure Host restoration.
- SMK-INS-001 through SMK-INS-007 on Windows: path validation, running-process behavior, staged rollback, extraction diagnostics, restart-status isolation, and uninstall protection.
- SMK-POL-001 through SMK-POL-003: fail-closed mandatory policy and input/plugin blocking.
- SMK-CHN-001 and SMK-CHN-002: settings persistence and transactional channel retirement.
- Platform packaging evidence for signed macOS ZIP/DMG lanes and signed Windows installer artifacts.

## Oracle qualification gaps inherited by any rewrite

The oracle itself still marks signed installed-upgrade/restart/data-retention qualification, live policy-service integration, some notification/focus behavior, and installed-upgrade disk-pressure cases as open. These are recorded in `platform-risk-report.json`; do not convert them into passing claims without operator evidence.
