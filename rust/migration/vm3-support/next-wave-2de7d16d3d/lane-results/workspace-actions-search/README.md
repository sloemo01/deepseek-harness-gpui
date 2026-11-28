# Lane: workspace actions and remote search

## Result

Status: `fix-committed`

The lane verified the register against the TypeScript oracle and current Rust baselines, confirmed the still-present isolated defects, implemented a production fix, rebased it onto final central `2e24373669`, validated the touched app crate with focused checks, and committed the result locally.

- Branch: `vm3rem/workspace-actions-search`
- Commit: `e7b1a8f214ba3c9c965fc604312bebee3c6501cc`
- Commit subject: `Integrate workspace row actions and remote search`
- Baseline/parent: `2e24373669f164d0503e9774c7786988497bb5d6`
- Worktree: `/Users/devin/dsh-lane-workspace-actions-search`
- Production file changed: `rust/apps/dsh-gpui/src/main.rs` only
- Push/PR: none, as instructed

## Confirmed defects

### WTB-004: workspace row archive/pin/rename intents did not reach Host mutations

Confirmed at original `2de7d16d3d`, intermediate `3e49246a50`, and final `2e24373669`. The app still used legacy u163a (`main.rs:112` in post-merge baselines), and archive requests were explicitly ignored (`main.rs:973`). Pin/rename/unarchive mutation paths were absent from the shell integration.

### WTB-005: workspace search was local-only

Confirmed at original `2de7d16d3d`, intermediate `3e49246a50`, and final `2e24373669`. `search_workspace_sessions` at post-merge `main.rs:2938` filtered `workspace_snapshot.flat` by lowercased title/id/cwd rather than invoking Host-backed `sessions.search`.

### WTB-003 disposition

The original core grouping/add-workspace defects were not re-confirmed in post-merge central baselines: grouping projection already existed, new sessions already received workspace identity, and Add Workspace already used picker/create/start-session. The remaining oracle parity gap addressed by the lane was integration of the fuller u165c browser behavior, including manual ordering. During implementation, one lane integration defect was found and corrected before commit: initial manual-order transitions must pass derived active session orders, as oracle does, rather than stale persisted orders.

## Fix committed

Commit `e7b1a8f214ba3c9c965fc604312bebee3c6501cc` makes these production changes in `rust/apps/dsh-gpui/src/main.rs`:

- Replaces legacy u163a shell integration with the fuller u165c workspace browser and snapshot (`workspace_browser_snapshot`, final line 436).
- Integrates u163c rename and archive-confirmation overlays as root deferred modal children (final lines 6219-6220).
- Wires u165c browser events in the shell subscription (final lines 960-1050).
- Implements Host-backed remote search through `ClientSessions::search` with cancellation tokens and stale-query/result protection (final line 3069).
- Implements direct archive/unarchive through `ClientWorkspaceModel` mutations (final lines 3104 and 3171).
- Parses Host `workspace/session-active` refusal details and opens the archive confirmation dialog; confirmation retries with stop-activity enabled (final lines 481 and 3104).
- Implements pin/unpin through workspace mutations and reconciles manual pin ordering (final line 3193).
- Implements rename through retained session reference readiness followed by `Session::rename`, matching oracle semantics (final line 3260).
- Implements workspace drag ordering insertion and account-key retention handling (final lines 1003 and 3290).
- Computes derived active session orders for manual-order transitions using u165c ordering helpers, matching oracle behavior (final line 2963; event uses at 991 and 1048).
- Uses `replace_snapshot` rather than mutating a stale browser projection (final line 6098).

The final patch is in `fix.diff` (815 lines).

## Evidence and validation

Artifacts in this directory:

- `reproduction-evidence.md`: original baseline evidence at `2de7d16d3d`, preserved.
- `post-merge-validation.md`: static re-checks at `3e49246a50` and `2e24373669`, oracle comparison, final validation summary, limitations.
- `fix.diff`: final production diff from `2e24373669` to lane commit.
- `cargo-check-final.log`: final focused compile validation.
- `cargo-fmt-check.log`: final formatting validation.
- `cargo-check.log` and `cargo-check-postmerge.log`: earlier compile evidence across implementation/rebase.
- `ui-workspace-test.log`: attempted focused package test and its pre-existing compile blocker.

Validation results:

1. `CARGO_TARGET_DIR=/tmp/dsh-wtb-target cargo check -p dsh-gpui` — `exit:0`, finished in 3.69s. This is the directly touched app crate.
2. `cargo fmt --manifest-path rust/apps/dsh-gpui/Cargo.toml -- --check` — `exit:0`.
3. `CARGO_TARGET_DIR=/tmp/dsh-wtb-target cargo test -p dsh-client-ui-workspace --lib` — `exit:101`; compilation of test-only code failed before tests ran due two E0373 closure lifetime errors in `crates/client/ui-workspace/src/units/u163c/derived.rs`. That file is unchanged by this lane, so this is a pre-existing validation blocker rather than a lane regression.

No broad full-repo build or test suite was run, per disk constraint. Temporary build artifacts were removed: `/tmp/dsh-wtb-target` was deleted and lane `rust/target` is absent.

## Known limitations

- Archive success does not yet implement oracle undo/show-archived toast workflow.
- Context-menu actions beyond the confirmed direct row mutations remain outside this isolated fix.
- Clearing a search does not send a distinct cancellation intent to an already in-flight Host request because u165c does not emit one; stale results are ignored and later non-empty searches cancel prior requests.
- Browser statuses/panel-active data remain limited as before.
- No live Host/GUI runtime smoke was performed; validation is static oracle comparison plus focused compile/format checks.
