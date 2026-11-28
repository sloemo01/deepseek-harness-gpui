# Turn elapsed-time parity lane

Status: **partial — production behavior fix committed, residual TS2RUST UI-conversion parity defects remain documented below**

Branch: `vm3rem2/turn-elapsed-time-parity`  
Commit: `29e0718e8b20707cec39021307dcee1db909a60a` (`Fix transcript turn elapsed time parity`)  
Base: `7e08ea26f59d760bd27f63eba118d3a09d0a669a`  
Worktree: `/Users/devin/dsh2-lane-turn-elapsed-time-parity`  
No push and no PR were performed.

## Verification before fixing

The old defect was confirmed by static inspection rather than assumed from the register:

- Oracle completed-turn logic is in `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:20-30`: `aborted`/`interrupted` become `message.stopped`, `error` becomes failed, other end reasons keep elapsed time, elapsed time is `Math.max(1000, end-start)`, and a missing start/end withholds duration.
- Oracle running-clock logic is in `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/RunningStatus.tsx:25-45`: one-second interval, minimum one second, hidden holding slot, paused freeze, bare `chat.deepDiving` before start, and `chat.deepDivingFor` otherwise.
- Oracle duration fragment logic is in `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/message-chrome.ts:41-63`: whole seconds, numeric/unit fragments, no leading zeroes, hours only after 60 minutes.
- Oracle partial-window and tail-slot semantics are explicit in `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/conversation-nodes/README.md:94` and `:106-108`.
- Rust already had pure or partly converted helpers in `crates/client/ui-chat/src/units/u126a/running.rs` and `turn_process_view.rs`, but the production browser/GPUI path did not consume them. `browser.rs` only emitted Assistant/Tool/Surface rows; `leptos.rs` rendered only those rows; `apps/dsh-gpui/src/main.rs` used that browser assembler. Thus neither running elapsed time nor completed `Completed in 48s` rows could appear in production.

## Production fix committed

Commit `29e0718e` changes five production files:

1. `rust/crates/client/ui-chat/src/browser.rs`
   - Adds shared `BrowserTurnProcessRow` and `BrowserRunningStatusRow` models at lines 365 and 386.
   - Folds `turn/start`/`turn/end` and process evidence at lines 566-602. Evidence/count folding delegates to the existing exact migration helper `turn_process::update_process_state` rather than a new parallel evidence implementation.
   - Emits closed turn-process rows at the oracle synthetic anchor (`controlAnchorSeq - 0.1`) at lines 604-627.
   - Emits the running/holding tail row at lines 637-667.
   - Adds Session-owned running override `snapshot_with_running` at line 1261.
   - Adds localized status helpers preserving structured numeric duration fragments at lines 1310-1338.

2. `rust/crates/client/ui-chat/src/units/u116b/chrome.rs`
   - Adds running-label generation at line 89.
   - Adds `TurnProcessStatusText` at line 101, preserving both plain text and numeric duration fragments.
   - Implements exact stopped/failed/worked/completed duration selection at lines 110-147.
   - Tests completed 48s, one-second clamp, aborted/interrupted stopped, error failed, missing-start worked, forked/other-reason duration, open-turn none, hour formatting, and no-start bare status.

3. `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`
   - Adds GPUI `Row::TurnProcess` and `Row::RunningStatus` at lines 47-60.
   - Projects browser rows at a host-supplied clock instant at lines 475-489.
   - Renders the running row through the existing converted `u126a::running::render_running_status` at lines 567-578.
   - Renders completed process text with numeric duration fragments in the code font at lines 537-565.

4. `rust/crates/client/ui-chat/src/leptos.rs`
   - Adds Web/static-browser turn process markup at lines 509-558: visually hidden lifecycle announcement, button data attributes, label prefix, and separate numeric duration spans.
   - Adds running-status markup at lines 560-601.
   - Adds host-clock/localized `transcript_component_at` at line 616.

5. `rust/apps/dsh-gpui/src/main.rs`
   - Uses the Session-owned `session.snapshot().running` bit in `ChatRuntime::snapshot` at lines 229-236.
   - Adds a whole-second clock at lines 1310-1332.
   - Freezes updates while the shell's current connection indicator is connecting/disconnected at lines 1299-1307.
   - Projects transcript rows with that clock at lines 5678-5683.

## Oracle behavior comparison

Behavior now covered by production code and focused tests:

- Running elapsed clock: starts at one second, whole-second formatting, bare status before a loaded start, localized `{duration}` substitution.
- Completed turn: exact `Completed in 48s` semantics; duration uses `max(1000, end-start)` before whole-second flooring.
- Cancellation: `aborted` and `interrupted` display stopped rather than elapsed time.
- Failure: `error` displays failed rather than elapsed time.
- Other end reasons: `completed`, `forked`, `blocked`, `max-tokens`, and unknown future kinds retain elapsed duration when start/end exist, matching the oracle's default branch.
- Partial window: end loaded without start shows the worked/completed fallback and never infers start time from first visible evidence.
- Locale formatting: uses existing locale-owned keys `chat.deepDiving`, `chat.deepDivingFor`, `message.stopped`, `message.turnProcess.failed`, `message.turnProcess.worked`, `message.turnProcess.took`, and duration units; browser test includes Chinese `已完成，用时 48秒`.
- Row placement: closed control anchors at first process evidence minus the oracle `-0.1` synthetic offset, falling back to turn start; running status is after currently projected transcript rows.
- Running bit: GPUI uses Session-owned running state, and open turns retain a hidden holding row when that bit clears before durable close.
- Shared model: GPUI and Web/static browser trees consume the same browser transcript rows.

## Mandatory TS2RUST JSX/style/asset comparison — residual parity defects

Nehal/orchestrator explicitly required conversion loss to be treated as a defect. This implementation fixes behavior but is **not full mechanical UI parity**. Exact residual losses:

### Turn process control

Oracle construct: `TurnProcessNodeView.tsx:34-59` and `TurnProcessNodeView.module.css:1-55`.

1. **Interactive disclosure is absent.**
   - Oracle has `turnProcess.foldable/open/hasContent`, `data-open`, conditional `aria-expanded`, focus-first click behavior, conditional chevron, and collapse expansion state.
   - Rust Web output always emits a disabled button and never emits `data-open`, `aria-expanded`, or chevron (`rust/crates/client/ui-chat/src/leptos.rs:509-558`).
   - GPUI row is a passive `div`, not a button-like interactive control (`rust/crates/client/ui-chat/src/units/u115a/transcript.rs:537-565`).
   - Exact blocking seam: full state requires the oracle conversation-location/fold owner (`turnProcess` owner state) and final-answer-aware `process_spec` (`rust/crates/client/ui-chat/src/units/u120d/turn_process.rs:228`), not just the browser assembler lane.

2. **Process content collapse/folding is not integrated.**
   - The lane emits the control row but does not hide/show process member rows. The exact projection exists in part in `u120d/turn_process.rs`, but `BrowserTranscriptAssembler` does not run the complete location engine/fold composition.
   - Count metadata is therefore also incomplete: `state.message_count` is not filtered relative to the final answer step the way `process_spec` does in `u120d/turn_process.rs:228-260`.

3. **Structure and style remain hand-approximated.**
   - Web output wraps the oracle fragment in an extra `article` because `BrowserViewNode` has no fragment node.
   - Web/GPUI lack hover transition, font-size delta variables, text-overflow behavior, and the exact button cursor/focus affordances.
   - GPUI now uses code font for numeric fragments, but GPUI does not reproduce `font-variant-numeric: tabular-nums` from `TurnProcessNodeView.module.css:52-55`.
   - Web emits numeric spans with a lane-specific class (`dsh-chat-turn-process-duration-number`), not the oracle CSS module class; the typed browser tree has no CSS-module preservation mechanism.

### Running status

Oracle construct: `RunningStatus.tsx:36-46`, `ChatView.module.css:218-318`, `RunningWhaleTail.tsx:10-18`.

1. **Text shimmer is missing.**
   - Oracle wraps the label in `TextShimmer active={!holding}`.
   - GPUI `u126a::running::render_running_status` and Web `running_status_component` render plain text. The shimmer token `--dsw-alias-label-shimmer` and animation are not represented.

2. **Whale rendering is converted only approximately.**
   - Oracle uses a nested mask/APNG plus static SVG fallback selected by CSS capability and reduced-motion media (`RunningWhaleTail.tsx:10-18`, CSS lines 281-318).
   - GPUI uses the APNG asset directly in `u126a/running.rs:30-38`; Web uses a plain `<img>` in `leptos.rs`. Neither reproduces the static SVG fallback/reduced-motion/forced-colors behavior.

3. **Divider and layout conditions are missing.**
   - Oracle divider opacity depends on the preceding visible row kind and uses a mixed border color plus transition (`ChatView.module.css:237-264`).
   - Rust GPUI always draws its divider with `alias_border_l1`; Web emits the divider node but has no equivalent conditional stylesheet in this typed tree.
   - Content font delta, exact flow gap, steering-admission animation, and turn-tail hiding CSS are not represented.

4. **Accessibility is incomplete.**
   - Web does include the visually hidden polite status span, but GPUI has no equivalent semantic status/announcement model in this row.
   - Holding is rendered as a zero-opacity 32px GPUI slot rather than the oracle's `visibility:hidden` full running structure; visually similar, mechanically different.

5. **Timer lifecycle is not exact.**
   - Oracle creates the interval only while start exists, not paused, and not holding (`RunningStatus.tsx:27-32`).
   - GPUI starts one shell-level one-second timer for the lifetime of the shell (`apps/dsh-gpui/src/main.rs:1310-1332`). Visible behavior is correct but it notifies even when no running row exists. This is a runtime/conversion defect.

6. **Pause state is only a proxy.**
   - The shared model and renderers correctly accept a host-owned frozen `now_ms`.
   - Actual GPUI pause detection uses `connection_indicator` driven by settings RPC state (`apps/dsh-gpui/src/main.rs:1299-1307`), not a public Session/event-stream connection-state seam. A settings-specific failure could freeze the clock even if the Session stream is healthy, and a stream reconnect invisible to settings could fail to freeze it.
   - Exact blocking seam: expose connection/reconnecting state from `dsh-api-session-controller`/remote event-stream generation ownership and thread it to the shell; do not infer it from settings RPC.

### Tail-slot replacement

Oracle `conversation-nodes/README.md:106` says the hidden status remains until the turn actions row replaces it.

- The fix implements the holding case where Session running clears while the turn is still open.
- Once `turn/end` arrives, the shared browser model drops the running row, but it does not yet project the oracle turn actions/tail row. Therefore the exact no-shrink substitution is incomplete.
- Exact blocking seam: turn-tail/actions projection is a separate centrally owned composer/projection feature; `Row::TurnTail` exists in the legacy native projection but `BrowserTranscriptAssembler` does not emit it.

## Validation

See `validation.log` for exact commands/results. Summary:

- `cargo test -p dsh-client-ui-chat browser --lib`: PASS, 8/8.
- focused chrome edge test: PASS.
- focused Web transcript test: PASS.
- `cargo check -p dsh-gpui`: PASS.
- `git diff --check`: PASS before commit.
- `/tmp/dsh2-turn-elapsed-time-parity-target`: removed and confirmed absent.
- No broad full-repo build run.

Caveat recorded in `validation.log`: the final commit also includes a small token-only GPUI metrics adjustment and removal of an unused `end_seq` field after the last cargo run; those edits were not recompiled because the target directory had already been removed under the disk constraint.

## Remaining work recommended for orchestrator

1. Integrate the complete `u120d` turn-process location/fold projection instead of expanding this lane's simplified browser lifecycle representation.
2. Expose real Session/event-stream connection state and use it for run-clock pause.
3. Project the completed-turn actions/tail row in the shared browser transcript so holding-slot replacement is exact.
4. Port TS2RUST JSX/style behavior for process disclosure, TextShimmer, whale fallback, conditional divider, tabular numerals, reduced motion, and admission animation through the established component-conversion lane rather than hand approximation.
