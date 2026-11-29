#!/usr/bin/env python3
import json,pathlib
from datetime import datetime,timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/tool-rows-residual')
C='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
checks=json.loads((A/'static/static-checks.json').read_text())
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
defects=[
{
'id':'TOOLROWS-002','severity':'major','classification':'residual','surface':'chat nested tool rows',
'finding':'Nested subcalls are still recursively emitted as sibling flat rows and indented only by depth*16px padding; the oracle nested bordered subCalls container remains absent.',
'oracle':'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100; ToolCallTree.module.css:5-11',
'candidate':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:440-495,1790-1794',
'reproduction':'Open a session containing a run_code/PTC parent with nested dispatch calls. Oracle renders child ToolCallBranch rows inside a margined/padded left-bordered subCalls container; candidate emits parent and children as sibling rows and only increases left padding.',
'evidence':['static/rust-transcript-nested.txt','static/rust-transcript-native-tool.txt','static/oracle-tool-call-tree.txt','static/static-checks.json']},
{
'id':'TOOLROWS-003','severity':'major','classification':'residual','surface':'chat nested tool identity',
'finding':'exact_tool_block still hard-codes parent_call_id: None twice and sub_calls: Vec::new() twice, discarding nested parent/child identity whenever exact tool blocks are reconstructed.',
'oracle':'packages/client/ui-chat/src/client/conversation-nodes/tool.ts:121-163,202-263; packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-100',
'candidate':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1553-1601',
'reproduction':'Inspect or render a nested relative-file call beneath a PTC parent. BrowserToolCall carries child structure before projection, but exact_tool_block removes parent_call_id/sub_calls, so nested cards/rows behave as roots.',
'evidence':['static/rust-transcript-exact-tool.txt','static/oracle-tool-call-tree.txt','static/static-checks.json']},
{
'id':'TOOLROWS-004','severity':'major','classification':'residual','surface':'generic tool row disclosure affordance',
'finding':'Collapsed expandable rows still always use the business glyph and have no hover down-chevron preview or hover color transition. Exact-candidate tool_row contains no chevron-down-outline, hover, on_hover, or group_hover in its row chrome.',
'oracle':'packages/client/ui-primitives/src/DisclosureRow.tsx:74-84; DisclosureRow.module.css:30-50,80-102; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1401-1434',
'reproduction':'Hover a collapsed expandable tool row. Oracle fades the business glyph out/down chevron in and brightens the row; candidate keeps the business glyph and color unchanged.',
'evidence':['static/rust-u127a-tool-row.txt','static/oracle-disclosure-row.txt','static/oracle-tool-row.txt','static/static-checks.json']},
{
'id':'TOOLROWS-005','severity':'major','classification':'residual','surface':'tool row error/stopped state color',
'finding':'row_color red/warning is still applied to the entire header and inherited by the leading glyph/title. Oracle keeps row chrome in the normal inherited color and colors only the collapsed summary segment.',
'oracle':'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:310-318; ToolRow.module.css:165-173; packages/client/ui-primitives/src/DisclosureRow.module.css:30-40',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1203-1228,1248-1355',
'reproduction':'Render a non-terminal isError=true result or an interrupted result without an exit capsule. Oracle keeps icon/title in normal row color and makes only summary red/warning; candidate colors the icon/title row chrome red/warning.',
'evidence':['static/rust-u127a-tool-row.txt','static/oracle-tool-row.txt','static/static-checks.json']},
{
'id':'TOOLROWS-008','severity':'major','classification':'residual','surface':'tool row expansion persistence',
'finding':'Expansion keys still include mutable row seq (tool:{seq}:{call_id}); seq switches from call.time to result_seq when the result arrives, losing manual expansion state.',
'oracle':'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx:84-99; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35',
'candidate':'rust/apps/dsh-gpui/src/main.rs:20043-20065; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:481-483',
'reproduction':'Expand a running tool row, then let its result event arrive. The row key changes because seq changes, so the stored open key no longer matches and the row closes.',
'evidence':['static/rust-main-production-transcript.txt','static/rust-transcript-nested.txt','static/oracle-tool-call-tree.txt','static/static-checks.json']},
{
'id':'TOOLROWS-009','severity':'major','classification':'residual/changed-not-fixed','surface':'whole-turn process disclosure',
'finding':'Production still lacks the oracle foldable+hasContent+alwaysOpen gate. Every completed turn row receives disclosure interaction without a content check, while stopped/error rows remove the control instead of retaining disabled always-open chrome. The corrected u126a/u115a implementation exists but is not used by production main.rs.',
'oracle':'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:14-59; packages/client/ui-chat/src/client/contract/turn-process.ts:48-58; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:61-117',
'candidate':'rust/apps/dsh-gpui/src/main.rs:1267-1325,19779-19805,20043-20086; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2052-2129; unused remediation at rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs:160-183,320-390',
'reproduction':'Complete a simple no-tool response: oracle disables/no-chevrons the footer when no collapsible content exists, while candidate still gives it process disclosure state. Stop/error a turn: oracle keeps content always open with disabled control; candidate removes disclosure chrome from the flat row.',
'evidence':['static/rust-main-completed-process-rows.txt','static/rust-main-production-transcript.txt','static/rust-transcript-turnstatus.txt','static/rust-u126a-turn-process.txt','static/oracle-turn-process.txt','static/static-checks.json']},
{
'id':'TOOLROWS-010','severity':'critical','classification':'residual/changed-not-fixed','surface':'process/activity group rows integration',
'finding':'Production GPUI transcript still bypasses oracle process-group/activity-row composition: exact main.rs has zero render_chat, render_chat_node, process_group, and ChatProjection references. The candidate still has only a bash-only completed-turn regrouping hack inside completed_process_rows and leaves transcriptView/collapseTiming/foldedReplies as settings-surface state; the fuller u115a/u116b process composition remains unwired.',
'oracle':'packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts:120-170; process-activity.ts:130-170',
'candidate':'rust/apps/dsh-gpui/src/main.rs:1267-1325,19779-19805; settings-only use at rust/apps/dsh-gpui/src/main.rs:7595-7625,7708-7738,8588-8605; unused implementation at rust/crates/client/ui-chat/src/units/u115a/view.rs:974-1125,1803-1890',
'reproduction':'Open any completed turn with mixed reasoning, read/edit/search/tool activity under desktop Standard defaults. Oracle emits category icon/title process-group headers with disclosure/grouped members according to work-details mode. Candidate hides flat rows at whole-turn granularity; after opening the turn it groups only consecutive bash rows, leaving reasoning and non-bash tools ungrouped and ignoring step grouping settings.',
'evidence':['static/rust-main-completed-process-rows.txt','static/rust-main-production-transcript.txt','static/rust-main-settings-only.txt','static/rust-view-process-composition-unwired.txt','static/rust-u116b-process-group.txt','static/oracle-process-groups.txt','static/production-integration-grep.txt','static/static-checks.json']},
{
'id':'TOOLROWS-011','severity':'major','classification':'residual','surface':'inner tool disclosure reset on turn fold',
'finding':'Turn toggling still only inserts/removes the turn key in process_open_rows and never advances a reset generation or removes inner row keys; manually expanded inner rows remain expanded after collapse/reopen.',
'oracle':'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:122-130; packages/client/ui-chat/src/client/chat/use-disclosure.ts:11-35',
'candidate':'rust/apps/dsh-gpui/src/main.rs:20058-20070',
'reproduction':'Expand a tool row inside a completed turn, collapse the whole-turn process control, reopen the turn, and inspect the row. Oracle resets hidden inner disclosures; candidate retains tool:{seq}:{call_id} and group:{seq} in process_open_rows.',
'evidence':['static/rust-main-production-transcript.txt','static/oracle-turn-process.txt','static/static-checks.json']},
{
'id':'TOOLROWS-012','severity':'major','classification':'residual','surface':'terminal rows explicit null exit',
'finding':'terminal_failed still calls exit_code.flatten(), discarding the explicit-null state. An output ending in [exit code: null] is treated as success instead of oracle failure/noExitCode capsule.',
'oracle':'packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts:88-113',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/cards.rs:938-945',
'reproduction':'Render a settled foreground bash/pwsh result whose output ends with \\n[exit code: null] and whose tool result is not itself isError. Oracle terminalFailed yields true because exitCode is explicitly null; candidate flatten() maps it to absence and leaves terminal_failed false.',
'evidence':['static/rust-u127a-terminal.txt','static/oracle-terminal.txt','static/static-checks.json']},
{
'id':'TOOLROWS-013','severity':'major','classification':'new-post-fleet45-regression-residual','surface':'single-file tool expansion body',
'finding':'The post-fleet45 regression remains: assemble_tool_row passes base.body_raw unconditionally and contains no single_file suppression. Single-file read/write/edit rows can expose the raw JSON args body even though the oracle suppresses it because the path link/card is the only args interaction.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:60,71-75',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-110',
'reproduction':'Expand a successful single-file read/write/edit row whose arguments are JSON. Oracle shows the specialized card/output without a duplicate raw-args IN body; candidate retains body_raw and can render the raw JSON input alongside the card.',
'evidence':['static/rust-u127a-assembly.txt','static/oracle-generic-tool-card.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
{
'id':'TOOLROWS-014','severity':'critical','classification':'new-post-fleet45-regression-residual','surface':'Auto Review denied tool rows',
'finding':'The post-fleet45 regression remains: assembly does not detect/localize auto_review_denial, does not suppress specialized cards or raw input, and does not replace output/error summary with the oracle denial copy. The data is still derived in row.rs but dropped by assembly.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:47-59,71-76',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-110; dead derivation remains at rust/crates/client/ui-tool/src/units/u127a/row.rs:184-200,706-745',
'reproduction':'Render a result whose error is AutoReviewDeniedError/AUTO_REVIEW_DENIED. Oracle forces the generic fallback, suppresses raw input/specialized cards, and shows localized rejection/not-executed copy; candidate treats it as an ordinary tool failure and may render the denied specialized payload.',
'evidence':['static/rust-u127a-assembly.txt','static/rust-u127a-ask-dead-inputs.txt','static/oracle-generic-tool-card.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
{
'id':'TOOLROWS-015','severity':'major','classification':'new-post-fleet45-regression-residual','surface':'terminal-backed row failure state',
'finding':'The post-fleet45 regression remains: assembly passes base.state directly and never promotes an otherwise successful terminal result with nonzero exit/signal to ToolRowState::Error. The terminal card/badge logic still recognizes nonzero/signal, but the oracle row state/status no longer matches.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx:55-59',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:20-110',
'reproduction':'Run a foreground bash command exiting 2 with isError=false. Oracle derives row state error from terminalFailed(terminal); candidate leaves state Ok even while terminal_exit_label can render the exit capsule.',
'evidence':['static/rust-u127a-assembly.txt','static/oracle-generic-tool-card.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
{
'id':'TOOLROWS-016','severity':'major','classification':'new-post-fleet45-regression-changed-not-fixed-partial','surface':'ask_user_question tool rows',
'finding':'4e9cc501 changed but did not fix this regression. assembly now calls ask_question_row_model only for a Running ask_user_question and only copies its summary; it passes AskQuestionInputs::default(), discards state/transcript/action, still hard-codes ask_question: None, and leaves settled/cancelled/interrupted/pending rows on the generic row path. Oracle renders answered/unanswered transcripts, waiting/pending/cancelled/interrupted summaries, and panel actions through the keyed toolview.',
'oracle':'packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx:214-366,370-385',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/assembly.rs:9,72-96; full but unwired model at rust/crates/client/ui-tool/src/units/u127a/ask.rs:339-455',
'reproduction':'Render a settled or answerable ask_user_question call. Oracle uses the specialized question transcript/card rather than generic raw input/output; candidate still has ask_question=None in the render model. A running call now shows the waiting summary, but no question inputs, answers, panel action, or specialized card are projected.',
'evidence':['static/rust-u127a-assembly.txt','static/rust-u127a-ask-dead-inputs.txt','static/oracle-ask-question-row.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
{
'id':'TOOLROWS-017','severity':'minor','classification':'new-post-fleet45-regression-residual','surface':'running tool-row shimmer/timing animation',
'finding':'Exact 4e9cc501 tool_row computes/passes running state but renders title and summary as plain SharedString values; no text_shimmer use exists in u127a render. Oracle DisclosureRow wraps title/collapsed content in TextShimmer active={running}, producing the running activity highlight.',
'oracle':'packages/client/ui-primitives/src/DisclosureRow.tsx:114-117; packages/client/ui-primitives/src/TextShimmer.tsx:37-62; packages/client/ui-tool/src/client/tool/components/ToolRow.tsx:462-477',
'candidate':'rust/crates/client/ui-tool/src/units/u127a/render.rs:1181-1360',
'reproduction':'Open or inspect a running tool row. Oracle animates a shimmer sweep over the title/summary while the call is running; candidate leaves the same text static. Mechanical checks: tool_row_has_running_text_shimmer=false and title/summary plain SharedString=true.',
'evidence':['static/rust-running-shimmer.txt','static/oracle-running-shimmer.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
]
passes=[
{'surface':'trajectory/activity ledger integration','classification':'pass-remains-pass','note':'Production wiring remains present: dsh-client-ui-trajectory dependency, NativeSessionView::Trajectory, and trajectory_table clone are still in exact main/Cargo sources.','evidence':['static/static-checks.json']},
{'surface':'tool variant icons','classification':'pass-remains-pass','note':'u127a icon_name still maps search/read/bash/write/edit/code/others to the oracle-shaped glyph names.','evidence':['static/rust-u127a-tool-row.txt','static/oracle-tool-row.txt']},
{'surface':'whole-turn elapsed duration basics','classification':'pass-remains-pass','note':'completed_turn_rows still uses a minimum one-second duration and suppresses duration for stopped/error turns. This does not mitigate the disclosure-gate failure TOOLROWS-009.','evidence':['static/rust-main-completed-process-rows.txt','static/oracle-turn-process.txt']},
{'surface':'terminal failure predicate inside expanded card for nonzero/signal','classification':'pass-remains-pass-partial','note':'Nonzero/signal settled executions still affect terminal card failure coloring and exit labels; explicit null remains TOOLROWS-012 and whole-row state promotion regressed as TOOLROWS-015.','evidence':['static/rust-u127a-terminal.txt','static/oracle-terminal.txt']},
{'surface':'ask_user_question running summary text','classification':'changed-improved-but-insufficient','note':'New in 4e9cc501: a running ask_user_question row copies ask.waiting from ask_question_row_model. This is only a partial summary improvement and does not close TOOLROWS-016 because the specialized render model, inputs, transcripts, state transitions, and panel actions remain absent.','evidence':['static/rust-u127a-assembly.txt','static/fleet53-to-candidate-assembly.diff','static/static-checks.json']},
]
matrix={
 'lane':'tool-rows-residual','candidate_commit':C,'central_commit':C,'generated_at':utc(),'oracle_head':checks.get('oracle_head'),'oracle_dirty':checks.get('oracle_dirty'),
 'fleet45_baseline':'fleet45-central028-94dca89','fleet53_baseline':'fleet53-central6839-6839679','defects':defects,'passes':passes,'pass_count':len(passes),'defect_count':len(defects),
 'runtime':{'status':'pending runtime serialization probe','binary_verification':'logs/binary-verification.json','launch_performed':False},
 'fleet53_delta':'Only rust/apps/dsh-gpui/src/main.rs and rust/crates/client/ui-tool/src/units/u127a/assembly.rs differ among lane-relevant files. The main.rs diff is unrelated to transcript row composition; the assembly diff adds a partial running ask_user_question summary but no specialized ask_question model. All row predicates were re-evaluated against exact 4e9cc501 source, not copied from fleet53.'
}
(A/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
print(json.dumps({'defect_count':len(defects),'pass_count':len(passes)},indent=2))
