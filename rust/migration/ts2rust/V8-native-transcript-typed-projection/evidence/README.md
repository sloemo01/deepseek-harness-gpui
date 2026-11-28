# V8 native transcript typed projection evidence

## Oracle references

The original TypeScript fallback oracle path cited for this lane is `packages/client/ui-chat/src/client/conversation-nodes/fallback.ts`; that TypeScript file is not present in this migrated Rust worktree. The same oracle behavior is represented in the migration/native ports and was cross-checked at:

- `rust/crates/client/ui-chat/src/units/u126a/conversation_nodes.rs:47-69` — `is_append_surface_event` only accepts `system/message`, `developer/message`, `user/message`, `assistant/message`, and `tool/result` events with `surfaceOp == "append"`; `match_unknown_fallback` excludes live chunks and non-append events.
- `rust/crates/client/ui-chat/src/units/u115a/view.rs:1297-1304` — the chat-node fallback renders localized `message.unknownSurface` using only the event type.
- `rust/crates/client/ui-chat/src/units/u115a/view.rs` context rows and `rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs` / `stats_pills.rs` — context, usage, token, elapsed, and turn-tail facts already have typed localized presentations.
- Migration oracle artifacts under `rust/migration/ts2rust/vm5_gapfill_followon-057-client-ui-chat/` reference the original TS implementation in `ts2rust-ir.json`.

## Reproduction before the fix

Focused tests were added before editing and initially failed in the expected way:

1. `browser_projection_hides_control_splices_and_never_renders_assistant_metadata_json` saw the exact steering control payload (`target`, `start`, `removedCount`, `inserted`) rendered as transcript notice text, and assistant rows carried metadata JSON containing `status`, `requestConfig`, `totalTokens`, and timing keys.
2. `steering_inbox_splice_control_is_not_a_transcript_surface_row` saw a transient `agent/inbox/spliced` control event become a lossless browser transcript surface row.

No live GPUI capture was used; the user accepted source/test evidence when native live capture is blocked.

## Exact behavior change

### Browser/lossless assembly

`rust/crates/client/ui-chat/src/browser.rs` now records only non-transient events satisfying the oracle append-surface predicate in `append_surface_positions` (`browser.rs:636-641`). `BrowserSurfaceRow` carries an additive `unknown_append_surface` proof bit (`browser.rs:420-424`).

When the reusable conversation assembler emits `ConversationNode::Unknown`, publication is gated (`browser.rs:1380-1403`):

- if the unknown node's `(scaled sequence, kind)` is not proven to be an unclaimed durable append-surface event, it is skipped entirely;
- only the oracle-valid unknown fallback is emitted, with `unknown_append_surface: true`.

Known typed rows still explicitly set `unknown_append_surface: false` and are unaffected.

### Native display projection

`rust/crates/client/ui-chat/src/units/u115a/transcript.rs` now:

- removes the raw `metadata: Option<String>` field from `Row::Assistant` (`transcript.rs:49-60`);
- projects assistant browser rows only from text/reasoning blocks (`transcript.rs:455-476`), so metadata-only running or settled assistant state creates no empty/raw transcript row;
- removes the assistant metadata renderer path, so assistant rows render only their typed text (`transcript.rs:1190-1196`);
- keeps typed context rows through localized `message.contextRecall` / `message.contextInjection` plus textual content rather than hiding or dumping them (`transcript.rs:506-530`);
- projects turn errors from typed `message` with localized fallback rather than raw event JSON (`transcript.rs` `turn-error` arm);
- renders unknown surfaces only when `unknown_append_surface` is true and then only as localized `message.unknownSurface` with the event type (`transcript.rs` fallback arm). Transient/control/projection rows such as `agent/inbox/spliced` therefore become no transcript row at all.

Usage, token, provider/request, timing, running, and interruption state are not lost as facts: they remain available in the lossless assistant row and the already-central typed stats/turn-tail/running surfaces; they are simply no longer duplicated as raw transcript prose.

## Focused regression fixtures

- `transcript.rs:1637-1774` — exact steering splice/control fixture with `target: next-turn`, `start: 0`, `removedCount`, `inserted`; assistant running fixture with `requestConfig`; assistant settled fixture with visible answer plus `totalTokens` and timing; typed user/tool rows. Assertions prove typed user/assistant/tool rows remain, no empty assistant row exists, and none of `"target":"next-turn"`, `"start":0`, `removedCount`, `requestConfig`, `"status":"running"`, `"status":"settled"`, `totalTokens`, or `stepStartTime` appear in rendered transcript text.
- `transcript.rs:1779-1864` — unknown append fallback is exactly `Unknown surface event: system/message`, context remains typed (`Context injection typed context body`), turn error remains typed (`model failed`), and raw custom shapes/codes do not appear.
- `browser.rs:1904-1929` — transient steering splices for both `next-turn` and `next-step` never become browser transcript surface rows.
- `browser.rs:1931-1949` — an unclaimed durable append-surface event remains the sole unknown fallback path and carries `unknown_append_surface`.

## Validation commands and results

All commands were run from `rust/` in this worktree with `CARGO_TARGET_DIR=/Users/devin/repos/dsh-vm5-shared-target` and `CARGO_BUILD_JOBS=2` where Cargo compilation was involved.

- `cargo fmt && cargo fmt --check` — pass, exit 0.
- `cargo test -p dsh-client-ui-chat transcript::tests --lib` — pass: 10 passed, 0 failed, 1 ignored; includes both new transcript regression tests.
- `cargo test -p dsh-client-ui-chat browser::tests --lib` — pass: 13 passed, 0 failed; includes both new browser assembly regression tests.
- `cargo check -p dsh-client-ui-chat` — pass, exit 0; existing warnings only.
- `cargo check -p dsh-gpui` — pass, exit 0; existing warnings only.

A broader `cargo test -p dsh-client-ui-chat --lib` was also tried before the final context-row adjustment. It had 247 passes and 2 unrelated failures in untouched modules: `units::u116c::process_activity::tests::string_arrays_join_and_objects_are_empty` and `units::u116c::process_scroll::tests::uncapped_body_resets_edges_and_initial_position`. Those failures were not introduced or fixed by this lane.

## Remaining gaps / scope notes

- No live native screenshot was captured; validation is source and focused test evidence, which the lane instructions allow when live capture is blocked.
- The Leptos/Web assistant details/pre metadata presentation in `rust/crates/client/ui-chat/src/leptos.rs` is a separate web rendering lane and was not changed for this native GPUI transcript fix.
