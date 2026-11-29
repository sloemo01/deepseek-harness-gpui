# workspace-ownership-relaunch evidence

Branch: `vm3rem26/workspace-ownership-relaunch`
Commit: `3a4fc0a7901094df0c008c5a00e183ee40b9a8bd` (`3a4fc0a79`, pushed to origin)
Base: `923a1c3eb989033c26eb65bc87fecdb5573b8b0f`
Central checked: `b1d60b2a4`

## Central/oracle verification

- Central `b1d60b2a4` still had no GPUI `dsh.sessions.current` restore implementation and no post-error live-agent race recovery in `rust/crates/api/session-controller/src/units/u002/agent.rs`; this lane does not duplicate central browser-only `browser_app.rs` workspace creation changes.
- Oracle selection persistence: `/Users/devin/repos/deepseek-harness/packages/client/ui-workspace/src/client/navigation.ts:176` persists `dsh.sessions.current`.
- Oracle restore/blank semantics: same file lines 288 and 474-492 restore nonblank or ungrouped blank sessions directly, but workspace-member blanks through `restoreBlank` only while membership/cwd/archive state agrees.
- Oracle ownership race semantics: `/Users/devin/repos/deepseek-harness/packages/api/session-controller/src/agent.ts:194-200` re-checks the live registry after activation failure before surfacing `SessionAlreadyOwnedError` as writer-held; lines 375ff similarly recurse/mint for blank claims.

## Implementation

- `rust/apps/dsh-gpui/src/main.rs:1041-1088` adds a file-backed browser-localStorage equivalent and durable `MainSelection` snapshot under `dsh.sessions.current`.
- `rust/apps/dsh-gpui/src/main.rs:1569` writes the active session/subagent selection whenever session runtime installation succeeds.
- `rust/apps/dsh-gpui/src/main.rs:2047-2076` implements oracle startup restore classification: direct saved nonblank or ungrouped blank selection; workspace blank restoration only for exact cwd, current membership, and non-archived rows.
- `rust/apps/dsh-gpui/src/main.rs:2096-2146` implements oracle `restoreBlank`: refresh projections, reuse recorded `agentPreset`, retry without it only for `agent-preset/not-found` or `agent-preset/invalid`.
- `rust/apps/dsh-gpui/src/main.rs:19631` creates `client-local-storage.json`; `19747` shares the same file-backed storage object with terminal state to avoid independent whole-file maps overwriting one another.
- `rust/apps/dsh-gpui/src/main.rs:19795-19853` uses saved startup selection before the old recent-workspace/New Session fallback.
- `rust/crates/api/session-controller/src/units/u002/agent.rs:279-312` and `314-335` now re-check ownership after resume success/failure; `465-483` implements the oracle raced-live-agent result and preserves subagent ownership errors.
- Focused startup tests are at `rust/apps/dsh-gpui/src/main.rs:20358-20425`.
- Focused ownership regression test is at `rust/crates/api/session-controller/src/units/u002/live.rs:1774`.

## Validation performed

- `cargo check -p dsh-api-session-controller -p dsh-gpui` from `rust/`: PASS before final focused test additions; this covered the production implementation in both edited crates.
- `cargo test -p dsh-api-session-controller resolve_returns_the_agent_that_won_a_resume_write_race --lib`: PASS, 1 passed / 0 failed.
- `rustfmt --edition 2024 --check rust/apps/dsh-gpui/src/main.rs rust/crates/api/session-controller/src/units/u002/agent.rs rust/crates/api/session-controller/src/units/u002/live.rs`: PASS.
- Central static comparison above: PASS; no central browser-only code copied.

## Validation interrupted/blocked

- `cargo test -p dsh-gpui startup_saved --bin dsh-gpui` was started with `CARGO_INCREMENTAL=0`, zero debuginfo, and external `/tmp/dsh26-workspace-target`, but was interrupted by the disk-pressure checkpoint before reaching the final `dsh-gpui` crate. It had compiled many dependencies without source errors. The external target and worktree target directories were deleted immediately afterward.
- No live relaunch/runtime screenshot validation was performed in this lane pass.

## Residual risks / defects not claimed fixed

- GPUI startup unit tests are committed but not yet executed to completion because of disk pressure.
- Actual relaunch behavior remains runtime-unproven.
- Subagent-target restoration is retained in the durable schema but the lane did not implement or validate a separate subagent-view restore path.
- Cross-process/orphaned writer ownership remains `session/writer-held` by design; the fix only handles same-process races where a live agent won.
