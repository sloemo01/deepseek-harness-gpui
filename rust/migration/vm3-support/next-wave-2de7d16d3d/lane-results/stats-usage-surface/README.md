# stats-usage-surface lane result

## Status

**partial / fix-committed.** The lane branch `vm3rem/stats-usage-surface` is rebased on the final central baseline `origin/gpui-rust-rewrite` = `2e24373669f164d0503e9774c7786988497bb5d6` and contains one local commit:

- `37e906e1758f6b9c029358f1312f36016a55b849` — `Fix native stats and compaction surfaces`

The branch is ahead of origin by one commit and was not pushed. Original lane base was `2de7d16d3d`; post-merge baselines `3e49246a50` and `2e24373669` were rechecked. Neither baseline fixed the production turn-tail/compaction/elapsed wiring defects. No central, vm4, oracle, or output-worktree production file was edited.

## Confirmed defect disposition

### SP-001 — composer StatsPills / projection wiring: confirmed, not fixed here

Evidence at final baseline `/Users/devin/dsh-main-2e243`:

- Native pill implementation exists in `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs` and its focused tests pass.
- Slot declarations exist in `rust/crates/client/ui-chat/src/units/u120a/mod.rs` and `slot_plan.rs`.
- No production use of `ActivityPill`, `UsagePill`, `sessionStats`, or `tokenUsage` exists in `rust/apps/dsh-gpui/src/main.rs` or the Rust API/controller projection publication path.

This is composer/projection integration. Because vm4 wave-3 backend/composer work is now central and the orchestrator explicitly directed avoiding duplicate vm4-owned backend/composer work, I did not implement the large composer-dock/projection seam in this lane.

Focused evidence: `cargo test -p dsh-client-ui-chat stats_pills --lib` passed 3/3 unit tests, proving the orphaned unit itself is not the immediate failure; production wiring is absent.

### SP-002 — ContextMeter / projection wiring: confirmed; one isolated formatting defect fixed

Evidence at final baseline:

- `render_context_meter` exists only in `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs`; no production caller exists in `rust/apps/dsh-gpui/src/main.rs`.
- No `contextPressure` or `contextBreakdown` projection publication/use exists in the production Rust shell path.

I did confirm and fix one isolated high-confidence unit defect in the existing meter:

- `rust/crates/client/ui-conversation/src/units/u117c/context_meter.rs:61-83` now reads shared common-locale `number.thousand`/`number.million` templates instead of looking those keys up in the conversation namespace. The pre-fix focused broader test failed with left `conversation:number.thousand` vs expected `21.5K`; after the fix `compact_counts_round_like_the_oracle` passes.

The production composer/projection wiring remains absent and is left to the owner of the composer/projection seam for the same vm4-overlap reason as SP-001.

### SP-005 — per-turn token accounting display: confirmed and substantially fixed

At both original and final baselines, production `main.rs` rendered only browser transcript rows and never called `transcript_tail_rows`, `merge_turn_tail_rows`, or the rich `render_turn_tail_node` path. The commit now:

- Converts durable `SessionEventLikeEntry::Event` values into the exact `u116c::framework::SessionEventLike` input, preserving replacement/append `surface_op`: `rust/apps/dsh-gpui/src/main.rs:256`.
- Merges `transcript_tail_rows` into browser transcript rows: `rust/apps/dsh-gpui/src/main.rs:5668-5691` and `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:107`.
- Scales durable tail anchors into the browser transcript's fractional coordinate system (`seq * 1024`) before merging: `main.rs:5685`.
- Honors `ui-chat.performanceUsage` detailed/compact mode: `main.rs:5721-5725`.
- Wires usage disclosure open state and clipboard copy feedback: `main.rs:5726-5794`.
- Renders through the rich native turn-tail node implementation instead of the prior placeholder `Turn {n}` text: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:507-531`.
- Adds interaction state container `TurnTailInteraction`: `transcript.rs:31-36`.
- Adds merge ordering coverage: `transcript.rs:648`.

Branch actions are deliberately hidden (`fork_allowed: false`) rather than exposing an inert fork button; session branching remains a separate transport/UI seam. The exact token accounting itself, retry usage extraction, closing assistant data, copy action, usage pill, compact/detailed behavior, and occupancy in the transcript are wired.

### SP-006 — compaction indicators: confirmed and partially fixed

Original/final baseline defect evidence:

- `/Users/devin/dsh-main-2e243/rust/crates/client/ui-core/src/conversation/assembler.rs:377` still reads nonexistent `shadowedItemCount`, emits at `compaction/summary` position rather than checkpoint position, and cannot identify replacement checkpoints because `surface_op` is absent.
- Production browser transcript therefore omitted/misrepresented automatic compaction checkpoint indicators and could render checkpoint content as a user bubble.

Oracle evidence:

- `packages/client/ui-chat/src/client/conversation-nodes/command.ts:23,78-91` identifies only replacement `user/message` events whose source kind is `compact-checkpoint`.
- `command.ts:101-122` positions the final marker at checkpoint seq/time, derives `shadowedItemCount` from valid `shadowedSeqs.length`, and validates `shadowedTokenCount` as a nonnegative JS safe integer.
- `compaction.ts:46-80` includes automatic running/interrupted/ended progress when no checkpoint exists.

Fixes in the commit:

- `rust/crates/client/ui-core/src/conversation/assembler.rs:27` carries raw `surface_op` in assembler events.
- `assembler.rs:95-120` recognizes `compact-checkpoint` replacement user messages.
- `assembler.rs:489-511` publishes automatic compaction only at the checkpoint, with checkpoint seq/time and summary accounting evidence.
- `assembler.rs:63-89` implements oracle-compatible safe-integer and `shadowedSeqs` validation.
- `rust/crates/client/ui-chat/src/browser.rs:90` passes `surface_op` through the browser assembler seam.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:404-424` renders localized landed/completed compaction text instead of raw JSON.
- Browser-chain test at `browser.rs:1161` verifies one checkpoint marker and no user echo.
- Assembler tests at `assembler.rs:716`, `748`, and `758` cover checkpoint position/counting/no-premature-row/safe-integer behavior.

Remaining SP-006 gap: running/interrupted/ended progress rows and asynchronous preview open/failure gestures are still not wired into production. Existing toolkit-neutral projection code in `u115a/compaction.rs` already models those states, but full integration plus preview backend behavior is the larger D18-owned surface and was not completed within this isolated fix.

### SP-007 — turn token usage fold: already fixed centrally; validated

Current central code in `rust/crates/client/ui-chat/src/units/u116c/turn_tail.rs` scans raw `{ type: 'chunk', chunk: { type: 'usage' } }` records inside packed assistant streams in reverse. Existing tests cover packed raw usage, explicit-message-usage absence, retry closure, incomplete turns, and bridge output. This lane did not re-fix it.

Focused validation: `cargo test -p dsh-client-ui-chat turn_tail --lib` passed 11/11.

### UI-ELAPSED-001 — running/completed elapsed time parity: confirmed, not fixed

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:18-30`: closed turns only; aborted/interrupted show stopped; error shows failed; missing start/end means no duration; successful/other closed endings clamp elapsed to at least one second and use `message.turnProcess.took` (English `Completed in `).
- `packages/client/ui-chat/src/client/chat/RunningStatus.tsx:25-35`: no start means bare status; timed label starts at one second; reconnect/paused state freezes the clock; after reconnection it resumes from true turn start.
- `message-chrome.ts:54-63`: whole-second floor, nonnegative clamp, no leading zeroes, minutes from 60 seconds, hours from 60 minutes.
- `packages/client/ui-chat/src/client/conversation-nodes/README.md` lines around 17-19 additionally require the running whale/shimmer indicator, missing-start behavior, reconnect hold, hidden holding slot, cancellation/failure variants, and localized copy.

Rust evidence:

- Pure/native fragments exist and mostly mirror oracle formatting: `rust/crates/client/ui-chat/src/units/u126a/running.rs:16-24` and `turn_process_view.rs:98-137`; `u116b/chrome.rs` duration tests cover whole seconds/no-leading-zero/hour boundaries.
- At final baseline neither `render_running_status` nor `render_turn_process_footer` has any caller in `rust/apps/dsh-gpui/src/main.rs`; `rg` finds no production turn-process/running elapsed integration.
- Therefore production GPUI/Web transcript has no visible `Completed in 48s`, stopped/failed process-control elapsed variant, or live reconnect-aware running clock. This is parity-required defect **UI-ELAPSED-001**.

I did not fix UI-ELAPSED-001 because correct implementation is not isolated: it requires deriving turn start/end/status across the browser transcript window, exact row placement amid echo/steering rows, live ticking and reconnect freeze state, cancellation/failure presentation, and whole-turn process-control integration. A partial standalone timer row would violate the oracle placement and paging semantics.

## Validation evidence

See `validation.log` for exact command output tails. Commands run in the lane worktree with `CARGO_TARGET_DIR=/tmp/dsh-stats-check-target`:

- `cargo check -p dsh-gpui` — passed after final rebase/fix.
- `cargo test -p dsh-client-ui-core compaction --lib` — 3 passed.
- `cargo test -p dsh-client-ui-chat turn_tail --lib` — 11 passed.
- `cargo test -p dsh-client-ui-chat merged_tail_follows --lib` — 1 passed.
- `cargo test -p dsh-client-ui-chat automatic_compaction_checkpoint --lib` — 1 passed.
- `cargo test -p dsh-client-ui-chat stats_pills --lib` — 3 passed.
- `cargo test -p dsh-client-ui-conversation compact_counts_round --lib` — 1 passed after the context-format fix.
- Broader pre-fix `cargo test -p dsh-client-ui-conversation context_meter --lib` had 3 passed/1 failed; the single failure was the formatting defect fixed above. This was not rerun broadly because of the explicit disk/time constraint.

`cargo fmt` was run. `git diff --check` was clean before commit. No broad workspace build was run. `/tmp/dsh-stats-check-target` and `rust/target` were removed; final `df` showed about 11Gi free after cleanup.

## Artifact contents

- `fix-commit.diff` — full local commit patch.
- `validation.log` — focused command evidence and cleanup note.
- `README.md` — this report.
- `structured-output.json` — machine-readable lane result.

## Environmental note

The shared VM repeatedly hit 100% disk usage. To keep validation possible I removed cache-only content under `~/Library/Caches/mise/downloads-cas`, selected other cache directories (`pip`, `pnpm`, electron/Homebrew/npm cache subsets), and finally removed the temporary Rust target directory. No repository production files or shared worktree files were deleted.
