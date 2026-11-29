#!/usr/bin/env python3
import json, pathlib, subprocess, hashlib
C='94dca89161d346718661593dcac0d0b06be36273'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/tool-rows-residual')
outdir=A/'static'; outdir.mkdir(parents=True,exist_ok=True)

def git_text(path):
    return subprocess.check_output(['git','-C',str(R),'show',f'{C}:{path}'],text=True)
def git_lines(path,a,b):
    lines=git_text(path).splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def file_lines(root,path,a,b):
    lines=(root/path).read_text().splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def grep(pattern, paths):
    cmd=['git','-C',str(R),'grep','-n',pattern,C,'--']+paths
    p=subprocess.run(cmd,text=True,capture_output=True)
    return p.stdout
snips={
'rust-trajectory-integration.txt': git_lines('rust/apps/dsh-gpui/Cargo.toml',78,85)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',296,303)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',5518,5527)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',9534,9545)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19558,19568)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19718,19728)+'\n--- oracle packages/client/ui-trajectory/src/client/index.ts:70-115 ---\n'+file_lines(O,'packages/client/ui-trajectory/src/client/index.ts',70,115),
'rust-nested-tool-rows.txt': git_lines('rust/crates/client/ui-chat/src/browser.rs',328,363)+'\n'+git_lines('rust/crates/client/ui-chat/src/browser.rs',1227,1314)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',470,496)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1552,1602)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1754,1794)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs',155,170)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs',1146,1155)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/row.rs',610,622),
'oracle-nested-tool-rows.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',70,104)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/ToolCallTree.module.css',1,12)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/models/tool-call-model.ts',385,408),
'rust-generic-tool-row.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',1188,1249)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',1259,1437),
'oracle-generic-tool-row.txt': file_lines(O,'packages/client/ui-primitives/src/DisclosureRow.tsx',43,118)+'\n'+file_lines(O,'packages/client/ui-primitives/src/DisclosureRow.module.css',35,115)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',309,331)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',459,477)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/components/ToolRow.module.css',148,173),
'rust-tool-assembly.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/assembly.rs',135,190)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs',938,963)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs',1175,1200)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/cards.rs',1280,1296),
'oracle-generic-card.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',47,86)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',85,113)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',287,299)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',343,350),
'rust-tool-icons.txt': git_lines('rust/crates/client/ui-tool/src/units/u127a/row.rs',80,105)+'\n'+git_lines('rust/crates/client/ui-tool/src/units/u127a/render.rs',60,78),
'oracle-tool-icons.txt': file_lines(O,'packages/client/ui-tool/src/client/tool/models/tool-call-model.ts',46,75)+'\n'+file_lines(O,'packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',17,26),
'rust-expansion-and-turn-control.txt': git_lines('rust/apps/dsh-gpui/src/main.rs',1272,1307)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19729,19796)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',20031,20074)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',2036,2113),
'oracle-turn-control.txt': file_lines(O,'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',14,60)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css',1,62)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/contract/turn-process.ts',48,58)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx',55,130)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/chat/use-disclosure.ts',1,35),
'rust-process-group-production-gap.txt': git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',539,543)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',768,775)+'\n'+git_lines('rust/apps/dsh-gpui/src/main.rs',19729,19796)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/view.rs',1810,1905),
'oracle-process-group-rules.txt': file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',117,125)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',153,197)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/README.md',201,236)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts',130,170)+'\n'+file_lines(O,'packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts',120,170),
'rust-process-activity.txt': git_lines('rust/crates/client/ui-core/src/chat/process.rs',97,200)+'\n'+git_lines('rust/crates/client/ui-chat/src/units/u115a/view.rs',974,1035),
}
for name,text in snips.items(): (outdir/name).write_text(text)
# Mechanical exact-commit checks over complete files, not merely the excerpts.
main=git_text('rust/apps/dsh-gpui/src/main.rs')
transcript=git_text('rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
render=git_text('rust/crates/client/ui-tool/src/units/u127a/render.rs')
assembly=git_text('rust/crates/client/ui-tool/src/units/u127a/assembly.rs')
checks={
 'candidate_commit':C,
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'candidate_subject':subprocess.check_output(['git','-C',str(R),'log','-1','--format=%H %cI %s',C],text=True).strip(),
 'trajectory_dependency_present':'dsh-client-ui-trajectory' in git_text('rust/apps/dsh-gpui/Cargo.toml'),
 'trajectory_production_view_present':'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
 'single_file_body_raw_suppressed':'if single_file || auto_review.is_some()' in assembly and 'None' in assembly[assembly.find('if single_file || auto_review.is_some()'):assembly.find('if single_file || auto_review.is_some()')+180],
 'terminal_failure_promoted':'terminal_failed_state' in assembly and 'ToolRowState::Error' in assembly,
 'terminal_null_exit_flattened_to_success':'.flatten()' in git_text('rust/crates/client/ui-tool/src/units/u127a/cards.rs') and 'Some(parsed)' in git_text('rust/crates/client/ui-tool/src/units/u127a/cards.rs'),
 'nested_children_flattened_recursive':'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
 'nested_geometry_only_padding':'.pl(px((depth as f32) * 16.0))' in transcript,
 'exact_tool_parent_none_count':transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')].count('parent_call_id: None'),
 'exact_tool_subcalls_empty_count':transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')].count('sub_calls: Vec::new()'),
 'generic_header_colors_whole_row':'.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_collapsed_uses_business_icon':'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_has_hover_disclosure_preview':'chevron-down-outline' in render[render.find('pub fn tool_row('):] or '.hover(' in render[render.find('pub fn tool_row('):],
 'tool_key_includes_seq':'format!("tool:{seq}:{call_id}")' in main,
 'tool_seq_uses_result_or_call_time':'call.result_seq.unwrap_or(call.time)' in transcript,
 'turn_error_disclosure_removed':'let disclosure = if replacement_status { None } else { process };' in transcript,
 'production_manual_flat_rows':'browser_rows_tail_within(' in main and 'merge_turn_tail_rows(base_rows, turn_tail_rows)' in main,
 'production_render_chat_invocation_count':main.count('render_chat('),
 'production_process_group_mentions':main.count('process_group'),
 'turn_toggle_only_insert_remove':'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
 'files':sorted(snips),
}
(outdir/'static-checks.json').write_text(json.dumps(checks,indent=2)+'\n')
(outdir/'production-integration-grep.txt').write_text(
 '## main transcript/view integration grep\n'+grep('render_chat\\|process_group\\|ChatView\\|browser_rows_tail_within\\|merge_turn_tail_rows',['rust/apps/dsh-gpui/src/main.rs'])+
 '\n## transcript settings grep in main\n'+grep('transcriptView\\|collapseTiming\\|foldedReplies',['rust/apps/dsh-gpui/src/main.rs'])+
 '\n## process group implementation grep in ui-chat\n'+grep('process_group_row\\|render_chat\\|ToggleProcessGroup',['rust/crates/client/ui-chat/src/units/u115a'])
)
meta={'extracted_at':subprocess.check_output(['date','-u','+%Y-%m-%dT%H:%M:%SZ'],text=True).strip(), **{k:checks[k] for k in ['candidate_commit','oracle_head','candidate_subject']}, 'files':sorted(snips)}
(outdir/'extract-meta.json').write_text(json.dumps(meta,indent=2)+'\n')
print(json.dumps(checks,indent=2))
