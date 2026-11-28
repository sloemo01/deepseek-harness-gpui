# Cross-platform path/process lane

Status: fixed locally in commit `06d2ccbe336c8b913f03216dca221c95cdb6ad30` on branch `vm3rem4/cross-platform-path-process` (worktree `/Users/devin/dsh4-lane-cross-platform-path-process`). Not pushed; no PR opened.

Machine-readable details are in [`verification.json`](verification.json).

## Confirmed defects and fixes

1. **WTB-006 residual stale workspace binding** — `rebind_file_workspace` replaced the backend but left visible navigator rows/query, document preview contents, and `open_path_cell` authority pointed at the old workspace. Fixed in `rust/apps/dsh-gpui/src/main.rs` by atomically invalidating shell state, resetting preview content while preserving user preferences, rebinding the open target to the new root, and starting a fresh scan.
2. **Windows absolute paths misclassified** — `WorkspaceBackend::workspace_relative` converted `\` to `/` before absolute-path recognition. Fixed in `rust/apps/dsh-gpui/src/workspace_files.rs` by checking native absolute syntax first.
3. **File URL paths were not percent-decoded** — Rust `workspace_path_of` contained the no-op `.replace('%', "%")` instead of the oracle's per-segment `decodeURIComponent`. Fixed in `rust/crates/api/workspace-files/src/units/u008b/mod.rs` using the maintained `url` and `percent-encoding` crates, with regression coverage.

## Validation

- `cargo test -p dsh-api-workspace-files --lib`: 3 passed, including the new URL decoding regression.
- `cargo test -p dsh-subprocess-win32-process -p dsh-subprocess-subprocess-local -p dsh-util-home-paths -p dsh-fs-fs-local --lib`: 9/9, 48/48, 21/21, and 4/4 passed respectively.
- `rustfmt --edition 2024 --check` passed for all edited Rust files.
- `git diff --check` passed before commit.
- Temporary Cargo target `/tmp/dsh4-cross-platform-path-process-target` was deleted.

No GPUI binary cargo check was run because shared-VM free disk fell to roughly 1–2 GiB during parallel lane builds; the lane instruction forbade broad full-repo builds. Native Windows FFI execution was impossible on this macOS VM.

## f8938518b0 recheck

Read-only inspection of `f8938518b0aef7fad1ef40e23f1ceb00ab0d680c` in `/Users/devin/repos/deepseek-harness-gpui` shows all three defects still present there; they are not af0cacb860-only. The lane branch intentionally remains based on `af0cacb860` for orchestrator integration. No vm4 backend/service composition was duplicated; the desktop-disconnected P0 composition target remains vm4-owned.
