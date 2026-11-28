# Post-merge baseline validation

## Baselines compared

- Original baseline: `/Users/devin/dsh-main-2de7` at `2de7d16d3d19438955e0dcc1b713f49cf266c4b7`; original evidence is preserved in `reproduction-evidence.md`.
- Intermediate post-merge baseline: `/Users/devin/dsh-main-3e492` at `3e49246a50e10651a1e3444c3a977719dcd70068`.
- Final current baseline: `/Users/devin/dsh-main-2e243` at `2e24373669f164d0503e9774c7786988497bb5d6`.

The two read-only post-merge checkouts were inspected only; they were not edited.

## Static defect re-check

The same lane defects remain in both post-merge central baselines:

| Check | `3e49246a50` | `2e24373669` |
| --- | --- | --- |
| `main.rs` still imports the legacy u163a browser | yes, line 112 | yes, line 112 |
| archive row intent is ignored | yes, line 973 matches `ArchivedSessionRequested(_)` in a no-op arm | yes, line 973 |
| search implementation is local-only | yes, `fn search_workspace_sessions` at line 2938 filters `workspace_snapshot.flat` | yes, same lines |
| u165c browser integration in `main.rs` | no | no |

WTB-003's originally registered core grouping/add-workspace issues were not re-confirmed as current central defects: both post-merge baselines already project workspace groups, pass workspace identity into new-session creation, and implement Add Workspace through directory picker + workspace creation + session start. The remaining grouping-related gap validated against the oracle is behavioral parity around the fuller u165c browser and manual-order seeding. Oracle evidence:

- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1082` passes derived `activeSessionOrders` to `setSessionOrder`.
- `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx:1303` passes derived `activeSessionOrders` to `setOrderBy`.
- `packages/client/ui-workspace/src/client/index.ts:182` calls Host-backed `sessions.search(query, signal)`.
- `packages/client/ui-workspace/src/client/index.ts:225` renames through a retained ready session binding.
- `packages/client/ui-workspace/src/client/index.ts:261-279` archives directly, parses active-work refusal, and stop-and-archives after confirmation.
- `packages/client/ui-workspace/src/client/index.ts:449` identifies active archive refusal through `workspace/session-active` details.

## Lane final state

- Branch: `vm3rem/workspace-actions-search`
- Final commit: `e7b1a8f214ba3c9c965fc604312bebee3c6501cc` (`Integrate workspace row actions and remote search`)
- Parent/baseline: `2e24373669f164d0503e9774c7786988497bb5d6`
- Production files changed by the lane: `rust/apps/dsh-gpui/src/main.rs` only
- Final patch: `fix.diff`

The branch was rebased onto final central `2e24373669`; rebase completed cleanly. The working tree was clean after the amend. No push or PR was performed.

## Focused validation already run

1. `CARGO_TARGET_DIR=/tmp/dsh-wtb-target cargo check -p dsh-gpui` from `rust/`
   - final log: `cargo-check-final.log`
   - result: `exit:0`, finished in 3.69s
   - warnings: 30 pre-existing/compiler warnings; no errors
2. `cargo fmt --manifest-path rust/apps/dsh-gpui/Cargo.toml -- --check`
   - final log: `cargo-fmt-check.log`
   - result: `exit:0`
3. `CARGO_TARGET_DIR=/tmp/dsh-wtb-target cargo test -p dsh-client-ui-workspace --lib`
   - log: `ui-workspace-test.log`
   - result: `exit:101` before tests ran because test-only code in unchanged `crates/client/ui-workspace/src/units/u163c/derived.rs` has two E0373 closure lifetime compile errors.
   - lane relevance: the lane diff does not modify `dsh-client-ui-workspace`; `git diff 2e24373669..HEAD -- crates/client/ui-workspace/src/units/u163c/derived.rs` is empty. This is a pre-existing validation blocker, not a regression introduced by the lane.

No broad workspace build was run. `/tmp/dsh-wtb-target` and the lane `rust/target` directory were removed after validation; final inspection confirmed `rust/target` absent in the lane worktree.

## Known limitations of the lane fix

- Archive success currently removes/hides the row and surfaces failures through the existing runtime error path, but does not implement the oracle's full undo/show-archived toast workflow.
- Row context-menu parity, copy-session-id, fork, and workspace rename/delete actions remain outside the confirmed isolated defect fixed here.
- Clearing a non-empty search resets u165c search state and causes stale responses to be ignored, but u165c does not emit a separate cancellation intent for the already in-flight Host request; a later non-empty query cancels it. This is a resource-use limitation, not a stale-result correctness issue.
- The shell still renders the workspace browser only in the expanded sidebar branch, so u165c rail-mode behavior is not used.
- Browser snapshot `statuses` remains empty and `panel_active` remains false, matching prior integration data limitations rather than the confirmed lane defects.
