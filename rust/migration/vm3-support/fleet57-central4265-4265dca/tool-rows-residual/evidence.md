# fleet57 tool-rows-residual validation evidence

## Scope and verdict

- Lane: `tool-rows-residual` — tool/activity rows collapse/expand, nested rows, timing/icons/errors, process rows, and ask-question row/bubble behavior versus the TypeScript/React oracle.
- Exact candidate validated: `4265dcaee0524760e053106a80a1dab890e3831f` (direct central `gpui-rust-rewrite`; subject `4265dcaee0524760e053106a80a1dab890e3831f 2026-11-29T05:34:36-08:00 Expect the shipped session title projection`).
- Immediate prior baseline: fleet56 `71192adb8480ad4c6102f808a241edc620829e61` at `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/tool-rows-residual`. It was used only as prior-candidate evidence; all decisive predicates below were regenerated against exact `4265dcaee0524760e053106a80a1dab890e3831f` with `git show`.
- TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle dirty: `false`.
- Verdict: **fail**. `14` oracle-parity defects remain. No fleet56 defect revalidated as fixed. The only lane-watchlist file changed after fleet56 is a Web/browser failed-turn ordering tie-break, not the native GPUI tool-row implementation.
- Validation mode: evidence-only. No product source edits, commits, pushes, PRs, branch switches, builds, dependency installs, extra worktrees, or deletion outside this artifact/temp scope.

## Why this is not copied from fleet56

`validate_static.py` read exact candidate content with `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` and regenerated line-numbered excerpts plus machine predicates at `2026-11-29T13:47:03.024879Z`. Oracle evidence was reread from clean oracle checkout `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` and mechanically summarized in `static/oracle-feature-checks.json`.

The direct fleet56-to-candidate hash comparison is `static/fleet56-to-candidate-lane-hash-comparison.json`:

- `all_native_tool_row_lane_files_same`: `True`
- `native_tool_row_lane_files_changed`: `[]`
- only watchlist difference: `rust/crates/client/ui-core/src/chat/browser_transcript.rs`

Post-fleet56 central commits considered:

  - `be1dafb64 Align Web failed turn context and error layout`
  - `2b9590270 Send browser time zone with Web prompts`
  - `854052a24 Render injected context as individual Web disclosures`
  - `e4b35d4cb Match the oracle Bash request schema`
  - `d55b7b047 Match live subagent tool descriptions to the oracle`
  - `3feca3ff3 Preserve rooted session file paths in sidebar addresses`
  - `e7ca0228d Serve native desktop remote connection status and pairing requests`
  - `d41a5405b Forward standalone file sandbox approvals to Web`
  - `4265dcaee Expect the shipped session title projection`

Assessment: The only lane-watchlist file changed after fleet56 is the Web/browser transcript row ordering tie-break for failed turns. Exact grep finds no dsh-gpui consumer of browser_transcript; rust/apps/dsh-gpui/src/main.rs and every u115a/u116b/u126a/u127a/u123b lane file are byte-identical to fleet56. Thus none of the nine post-fleet56 commits closes or alters the counted GPUI tool/activity-row defects. Tool schema/subagent metadata changes may alter upstream payloads but not row collapse/nesting/timing/icon/error/process composition mechanics.

## Exact-candidate mechanical checks

Key values from `static/static-checks.json` and `static/exact-feature-checks.json`:

| check | exact 4265dcae value | meaning |
|---|---:|---|
| `production_render_chat_count` | `0` | production transcript does not call oracle-shaped `render_chat` |
| `production_render_chat_node_count` | `0` | production transcript does not call `render_chat_node` |
| `production_process_group_mentions` | `0` | production `main.rs` does not compose process groups |
| `production_chat_projection_mentions` | `0` | production `main.rs` does not use `ChatProjection` |
| `nested_children_flattened_recursive` | `True` | child calls are emitted recursively as sibling rows |
| `nested_geometry_only_padding` | `True` | nesting is represented by `depth * 16px` left padding |
| `exact_tool_parent_none_count` | `2` | exact reconstruction drops parent identity twice |
| `exact_tool_subcalls_empty_count` | `2` | exact reconstruction drops children twice |
| `generic_has_chevron_down_outline_in_tool_row` | `False` | no oracle collapsed-hover chevron preview |
| `generic_has_hover_in_tool_row` | `False` | no oracle hover transition in row chrome |
| `generic_header_colors_whole_row` | `True` | error/warning color hits the whole header |
| `tool_key_includes_seq` | `True` | expansion key includes mutable row sequence |
| `tool_seq_uses_result_or_call_time` | `True` | sequence changes when result arrives |
| `turn_error_disclosure_removed` | `True` | stopped/error turn rows remove disclosure rather than always-open disabled chrome |
| `turn_control_has_no_has_content_gate_in_production` | `True` | no oracle `hasContent` gate |
| `completed_process_groups_bash_only` | `True` | completed-turn grouping is only consecutive bash |
| `completed_process_ignores_step_grouping_settings` | `True` | oracle step grouping settings are not honored |
| `terminal_null_exit_flattened_to_success` | `True` | explicit `[exit code: null]` is flattened to success |
| `assembly_single_file_body_suppression_absent` | `True` | no single-file raw-args suppression |
| `assembly_auto_review_fallback_absent` | `True` | no Auto Review denial fallback/copy |
| `assembly_terminal_failure_promotion_absent` | `True` | nonzero/signal terminal result is not promoted to row error state |
| `tool_row_has_running_text_shimmer` | `False` | running row title/summary are static |
| `ask_result_model_used` | `True` | specialized ask model remains partially wired |
| `ask_inputs_default_only` | `True` | projection/inbox facts are always default false/None |
| `ask_action_not_copied` | `True` | reopen/review/disabled-review actions are dropped |
| `ask_panel_action_not_rendered` | `True` | native tool rows pass `panel: None` |
| `question_reply_copy_feedback_wired` | `True` | positive bubble copy-feedback wiring remains present |

Settings-mode keys remain persistence/synchronization only: `transcriptView` count `4`, `collapseTiming` count `3`, `foldedReplies` count `3`. Exact grep evidence is `static/production-integration-grep.txt` and `static/production-process-composition-grep.txt` (zero production matches).

## Binary freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`; candidate `4265dcaee0524760e053106a80a1dab890e3831f`; candidate match `True`; build exit `0`; manifest built at `2026-11-29T13:44:49.602918+00:00`.
- Canonical runtime binary verified: `/Users/devin/dsh-fleet57-runtime/dsh-gpui`; sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`; size `60595840`; sha/size/mtime match manifest: `True`/`True`/`True`; mtime `2026-11-29T13:44:49.500071Z`.
- Target binary sha/size also matched (`True`/`True`), with target mtime `2026-11-29T13:44:09.784785Z` recorded transparently in `logs/binary-verification.json`.
- Binary verification time: `2026-11-29T13:47:20.485040Z`. Runtime-attempt binary verification: `2026-11-29T13:47:37.443777Z`.
- Runtime status: `blocked-lock-contention-no-launch-static-verdict-conclusive`. Lock waits observed: `20` (owners are in `logs/runtime-actions.jsonl`; no lock was stolen).
- Lock acquired: `not reached`; owner `not reached`.
- Launch: `not reached`, pid `n/a`, binary `n/a`; binary built at `2026-11-29T13:44:49.602918+00:00`.
- Backend Ready observed: `not reached`; ready `n/a`.
- Process tree finished: `not reached`, exit `n/a`; lock released `not reached`.
- Screenshots:
  - No runtime screenshot captured.
- Runtime interpretation: screenshots/clicks are corroborative only. Even a fully hydrated screenshot cannot overturn exact production-source facts such as zero `render_chat`/process-group integration, mutable expansion keys, discarded nested identity, absent hover preview, absent running shimmer, or assembly regressions.

## Defect matrix summary

Full reproduction steps, oracle references, exact candidate references, and machine-readable evidence links are in `pass-fail-matrix.json`.

| id | severity | fleet45/fleet56 classification | surface | exact-candidate finding |
|---|---:|---|---|---|
| TOOLROWS-002 | major | residual-unchanged-at-4265dcae | chat nested tool rows | Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. transcript.rs changed only for QuestionReply copy interaction since fleet55, not this shape. |
| TOOLROWS-003 | major | residual-unchanged-at-4265dcae | chat nested tool identity | exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed. |
| TOOLROWS-004 | major | residual-unchanged-at-4265dcae | generic tool row disclosure affordance | Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome. |
| TOOLROWS-005 | major | residual-unchanged-at-4265dcae | tool row error/stopped state color | row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment. |
| TOOLROWS-008 | major | residual-unchanged-at-4265dcae | tool row expansion persistence | Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state. |
| TOOLROWS-009 | major | residual-unchanged-at-4265dcae | whole-turn process disclosure | Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs. |
| TOOLROWS-010 | critical | residual-unchanged-at-4265dcae | process/activity group rows integration | Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired. |
| TOOLROWS-011 | major | residual-unchanged-at-4265dcae | inner tool disclosure reset on turn fold | Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen. |
| TOOLROWS-012 | major | residual-unchanged-at-4265dcae | terminal rows explicit null exit | terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule. |
| TOOLROWS-013 | major | new-post-fleet45-regression-residual-unchanged-at-4265dcae | single-file tool expansion body | assemble_tool_row still passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body on generic/fallback expansion even though the oracle suppresses it because the path link/card is the only args interaction. |
| TOOLROWS-014 | critical | new-post-fleet45-regression-residual-unchanged-at-4265dcae | Auto Review denied tool rows | Assembly still does not detect/localize auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly. |
| TOOLROWS-015 | major | new-post-fleet45-regression-residual-unchanged-at-4265dcae | terminal-backed row failure state | Assembly never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. Non-ask terminal rows still fall back to base.state; the terminal card/badge logic recognizes nonzero/signal without fixing oracle row state/status. |
| TOOLROWS-016 | major | new-post-fleet45-regression-changed-not-fixed-partial-residual-at-4265dcae | ask_user_question tool rows | The fleet55 partial improvement remains but the regression is still not fixed. assembly invokes ask_question_row_model for running or result ask_user_question rows, copies summary/state/transcript, and transcript.rs emits separate native QuestionReply bubbles for answered calls. However assembly still passes AskQuestionInputs::default(), never wires revealPanel/reviewPanel or userQuestions/inbox projection facts, drops the model action selection, and native transcript rendering still sets panel: None. It therefore cannot represent answerable pending rows, late-settled rows, queued replies, reopen/review actions, or the timed-question portion of the oracle state machine. The fleet56 copy-feedback addition affects the separate reply bubble only and does not close this tool-row defect. |
| TOOLROWS-017 | minor | new-post-fleet45-regression-residual-unchanged-at-4265dcae | running tool-row shimmer/timing animation | Exact 4265dcae tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight. |

## Reproduction-index

- **TOOLROWS-002** (chat nested tool rows): Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders child ToolCallBranch rows inside a margined/padded left-bordered subCalls container; candidate emits parent and children as sibling rows and only increases left padding. Oracle: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11; packages/client/ui-chat/src/client/conversation-nodes/tool.ts:121-163,202-263`. Candidate: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:454-515,1875-1878`.
- **TOOLROWS-003** (chat nested tool identity): Inspect or render a nested relative-file call beneath a PTC parent. BrowserToolCall carries child structure before projection, but exact_tool_block removes parent_call_id/sub_calls, so nested cards/rows behave as roots. Oracle: `packages/client/ui-chat/src/client/conversation-nodes/tool.ts:121-163,202-263; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100`. Candidate: `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1638-1685`.
- **TOOLROWS-004** (generic tool row disclosure affordance): Hover a collapsed expandable tool row. Oracle fades the business glyph out/down chevron in and brightens the row; candidate keeps the business glyph and color unchanged. Oracle: `packages/client/ui-primitives/src/DisclosureRow.tsx:74-84; DisclosureRow.module.css:30-50,80-102; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1401-1434`.
- **TOOLROWS-005** (tool row error/stopped state color): Render a non-terminal isError=true result or an interrupted result without an exit capsule. Oracle keeps icon/title in normal row color and makes only summary red/warning; candidate colors the icon/title row chrome red/warning. Oracle: `packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173; packages/client/ui-primitives/src/DisclosureRow.module.css:30-40`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1248-1355`.
- **TOOLROWS-008** (tool row expansion persistence): Expand a running tool row, then let its result event arrive. The row key changes because seq changes, so the stored open key no longer matches and the row closes. Oracle: `packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35`. Candidate: `rust/apps/dsh-gpui/src/main.rs:20021-20043; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:495-496`.
- **TOOLROWS-009** (whole-turn process disclosure): Complete a simple no-tool response: oracle disables/no-chevrons the footer when no collapsible content exists, while candidate still gives it process disclosure state. Stop/error a turn: oracle keeps content always open with disabled control; candidate removes disclosure chrome from the flat row. Oracle: `packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-59; packages/client/ui-chat/src/client/contract/turn-process.ts:48-58; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:61-117`. Candidate: `rust/apps/dsh-gpui/src/main.rs:1269-1326,20021-20064; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2167-2169; unused remediation at rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs:160-183,320-390`.
- **TOOLROWS-010** (process/activity group rows integration): Open any completed turn with mixed reasoning, read/edit/search/tool activity under desktop Standard defaults. Oracle emits category icon/title process-group headers with disclosure/grouped members according to work-details mode. Candidate hides flat rows at whole-turn granularity; after opening the turn it groups only consecutive bash rows, leaving reasoning and non-bash tools ungrouped and ignoring step grouping settings. Oracle: `packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts:130-170`. Candidate: `rust/apps/dsh-gpui/src/main.rs:1269-1326,19987-20203; unused implementation at rust/crates/client/ui-chat/src/units/u115a/view.rs:974-1125,1803-1890`.
- **TOOLROWS-011** (inner tool disclosure reset on turn fold): Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the row. Oracle resets hidden inner disclosures; candidate retains tool:{seq}:{call_id} and group:{seq} in process_open_rows. Oracle: `packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:122-130; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35`. Candidate: `rust/apps/dsh-gpui/src/main.rs:20036-20043`.
- **TOOLROWS-012** (terminal rows explicit null exit): Render a settled foreground bash/pwsh result whose output ends with \n[exit code: null] and whose tool result is not itself isError. Oracle terminalFailed yields true because exitCode is explicitly null; candidate flatten() maps it to absence and leaves terminal_failed false. Oracle: `packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:88-113`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-945`.
- **TOOLROWS-013** (single-file tool expansion body): Expand a successful single-file read/write/edit row whose arguments are JSON. Oracle shows the specialized card/output without a duplicate raw-args IN body; candidate retains body_raw; when the corresponding specialized card is absent or not derivable, the generic fallback can render the raw JSON input even though the oracle suppresses it for every single-file row. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:60,71-75`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115, especially body_raw at line 98`.
- **TOOLROWS-014** (Auto Review denied tool rows): Render a result whose error is AutoReviewDeniedError/AUTO_REVIEW_DENIED. Oracle forces the generic fallback, suppresses raw input/specialized cards, and shows localized rejection/not-executed copy; candidate treats it as an ordinary tool failure and may render the denied specialized payload. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:47-59,71-76`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115; dead derivation remains at rust/crates/client/ui-tool/src/units/u127a/row.rs:184-200,706-745`.
- **TOOLROWS-015** (terminal-backed row failure state): Run a foreground bash command exiting 2 with isError=false. Oracle derives row state error from terminalFailed(terminal); candidate leaves state Ok even while terminal_exit_label can render the exit capsule. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115, especially terminal at line 30 and state at line 109`.
- **TOOLROWS-016** (ask_user_question tool rows): Render (1) a timed pending ask_user_question still present in userQuestions, (2) a late-answered timed question whose original result is pending/timeout, or (3) a queued reply awaiting admission. Oracle uses projection/inbox state to show pending/answered/closed rows and reopen/review panel actions; candidate uses default inputs, so answerable/settled/queued facts are false/None and no panel action is rendered. Oracle: `packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx:214-366,370-385; packages/client/ui-user-questions/src/client/question-reply.ts:168-241,247-286`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/assembly.rs:72-110; full but input-starved model at rust/crates/client/ui-tool/src/units/u127a/ask.rs:344-468; panel omission at rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1862`.
- **TOOLROWS-017** (running tool-row shimmer/timing animation): Open or inspect a running tool row. Oracle animates a shimmer sweep over the title/summary while the call is running; candidate leaves the same text static. Mechanical checks: tool_row_has_running_text_shimmer=false and title/summary plain SharedString=true. Oracle: `packages/client/ui-primitives/src/DisclosureRow.tsx:114-117; packages/client/ui-primitives/src/TextShimmer.tsx:37-62; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477`. Candidate: `rust/crates/client/ui-tool/src/units/u127a/render.rs:1187,1246,1353-1355`.

## Passes / fixed-or-unchanged surfaces

- **trajectory/activity ledger integration** — `pass-remains-pass`: Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources.
- **tool variant icons** — `pass-remains-pass`: u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names; render.rs is byte-identical to fleet55.
- **whole-turn elapsed duration basics** — `pass-remains-pass`: completed turn rows still use a minimum one-second duration and suppress duration for stopped/error turns; this does not mitigate TOOLROWS-009.
- **terminal failure predicate inside expanded card for nonzero/signal** — `pass-remains-pass-partial`: Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion remains TOOLROWS-015.
- **answered ask_user_question separate native reply bubble** — `pass-remains-pass`: Projection and rendering remain present. Already present at fleet56 71192adb and unchanged at exact 4265dcae, the bubble copy interaction now carries per-reply copied feedback instead of the old plain copy closure.
- **question-reply copy feedback** — `fixed-post-fleet55-subsurface`: fleet56 71192adb added copied_question_replies state; exact 4265dcae retains it byte-identically, a one-second per-reply reset task, QuestionReplyInteraction plumbing, copied/check icon switching, and an exact GPUI test. This is a positive post-fleet55 change but only a bubble chrome sub-surface; it does not close TOOLROWS-016.
- **native Think row disclosure/body rendering** — `changed-post-fleet55-not-a-tool-row-defect-closure`: u116b/reasoning.rs changed after fleet55 to add hover chevron affordance and compact markdown body parity. That improvement belongs to the thinking-row surface and does not alter the unwired process grouping or tool-row defects counted here.
- **ask_user_question running, cancelled/interrupted, and in-time answered row text/cards** — `changed-improved-but-insufficient-remains`: The fleet55 specialized-model improvement remains: running rows use ask.waiting and result rows can use ask.answered/transcript cards. It remains insufficient because timed projection inputs and panel actions are absent (TOOLROWS-016).

## Oracle comparison anchor points

Important oracle references are excerpted in:

- `static/oracle-tool-call-tree.txt` — nested `subCalls` bordered container and child identity.
- `static/oracle-disclosure-row.txt` and `static/oracle-running-shimmer.txt` — hover chevron/color and `TextShimmer`.
- `static/oracle-tool-row.txt` — row color composition, disclosure wiring, collapsed summary.
- `static/oracle-turn-process.txt` — foldable/hasContent/alwaysOpen and reset semantics.
- `static/oracle-process-groups.txt` — process-group/activity composition.
- `static/oracle-terminal.txt` — explicit-null/nonzero/signal failure semantics.
- `static/oracle-generic-tool-card.txt` — single-file suppression, Auto Review fallback, terminal failure promotion.
- `static/oracle-ask-question-row.txt` and `static/oracle-question-reply.txt` — full ask row projection/panel state machine and reply bubble nodes.
- `static/oracle-feature-checks.json` — machine-readable oracle predicates.

## Artifact inventory

- `result.json` — lane machine-readable final result.
- `pass-fail-matrix.json` — machine-readable defect/pass matrix with reproduction steps and exact oracle/candidate file-line references.
- `static/static-checks.json`, `static/exact-feature-checks.json`, `static/oracle-feature-checks.json` — exact-commit mechanical predicates.
- `static/*.txt` — line-numbered exact candidate and oracle excerpts.
- `static/fleet56-to-candidate-lane-hash-comparison.json`, `static/fleet56-to-candidate-*.diff` — direct prior-candidate delta evidence.
- `logs/binary-verification.json`, `logs/runtime-summary.json`, `logs/runtime-actions.jsonl` — freshness/serialization evidence.
- `build-manifest-copy.json` — small manifest copy.
- `commands.txt` — principal exact commands.
- `validate_static.py`, `build_matrix.py`, `finalize_report.py`, `scripts/` — small reproducibility scripts only.

## Bottom line

Exact central 4265dcae fails tool/activity-row oracle parity: all 14 fleet56 defects remain residual. Every native GPUI tool-row lane implementation file is byte-identical to fleet56 71192adb, and exact 4265dcae mechanical predicates still show flattened nested rows, discarded nested identity, missing hover chevron/running shimmer, whole-row error coloring, mutable expansion keys, absent oracle process/activity composition, no inner disclosure reset, explicit-null/nonzero terminal mishandling, missing single-file/Auto Review suppression, and input-starved ask rows. The post-fleet56 Web/tool-schema/session changes do not touch the GPUI row implementation; runtime interaction was blocked by lock contention, but exact-source evidence is conclusive.
