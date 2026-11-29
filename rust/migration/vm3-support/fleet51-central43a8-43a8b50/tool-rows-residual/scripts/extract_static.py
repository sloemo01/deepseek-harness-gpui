#!/usr/bin/env python3
"""Exact-commit static extraction for fleet51 tool-rows-residual. Reads Rust through git show only; oracle is read-only."""
import json, pathlib, subprocess, re
from datetime import datetime, timezone
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/tool-rows-residual')
outdir=A/'static'; outdir.mkdir(parents=True,exist_ok=True)
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_text(path): return subprocess.check_output(['git','-C',str(R),'show',f'{C}:{path}'],text=True)
def oracle_text(path): return (O/path).read_text()
def numbered(text,a,b):
 lines=text.splitlines(); return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(max(1,a),min(b,len(lines))+1))
def find_line(text, needle, start=1):
 for i,line in enumerate(text.splitlines(),1):
  if i>=start and needle in line: return i
 raise KeyError(needle)
def rust_range(path, needle, before, after, occurrence=1):
 text=git_text(path); pos=0; line=1
 for _ in range(occurrence):
  found=find_line(text,needle,pos); pos=found+1
  line=found
 return numbered(text,line-before,line+after)
def oracle_range(path, needle, before, after, occurrence=1):
 text=oracle_text(pathlib.Path(path)); pos=0; line=1
 for _ in range(occurrence):
  found=find_line(text,needle,pos); pos=found+1
  line=found
 return numbered(text,line-before,line+after)
def grep(pattern, paths):
 cmd=['git','-C',str(R),'grep','-n',pattern,C,'--']+paths
 p=subprocess.run(cmd,text=True,capture_output=True)
 return p.stdout
snips={}
# Nested rows and nested identity.
snips['rust-nested-tool-rows.txt'] = (
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','fn push_browser_tool',0,62)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','fn exact_tool_block',0,58)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','.pl(px((depth as f32) * 16.0))',30,8)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs','parent_call_id',8,18)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/row.rs','parent_call_id',8,18)
)
snips['oracle-nested-tool-rows.txt'] = (
 oracle_range('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx','function ToolCallBranch',0,45)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css','.subCalls',3,10)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/models/tool-call-model.ts','parentCallId',18,24,1)
)
# Generic row rendering and oracle disclosure/color behavior.
snips['rust-generic-tool-row.txt'] = (
 rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','pub fn tool_row(',0,40)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','let row_color = match model.state',0,72)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','if expandable {',18,54)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','if open {',0,95)
)
snips['oracle-generic-tool-row.txt'] = (
 oracle_range('packages/client/ui-primitives/src/DisclosureRow.tsx','export const DisclosureRow',0,82)+'\n'+
 oracle_range('packages/client/ui-primitives/src/DisclosureRow.module.css','.leading',0,74)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx','exitLabel === null && state === \'error\'',20,18)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx','<DisclosureRow',0,28)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css','.errorSummary',8,14)
)
# Assembly/card state and terminal exit handling.
snips['rust-tool-assembly.txt'] = (
 rust_range('rust/crates/client/ui-tool/src/units/u127a/assembly.rs','pub fn assemble_tool_row(',0,90)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs','pub fn terminal_failed',0,30)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs','fn parse_exit_status',0,32)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/cards.rs','let output = single_result_text(result)?;',0,31)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/row.rs','fn derive_auto_review_denial',0,30)+'\n'+
 rust_range('rust/crates/client/ui-tool/src/units/u127a/ask.rs','pub fn ask_question_row_model',0,25)
)
snips['oracle-generic-card.txt'] = (
 oracle_range('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx','const terminal = terminalCardModel',18,43)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts','export function terminalFailed',0,29)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts','function parseExitStatus',0,35)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts','export function terminalExitLabel',0,22)+'\n'+
 oracle_range('packages/client/ui-tool/src/client/tool/models/auto-review-denial.ts','export function localizeAutoReviewDenial',0,45)
)
# Icons.
snips['rust-tool-icons.txt'] = rust_range('rust/crates/client/ui-tool/src/units/u127a/row.rs','pub fn classify_tool',0,26)+'\n'+rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','fn icon_name',0,18)
snips['oracle-tool-icons.txt'] = oracle_range('packages/client/ui-tool/src/client/tool/models/tool-call-model.ts','const TOOL_VARIANTS',0,38)+'\n'+oracle_range('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx','const VARIANT_ICONS',0,14)
# Expansion, turn control, bash-only process filtering.
snips['rust-expansion-and-turn-control.txt'] = (
 rust_range('rust/apps/dsh-gpui/src/main.rs','fn completed_turn_rows(',0,65)+'\n'+
 rust_range('rust/apps/dsh-gpui/src/main.rs','fn completed_process_rows(',0,70)+'\n'+
 rust_range('rust/apps/dsh-gpui/src/main.rs','let browser_rows = browser_rows_tail_within(',12,36)+'\n'+
 rust_range('rust/apps/dsh-gpui/src/main.rs','Row::Tool { seq, call_id, .. } => Some(format!("tool:{seq}:{call_id}"))',15,44)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','Row::TurnStatus {',0,92)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','seq: browser_seq(call.result_seq.unwrap_or(call.time))',8,8)
)
snips['oracle-turn-control.txt'] = (
 oracle_range('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx','export const TurnProcessNodeView',0,53)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/contract/turn-process.ts','export interface TurnProcessSpec',0,22)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx','disclosureReset',18,75)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/chat/use-disclosure.ts','export function useDisclosure',0,34)
)
# Process grouping integration and oracle authority.
snips['rust-process-group-production-gap.txt'] = (
 rust_range('rust/apps/dsh-gpui/src/main.rs','fn completed_process_rows(',0,70)+'\n'+
 rust_range('rust/apps/dsh-gpui/src/main.rs','let browser_rows = browser_rows_tail_within(',12,36)+'\n'+
 rust_range('rust/apps/dsh-gpui/src/main.rs','fn sync_chat_preference_rows',0,35)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/transcript.rs','Project the lossless browser transcript',0,20)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/view.rs','pub fn render_chat(',0,90)+'\n'+
 rust_range('rust/crates/client/ui-chat/src/units/u115a/view.rs','fn process_group_row(',0,65)
)
snips['oracle-process-group-rules.txt'] = (
 oracle_range('packages/client/ui-chat/src/client/conversation-nodes/README.md','## Display modes',0,36)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/conversation-nodes/README.md','| Input | Membership and segmentation |',0,28)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts','for (const key of input.readTurn(this.turn))',18,24)+'\n'+
 oracle_range('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts','export function processActivity',0,35)
)
# Shimmer/running text.
snips['rust-running-shimmer.txt'] = rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','.child(SharedString::from(model.title.clone()))',24,8)+'\n'+rust_range('rust/crates/client/ui-tool/src/units/u127a/render.rs','.child(SharedString::from(summary_text.clone()))',20,8)
snips['oracle-running-shimmer.txt'] = oracle_range('packages/client/ui-primitives/src/DisclosureRow.tsx','<TextShimmer active={running}',14,12)+'\n'+oracle_range('packages/client/ui-primitives/src/TextShimmer.tsx','export const TextShimmer',8,25)+'\n'+oracle_range('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx','running={running}',8,10)
# Write snippets.
for name,text in snips.items(): (outdir/name).write_text(text)
# Complete-file exact-commit checks.
main=git_text('rust/apps/dsh-gpui/src/main.rs')
transcript=git_text('rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
render=git_text('rust/crates/client/ui-tool/src/units/u127a/render.rs')
assembly=git_text('rust/crates/client/ui-tool/src/units/u127a/assembly.rs')
cards=git_text('rust/crates/client/ui-tool/src/units/u127a/cards.rs')
view=git_text('rust/crates/client/ui-chat/src/units/u115a/view.rs')
cargo=git_text('rust/apps/dsh-gpui/Cargo.toml')
tool_row_section=render[render.find('pub fn tool_row('):]
exact_section=transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
oracle_head=subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip()
subject=subprocess.check_output(['git','-C',str(R),'log','-1','--format=%H %cI %s',C],text=True).strip()
checks={
 'extracted_at':utc(), 'candidate_commit':C, 'oracle_head':oracle_head, 'candidate_subject':subject,
 'trajectory_dependency_present':'dsh-client-ui-trajectory' in cargo,
 'trajectory_production_view_present':'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
 'nested_children_flattened_recursive':'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
 'nested_geometry_only_padding':'.pl(px((depth as f32) * 16.0))' in transcript,
 'exact_tool_parent_none_count':exact_section.count('parent_call_id: None'),
 'exact_tool_subcalls_empty_count':exact_section.count('sub_calls: Vec::new()'),
 'generic_tool_row_has_hover_preview':'chevron-down-outline' in tool_row_section or 'group_hover' in tool_row_section or '.hover(' in tool_row_section,
 'generic_header_colors_whole_row':'.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'tool_key_includes_seq':'format!("tool:{seq}:{call_id}")' in main,
 'tool_seq_uses_result_or_call_time':'call.result_seq.unwrap_or(call.time)' in transcript,
 'turn_error_disclosure_removed':'let disclosure = if replacement_status { None } else { process };' in transcript,
 'oracle_process_render_chat_invocations_in_main':main.count('render_chat('),
 'oracle_process_group_mentions_in_main':main.count('process_group'),
 'production_manual_flat_rows':'browser_rows_tail_within(' in main and 'merge_turn_tail_rows(base_rows, turn_tail_rows)' in main,
 'production_manual_bash_only_grouping':'let mut bash_group: Option<(u64, u64, usize)> = None;' in main and 'name == "bash"' in main,
 'turn_toggle_only_insert_remove':'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
 'terminal_null_exit_flattened_to_success':'.flatten()' in cards[cards.find('pub fn terminal_failed'):cards.find('pub fn terminal_exit_label')],
 'assembly_has_terminal_failure_state_promotion':'terminal_failed' in assembly,
 'assembly_has_single_file_body_suppression':'single_file' in assembly,
 'assembly_body_raw_unconditional_base':'body_raw: base.body_raw' in assembly,
 'assembly_has_auto_review_specialization':'auto_review' in assembly,
 'assembly_has_ask_question_model':'ask_question_row_model' in assembly,
 'render_has_running_text_shimmer':'text_shimmer' in render,
 'whole_turn_min_duration_present':'.max(1000)' in main[main.find('fn completed_turn_rows('):main.find('fn completed_process_rows(')],
 'settings_values_used_for_settings_rows':'self.transcript_settings.update' in main,
 'files':sorted(snips),
}
(outdir/'static-checks.json').write_text(json.dumps(checks,indent=2)+'\n')
(outdir/'production-integration-grep.txt').write_text('## production integration grep at exact candidate\n'+grep('render_chat\\|process_group\\|browser_rows_tail_within\\|merge_turn_tail_rows\\|completed_process_rows',['rust/apps/dsh-gpui/src/main.rs'])+'\n## transcript settings grep in main\n'+grep('transcriptView\\|collapseTiming\\|foldedReplies',['rust/apps/dsh-gpui/src/main.rs'])+'\n## shimmer grep in u127a\n'+grep('text_shimmer\\|TextShimmer',['rust/crates/client/ui-tool/src/units/u127a']))
meta={'extracted_at':checks['extracted_at'],'candidate_commit':C,'oracle_head':oracle_head,'candidate_subject':subject,'files':sorted(snips)}
(outdir/'extract-meta.json').write_text(json.dumps(meta,indent=2)+'\n')
print(json.dumps(checks,indent=2))
