#!/usr/bin/env python3
"""Build fleet55 tool-rows-residual machine-readable matrix from exact-commit mechanical evidence."""
import json, pathlib, subprocess
from datetime import datetime, timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/tool-rows-residual')
C='973e20525b92dc7cd03d9f693c4dac30531dc9eb'; P54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
checks=json.loads((A/'static/static-checks.json').read_text())
oracle_head=checks['oracle_head']; oracle_dirty=checks['oracle_dirty']
defects=[
{
'id':'TOOLROWS-002','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'chat nested tool rows',
'finding':'Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent. The transcript diff from fleet54 adds QuestionReply emission but does not alter this nested-row shape.',
'oracle':'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11; packages/client/ui-chat/src/client/conversation-nodes/tool.ts:121-163,202-263',
'candidate':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:449-510,1869-1872',
'reproduction':'Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders child ToolCallBranch rows inside a margined/padded left-bordered subCalls container; candidate emits parent and children as sibling rows and only increases left padding.',
'mechanical_evidence':{'nested_children_flattened_recursive':checks['nested_children_flattened_recursive'],'nested_geometry_only_padding':checks['nested_geometry_only_padding']},
'evidence':['static/rust-transcript-key-sections.txt','static/oracle-tool-call-tree.txt','static/static-checks.json','static/fleet54-to-candidate-lane-diff.txt']},
{
'id':'TOOLROWS-003','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'chat nested tool identity',
'finding':'exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed.',
'oracle':'packages/client/ui-chat/src/client/conversation-nodes/tool.ts:121-163,202-263; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100',
'candidate':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1632-1680',
'reproduction':'Inspect or render a nested relative-file call beneath a PTC parent. BrowserToolCall carries child structure before projection, but exact_tool_block removes parent_call_id/sub_calls, so nested cards/rows behave as roots.',
'mechanical_evidence':{'exact_tool_parent_none_count':checks['exact_tool_parent_none_count'],'exact_tool_subcalls_empty_count':checks['exact_tool_subcalls_empty_count']},
'evidence':['static/rust-transcript-key-sections.txt','static/oracle-tool-call-tree.txt','static/static-checks.json']},
{
'id':'TOOLROWS-004','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'generic tool row disclosure affordance',
'finding':'Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome.',
'oracle':'packages/client/ui-primitives/src/DisclosureRow.tsx:74-84; DisclosureRow.module.css:30-50,80-102; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1401-1434',
'reproduction':'Hover a collapsed expandable tool row. Oracle fades the business glyph out/down chevron in and brightens the row; candidate keeps the business glyph and color unchanged.',
'mechanical_evidence':{'generic_has_chevron_down_outline_in_tool_row':checks['generic_has_chevron_down_outline_in_tool_row'],'generic_has_hover_in_tool_row':checks['generic_has_hover_in_tool_row'],'generic_collapsed_uses_business_icon':checks['generic_collapsed_uses_business_icon']},
'evidence':['static/rust-u127a-tool-row-exact.txt','static/oracle-disclosure-row.txt','static/oracle-tool-row.txt','static/static-checks.json']},
{
'id':'TOOLROWS-005','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'tool row error/stopped state color',
'finding':'row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment.',
'oracle':'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173; packages/client/ui-primitives/src/DisclosureRow.module.css:30-40',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1248-1355',
'reproduction':'Render a non-terminal isError=true result or an interrupted result without an exit capsule. Oracle keeps icon/title in normal row color and makes only summary red/warning; candidate colors the icon/title row chrome red/warning.',
'mechanical_evidence':{'generic_header_colors_whole_row':checks['generic_header_colors_whole_row']},
'evidence':['static/rust-u127a-tool-row-exact.txt','static/oracle-tool-row.txt','static/static-checks.json']},
{
'id':'TOOLROWS-008','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'tool row expansion persistence',
'finding':'Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state.',
'oracle':'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35',
'candidate':'rust/apps/dsh-gpui/src/main.rs:19998-20020; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:490-491',
'reproduction':'Expand a running tool row, then let its result event arrive. The row key changes because seq changes, so the stored open key no longer matches and the row closes.',
'mechanical_evidence':{'tool_key_includes_seq':checks['tool_key_includes_seq'],'tool_seq_uses_result_or_call_time':checks['tool_seq_uses_result_or_call_time']},
'evidence':['static/rust-main-key-sections.txt','static/rust-transcript-key-sections.txt','static/oracle-tool-call-tree.txt','static/static-checks.json']},
{
'id':'TOOLROWS-009','severity':'major','classification':'residual/changed-not-fixed','fleet45_overlap':'residual','surface':'whole-turn process disclosure',
'finding':'Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs.',
'oracle':'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-59; packages/client/ui-chat/src/client/contract/turn-process.ts:48-58; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:61-117',
'candidate':'rust/apps/dsh-gpui/src/main.rs:1268-1326,19998-20041; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2155-2157; unused remediation at rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs:160-183,320-390',
'reproduction':'Complete a simple no-tool response: oracle disables/no-chevrons the footer when no collapsible content exists, while candidate still gives it process disclosure state. Stop/error a turn: oracle keeps content always open with disabled control; candidate removes disclosure chrome from the flat row.',
'mechanical_evidence':{'turn_error_disclosure_removed':checks['turn_error_disclosure_removed'],'turn_control_has_no_has_content_gate_in_production':checks['turn_control_has_no_has_content_gate_in_production']},
'evidence':['static/rust-main-key-sections.txt','static/rust-transcript-key-sections.txt','static/rust-u126a-turn-process.txt','static/oracle-turn-process.txt','static/static-checks.json']},
{
'id':'TOOLROWS-010','severity':'critical','classification':'residual/changed-not-fixed','fleet45_overlap':'residual','surface':'process/activity group rows integration',
'finding':'Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired.',
'oracle':'packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts:130-170',
'candidate':'rust/apps/dsh-gpui/src/main.rs:1268-1326,19964-20155; settings-only use at rust/apps/dsh-gpui/src/main.rs:7546,7659,8541; unused implementation at rust/crates/client/ui-chat/src/units/u115a/view.rs:974-1125,1803-1890',
'reproduction':'Open any completed turn with mixed reasoning, read/edit/search/tool activity under desktop Standard defaults. Oracle emits category icon/title process-group headers with disclosure/grouped members according to work-details mode. Candidate hides flat rows at whole-turn granularity; after opening the turn it groups only consecutive bash rows, leaving reasoning and non-bash tools ungrouped and ignoring step grouping settings.',
'mechanical_evidence':{'production_render_chat_count':checks['production_render_chat_count'],'production_render_chat_node_count':checks['production_render_chat_node_count'],'production_process_group_mentions':checks['production_process_group_mentions'],'production_chat_projection_mentions':checks['production_chat_projection_mentions'],'completed_process_groups_bash_only':checks['completed_process_groups_bash_only'],'completed_process_ignores_step_grouping_settings':checks['completed_process_ignores_step_grouping_settings'],'transcript_view_mentions_in_main':checks['transcript_view_mentions_in_main'],'collapse_timing_mentions_in_main':checks['collapse_timing_mentions_in_main'],'folded_replies_mentions_in_main':checks['folded_replies_mentions_in_main']},
'evidence':['static/rust-main-key-sections.txt','static/production-integration-grep.txt','static/rust-view-process-composition-unwired.txt','static/rust-u116b-process-group.txt','static/oracle-process-groups.txt','static/static-checks.json']},
{
'id':'TOOLROWS-011','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'inner tool disclosure reset on turn fold',
'finding':'Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen.',
'oracle':'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:122-130; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35',
'candidate':'rust/apps/dsh-gpui/src/main.rs:20013-20020',
'reproduction':'Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the row. Oracle resets hidden inner disclosures; candidate retains tool:{seq}:{call_id} and group:{seq} in process_open_rows.',
'mechanical_evidence':{'turn_toggle_only_insert_remove':checks['turn_toggle_only_insert_remove']},
'evidence':['static/rust-main-key-sections.txt','static/oracle-turn-process.txt','static/static-checks.json']},
{
'id':'TOOLROWS-012','severity':'major','classification':'residual','fleet45_overlap':'residual','surface':'terminal rows explicit null exit',
'finding':'terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule.',
'oracle':'packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:88-113',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-945',
'reproduction':'Render a settled foreground bash/pwsh result whose output ends with \\n[exit code: null] and whose tool result is not itself isError. Oracle terminalFailed yields true because exitCode is explicitly null; candidate flatten() maps it to absence and leaves terminal_failed false.',
'mechanical_evidence':{'terminal_null_exit_flattened_to_success':checks['terminal_null_exit_flattened_to_success']},
'evidence':['static/rust-u127a-terminal-exact.txt','static/oracle-terminal.txt','static/static-checks.json']},
{
'id':'TOOLROWS-013','severity':'major','classification':'new-post-fleet45-regression-residual','fleet45_overlap':'new-post-fleet45-regression','surface':'single-file tool expansion body',
'finding':'The post-fleet45 regression remains: assemble_tool_row passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body even though the oracle suppresses it because the path link/card is the only args interaction.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:60,71-75',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115, especially body_raw at line 98',
'reproduction':'Expand a successful single-file read/write/edit row whose arguments are JSON. Oracle shows the specialized card/output without a duplicate raw-args IN body; candidate retains body_raw and can render the raw JSON input alongside the card when no specialized card branch suppresses it.',
'mechanical_evidence':{'assembly_single_file_body_suppression_absent':checks['assembly_single_file_body_suppression_absent'],'single_file_body_raw_suppressed':checks['single_file_body_raw_suppressed']},
'evidence':['static/rust-u127a-assembly-exact.txt','static/oracle-generic-tool-card.txt','static/static-checks.json']},
{
'id':'TOOLROWS-014','severity':'critical','classification':'new-post-fleet45-regression-residual','fleet45_overlap':'new-post-fleet45-regression','surface':'Auto Review denied tool rows',
'finding':'The post-fleet45 regression remains: assembly does not detect/localize auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:47-59,71-76',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115; dead derivation remains at rust/crates/client/ui-tool/src/units/u127a/row.rs:184-200,706-745',
'reproduction':'Render a result whose error is AutoReviewDeniedError/AUTO_REVIEW_DENIED. Oracle forces the generic fallback, suppresses raw input/specialized cards, and shows localized rejection/not-executed copy; candidate treats it as an ordinary tool failure and may render the denied specialized payload.',
'mechanical_evidence':{'assembly_auto_review_fallback_absent':checks['assembly_auto_review_fallback_absent']},
'evidence':['static/rust-u127a-assembly-exact.txt','static/rust-u127a-row-auto-review-exact.txt','static/oracle-generic-tool-card.txt','static/static-checks.json']},
{
'id':'TOOLROWS-015','severity':'major','classification':'new-post-fleet45-regression-residual','fleet45_overlap':'new-post-fleet45-regression','surface':'terminal-backed row failure state',
'finding':'The post-fleet45 regression remains: assembly never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. It now allows the ask model to override state for ask rows, but non-ask terminal rows still fall back to base.state; the terminal card/badge logic recognizes nonzero/signal without fixing oracle row state/status.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-115, especially terminal at line 30 and state at line 109',
'reproduction':'Run a foreground bash command exiting 2 with isError=false. Oracle derives row state error from terminalFailed(terminal); candidate leaves state Ok even while terminal_exit_label can render the exit capsule.',
'mechanical_evidence':{'assembly_terminal_failure_promotion_absent':checks['assembly_terminal_failure_promotion_absent'],'terminal_failure_promoted':checks['terminal_failure_promoted']},
'evidence':['static/rust-u127a-assembly-exact.txt','static/rust-u127a-terminal-exact.txt','static/oracle-generic-tool-card.txt','static/oracle-terminal.txt','static/static-checks.json']},
{
'id':'TOOLROWS-016','severity':'major','classification':'new-post-fleet45-regression-changed-not-fixed-partial','fleet45_overlap':'new-post-fleet45-regression','surface':'ask_user_question tool rows',
'finding':'973e2052 materially improved but did not fix this regression. assembly now invokes ask_question_row_model for running or result ask_user_question rows, copies summary/state/transcript, and renders answered cards; transcript.rs also emits separate native QuestionReply bubbles for answered calls. However assembly still passes AskQuestionInputs::default(), discards ask.body_raw/output/action/action_label, never wires revealPanel/reviewPanel or userQuestions/inbox projection facts, and therefore cannot represent answerable pending rows, late-settled rows, queued replies, reopen/review actions, or the full oracle state machine.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx:214-366,370-385; packages/client/ui-user-questions/src/client/question-reply.ts:168-241,247-286',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:72-110; full but input-starved model at rust/crates/client/ui-tool/src/units/u127a/ask.rs:294-468; separate bubble projection/render at rust/crates/client/ui-chat/src/units/u115a/transcript.rs:502-531,632-649,1892-1905',
'reproduction':'Render (1) a timed pending ask_user_question still present in userQuestions, (2) a late-answered timed question whose original result is pending/timeout, or (3) a queued reply awaiting admission. Oracle uses projection/inbox state to show pending/answered/closed rows and reopen/review panel actions; candidate uses default inputs, so answerable/settled/queued facts are false/None and no panel action is rendered. A simple in-time answered call now does show an answered transcript card and separate reply bubble, so that narrow fleet54 subdefect is fixed.',
'mechanical_evidence':{'assembly_ask_question_running_summary_partial':checks['assembly_ask_question_running_summary_partial'],'ask_question_absent_old_predicate':checks['assembly_ask_question_absent'],'ask_question_model_absent_old_predicate':checks['assembly_ask_question_model_absent'],'ask_question_only_summary_old_predicate':checks['assembly_ask_question_only_summary_used'],'exact_ask_inputs_default':'AskQuestionInputs::default() at assembly.rs:79','exact_action_fields_dropped':'assembly.rs copies summary/transcript/state only; no body_raw/output/action/action_label projection'},
'evidence':['static/rust-u127a-assembly-exact.txt','static/rust-transcript-key-sections.txt','static/rust-u127a-ask-dead-inputs.txt','static/oracle-ask-question-row.txt','static/fleet54-to-candidate-assembly.diff','static/static-checks.json']},
{
'id':'TOOLROWS-017','severity':'minor','classification':'new-post-fleet45-regression-residual','fleet45_overlap':'new-post-fleet45-regression','surface':'running tool-row shimmer/timing animation',
'finding':'Exact 973e2052 tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight.',
'oracle':'packages/client/ui-primitives/src/DisclosureRow.tsx:114-117; packages/client/ui-primitives/src/TextShimmer.tsx:37-62; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1187,1246,1353-1355',
'reproduction':'Open or inspect a running tool row. Oracle animates a shimmer sweep over the title/summary while the call is running; candidate leaves the same text static. Mechanical checks: tool_row_has_running_text_shimmer=false and title/summary plain SharedString=true.',
'mechanical_evidence':{'tool_row_has_running_text_shimmer':checks['tool_row_has_running_text_shimmer'],'tool_row_title_plain_sharedstring':checks['tool_row_title_plain_sharedstring'],'tool_row_summary_plain_sharedstring':checks['tool_row_summary_plain_sharedstring']},
'evidence':['static/rust-u127a-tool-row-exact.txt','static/oracle-running-shimmer.txt','static/static-checks.json']}
]
passes=[
{'surface':'trajectory/activity ledger integration','classification':'pass-remains-pass','note':'Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources.','evidence':['static/static-checks.json']},
{'surface':'tool variant icons','classification':'pass-remains-pass','note':'u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names; render.rs is byte-identical to fleet54 for this lane surface.','evidence':['static/rust-u127a-tool-row-exact.txt','static/oracle-tool-row.txt','static/lane-file-hash-comparison.json','static/static-checks.json']},
{'surface':'whole-turn elapsed duration basics','classification':'pass-remains-pass','note':'completed_turn_rows still uses a minimum one-second duration and suppresses duration for stopped/error turns. This does not mitigate the disclosure-gate failure TOOLROWS-009.','evidence':['static/rust-main-key-sections.txt','static/oracle-turn-process.txt']},
{'surface':'terminal failure predicate inside expanded card for nonzero/signal','classification':'pass-remains-pass-partial','note':'Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion regressed as TOOLROWS-015.','evidence':['static/rust-u127a-terminal-exact.txt','static/oracle-terminal.txt']},
{'surface':'answered ask_user_question separate native reply bubble','classification':'fixed-subsurface-new-pass','note':'New at 973e2052: browser transcript projection emits Row::QuestionReply for in-time answered tool results and user-question-reply context rows, renders it through question_reply_bubble, and has an exact unit test. This matches the oracle question-reply node/bubble surface, but does not close the tool-row state/panel defect TOOLROWS-016.','oracle':'packages/client/ui-user-questions/src/client/question-reply.ts:168-241,247-286; packages/client/ui-user-questions/src/client/QuestionReplyView.tsx:18-44','candidate':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:502-531,632-649,1892-1905,2265-2299','evidence':['static/rust-transcript-key-sections.txt','static/fleet54-to-candidate-lane-diff.txt']},
{'surface':'ask_user_question running and in-time answered row text/cards','classification':'changed-improved-but-insufficient','note':'New at 973e2052: running rows still use ask.waiting and result rows can now use ask.answered plus an answered transcript card. This is real forward motion but remains insufficient because projection inputs and panel actions are absent (TOOLROWS-016).','evidence':['static/rust-u127a-assembly-exact.txt','static/fleet54-to-candidate-assembly.diff','static/static-checks.json']}
]
out={'lane':'tool-rows-residual','candidate_commit':C,'central_commit':C,'generated_at':utc(),'oracle_head':oracle_head,'oracle_dirty':oracle_dirty,'fleet45_baseline':'inherited through fleet54 lane IDs; classification recorded per item','fleet54_baseline':{'commit':P54,'artifact':'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/tool-rows-residual','note':'used as prior evidence only; every predicate regenerated against exact 973e2052'},'defects':defects,'passes':passes,'pass_count':len(passes),'defect_count':len(defects),'runtime':{'status':'pending-runtime-lock-or-launch','binary_built_at':'2026-11-29T12:16:25.255056+00:00'},'fleet54_delta':{'changed_lane_files':checks['lane_files_different_from_fleet54'],'render_cards_row_unchanged_from_fleet54':True,'ask_feature_files_changed':['rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-tool/src/units/u127a/assembly.rs'],'evidence':['static/lane-file-hash-comparison.json','static/fleet54-to-candidate-assembly.diff','static/fleet54-to-candidate-main.diff']}}
(A/'pass-fail-matrix.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps({'wrote':str(A/'pass-fail-matrix.json'),'defect_count':len(defects),'pass_count':len(passes)}))
