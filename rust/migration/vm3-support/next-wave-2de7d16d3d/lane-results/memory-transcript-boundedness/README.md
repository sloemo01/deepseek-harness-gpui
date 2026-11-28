# memory-transcript-boundedness lane

## Scope and baselines

- Original central baseline: `/Users/devin/dsh-main-2de7` at `2de7d16d3d19438955e0dcc1b713f49cf266c4b7`.
- Post-vm4 central baseline re-check: `/Users/devin/dsh-main-3e492` at `3e49246a50e10651a1e3444c3a977719dcd70068`.
- vm4 comparison: `/Users/devin/dsh-vm4-9a2c28a3` at `9a2c28a3` (same broad runtime-copy pattern; no competing fix found).
- Oracle comparison: `/Users/devin/repos/deepseek-harness`.
- Lane branch/worktree: `vm3rem/memory-transcript-boundedness` at `/Users/devin/dsh-lane-memory-transcript-boundedness`, rebased onto `origin/gpui-rust-rewrite` (`3e49246a50`).

## Verification findings

### TS2RUST-FE4A6A311B-007 — not reproduced as the originally registered defect

The current Rust implementation is not an unbounded static mark list. `rust/crates/client/ui-chat/src/units/u115a/turn_navigator.rs` implements fixed-pitch virtualization:

- `virtual_turn_marks` at lines 148-184 computes only viewport plus overscan marks.
- Its unit test at lines 341-347 uses 500 turns and asserts fewer than 30 materialized marks.
- `rust/crates/client/ui-chat/src/units/u115a/view.rs` lines 1562-1627 render only those marks inside a virtual total-height scroller.

Residual note: the item *data* array still scales with the number of turns (`merge_turn_rail_items`, turn_navigator.rs lines 84-124), but the registered rendering defect (unbounded static list rather than virtualized imperative rail) is fixed in both inspected baselines.

### SP-005 — still confirmed in the native production transcript adapter

`Row::TurnTail` exists in `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` lines 67-71 and is rendered at lines 592-595, but no construction site exists in the production `browser_rows_*` projection. The GPUI shell imports only this simplified projection at `rust/apps/dsh-gpui/src/main.rs` line 44. The richer canonical turn-tail implementation remains in `u115a/view.rs` (for example lines 1078-1136 and 1402), but that view is not used by `dsh-gpui`. This lane did not attempt the product-surface integration because it is not an isolated memory-boundedness fix.

### Whole-app long-session memory — still only partially bounded

Concrete unbounded structures confirmed in both `2de7d16d3d` and `3e49246a50`:

1. `rust/apps/dsh-gpui/src/main.rs` line 171: `ChatRuntime.entries: Vec<api::SessionEventLikeEntry>` retains a second raw copy of the session event window.
2. `rust/apps/dsh-gpui/src/main.rs` lines 291-313: every poll clones `source.snapshot().entries` and `replace_entries` rebuilds the complete browser assembler.
3. `rust/apps/dsh-gpui/src/main.rs` lines 244-246 and 5704: `central_events()` reclones/maps every retained entry for the central workflow engine.
4. `rust/crates/api/session-controller/src/units/u003/events.rs` lines 107-113 and 201-205: `MutableSessionEventSource` appends into one `Vec` with no intrinsic live tail bound. Oracle comparison shows the same general ownership model in TypeScript, so this is not a simple local conversion regression; eviction depends on higher-level paging/retention behavior.
5. `rust/crates/client/ui-chat/src/browser.rs` lines 384-393 and 1071-1112: `BrowserTranscriptSnapshot.rows` is a complete transcript vector, so assembler state grows with the loaded/live transcript window.
6. `rust/crates/client/central-workflows/src/engine.rs` lines 109-115 and 182-188: `CentralConversationEngine.inputs` retains events by sequence without eviction.

The isolated production defect fixed here was narrower and concrete: even though the shell already had a nominal 256-row/1MiB residency cap, `browser_rows_within` first materialized every display row for the entire transcript and the shell discarded only afterwards. Thus render-pass memory still grew linearly with transcript length.

## Fix committed

Commit: `08b6924fe363be64c8873fc6500c97b6083fce92` (`Bound native transcript row projection`) on `vm3rem/memory-transcript-boundedness`, rebased onto `3e49246a50`.

Files changed:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
  - refactored browser-row projection through a `FnMut(Row)` sink instead of requiring a whole-`Vec` materialization;
  - added `row_resident_bytes` at lines 420-443;
  - added `browser_rows_tail_within` at lines 471-505, which folds forward through a bounded `VecDeque`, evicting oldest rows under both count and byte budgets while preserving display order;
  - added unit coverage at lines 677-719 for tail order plus count and byte budgets.
- `rust/apps/dsh-gpui/src/main.rs`
  - line 44 imports `browser_rows_tail_within`;
  - lines 5608-5614 now directly project only the resident tail instead of materializing all rows and then discarding most of them.

This does **not** claim complete whole-app memory boundedness: raw session events, assembler rows, and central workflow inputs remain unbounded as listed above. It removes one confirmed linear per-render amplification layer without changing history ownership or vm4 backend/composer scope.

## Validation evidence

Commands run:

1. Static baseline comparison:
   - `rg -n "browser_rows_tail_within|browser_rows_within\\(|entries: Vec<api::SessionEventLikeEntry>|replace_entries\\(|TurnTail" /Users/devin/dsh-main-3e492/rust/apps/dsh-gpui/src/main.rs /Users/devin/dsh-main-3e492/rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
   - confirmed the defects still exist at post-merge `3e49246a50` before applying the lane patch.
2. Pre-rebase package-scoped compile validation at commit before rebase (`f4d593a2`):
   - `CARGO_TARGET_DIR=/tmp/dsh-memory-transcript-check cargo check -p dsh-client-ui-chat --lib`
   - result: PASS, `Finished dev profile` in 1m13s. Existing unrelated warnings were present; no errors. The temporary target dir was removed afterwards because the VM disk is constrained.
3. A package-scoped `cargo test -p dsh-client-ui-chat tail_projection_preserves_order_within_count_and_byte_budgets --lib` was attempted first, but stopped before completion because dependency compilation reached 2.8GiB and the shared VM had only about 1.6GiB free. The partial target was deleted; no test failure was observed. The unit test remains in the committed source for CI/normal validation.
4. Rebase validation:
   - `git rebase origin/gpui-rust-rewrite` — PASS, cleanly rebased onto `3e49246a50` with no conflicts.
   - `GIT_OPTIONAL_LOCKS=0 git diff --check origin/gpui-rust-rewrite...HEAD` — PASS.
5. Focused formatting/target hygiene on the rebased branch:
   - `rustfmt --edition 2024 --check rust/crates/client/ui-chat/src/units/u115a/transcript.rs rust/apps/dsh-gpui/src/main.rs` — PASS.
   - `test ! -d /Users/devin/dsh-lane-memory-transcript-boundedness/rust/target` — PASS.

## Blockers / residual work

- Complete boundedness requires an owner-level design across `MutableSessionEventSource`, `BrowserTranscriptAssembler`, and `CentralConversationEngine`; there is no single isolated root cause for those structures. A correct fix must preserve contiguous paging, prepend, settlement, registry rebuild, and workflow semantics.
- Focused unit-test execution was blocked by shared-disk capacity after dependency compilation, not by an observed test failure.
- The VM reached 100% disk usage during final git inspection. `GIT_OPTIONAL_LOCKS=0` was used for read-only verification; no production files outside the lane worktree were edited.

## Post-rebase validation `2e24373669`

Post-rebase onto 2e24373669: `cargo test -p dsh-client-ui-chat tail_projection_preserves_order_within_count_and_byte_budgets --lib` passed 1/1 focused test; rebase clean and no overlap with vm4 wave-3 changed files.
