#!/usr/bin/env python3
"""Exact-commit static validation for fleet60 tool-rows-residual."""
import hashlib, json, pathlib, subprocess
from datetime import datetime, timezone
C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
P57='725e33f29b3c3e336fa9aade145c7de68d95701b'  # prior baseline fleet58 central
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/tool-rows-residual')
S=A/'static'; L=A/'logs'; S.mkdir(parents=True,exist_ok=True); L.mkdir(parents=True,exist_ok=True)
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(args,check=True):
 p=subprocess.run(['git','-C',str(R)]+args,text=True,capture_output=True)
 if check and p.returncode: raise RuntimeError(p.stderr)
 return p.stdout
def gt(path): return git(['show',f'{C}:{path}'])
def num(text,a,b):
 lines=text.splitlines(); return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def rust(path,a,b): return num(gt(path),a,b)
def oracle(path,a,b): return num((O/path).read_text(),a,b)
def write(n,s): (S/n).write_text(s)
def extract(path, anchor, before, after, occurrence=0):
    """Anchor-based numbered extraction from exact candidate file content."""
    lines = gt(path).splitlines()
    hits = [i for i, l in enumerate(lines) if anchor in l]
    if len(hits) <= occurrence:
        return f'ANCHOR {anchor!r} NOT FOUND in {path}\n'
    i = hits[occurrence]
    a = max(0, i - before); b = min(len(lines), i + after)
    return ''.join(f'{n+1:6d}\t{lines[n]}\n' for n in range(a, b))

# Exact-candidate sections; line numbers are approximate (fleet57 anchors) and generated solely via git show.
write('rust-main-completed-process-rows.txt',extract('rust/apps/dsh-gpui/src/main.rs','fn completed_process_rows',2,95))
write('rust-main-production-transcript.txt',extract('rust/apps/dsh-gpui/src/main.rs','transcript_rows.push(Row::RunningStatus',30,85)+'\n'+extract('rust/apps/dsh-gpui/src/main.rs','Row::Notice {',10,30))
write('rust-main-question-reply-copy.txt',extract('rust/apps/dsh-gpui/src/main.rs','copied_question_replies',8,40)+'\n'+extract('rust/apps/dsh-gpui/src/main.rs','question_reply_copy_feedback',5,50))
write('rust-transcript-nested.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',454,535))
write('rust-transcript-exact-tool.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1638,1687))
write('rust-transcript-native-tool.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1848,1880))
write('rust-transcript-turnstatus.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',2156,2234))
write('rust-transcript-question-reply.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',80,100)+'\n'+rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',507,535)+'\n'+rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',632,650)+'\n'+rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1901,1919))
write('rust-u127a-tool-row-exact.txt',rust('rust/crates/client/ui-tool/src/units/u127a/render.rs',1147,1437))
write('rust-u127a-tool-icons.txt',rust('rust/crates/client/ui-tool/src/units/u127a/render.rs',63,72))
write('rust-u127a-terminal-exact.txt',rust('rust/crates/client/ui-tool/src/units/u127a/cards.rs',937,964))
write('rust-u127a-assembly-exact.txt',rust('rust/crates/client/ui-tool/src/units/u127a/assembly.rs',1,132))
write('rust-u127a-ask-inputs-exact.txt',rust('rust/crates/client/ui-tool/src/units/u127a/ask.rs',339,468)+'\n'+rust('rust/crates/client/ui-tool/src/units/u127a/row.rs',180,205)+'\n'+rust('rust/crates/client/ui-tool/src/units/u127a/row.rs',700,745))
write('rust-view-process-composition-unwired.txt',rust('rust/crates/client/ui-chat/src/units/u115a/view.rs',974,1125)+'\n'+rust('rust/crates/client/ui-chat/src/units/u115a/view.rs',1803,1890))
write('rust-u116b-process-group.txt',rust('rust/crates/client/ui-chat/src/units/u116b/process_group.rs',277,345))
write('rust-u126a-turn-process.txt',rust('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',160,183)+'\n'+rust('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',320,390))
write('rust-question-reply-bubble.txt',rust('rust/crates/client/ui-user-questions/src/units/u123b/view.rs',1008,1114))
# Oracle excerpts at oracle HEAD 4b399c39 (clean).
write('oracle-tool-call-tree.txt',oracle('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',62,103)+'\n'+oracle('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css',1,12)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/tool.ts',121,163)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/tool.ts',202,263))
write('oracle-ask-question-row.txt',oracle('packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx',214,386))
write('oracle-disclosure-row.txt',oracle('packages/client/ui-primitives/src/DisclosureRow.tsx',43,100)+'\n'+oracle('packages/client/ui-primitives/src/DisclosureRow.module.css',30,102))
write('oracle-running-shimmer.txt',oracle('packages/client/ui-primitives/src/DisclosureRow.tsx',74,120)+'\n'+oracle('packages/client/ui-primitives/src/TextShimmer.tsx',37,62))
write('oracle-tool-row.txt',oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',214,331)+'\n'+oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',459,478)+'\n'+oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css',165,173))
write('oracle-tool-icons.txt',oracle('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',1,30))
write('oracle-generic-tool-card.txt',oracle('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',47,86))
write('oracle-turn-process.txt',oracle('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',10,60)+'\n'+oracle('packages/client/ui-chat/src/client/contract/turn-process.ts',48,58)+'\n'+oracle('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx',55,131)+'\n'+oracle('packages/client/ui-chat/src/client/chat/use-disclosure.ts',11,35))
write('oracle-process-groups.txt',oracle('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts',120,170)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts',130,170))
write('oracle-terminal.txt',oracle('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',88,113))
write('oracle-question-reply.txt',oracle('packages/client/ui-user-questions/src/client/QuestionReplyView.tsx',117,163)+'\n'+oracle('packages/client/ui-user-questions/src/client/question-reply.ts',168,300))
# Exact source text and mechanical predicates.
main=gt('rust/apps/dsh-gpui/src/main.rs'); transcript=gt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'); render=gt('rust/crates/client/ui-tool/src/units/u127a/render.rs'); cards=gt('rust/crates/client/ui-tool/src/units/u127a/cards.rs'); assembly=gt('rust/crates/client/ui-tool/src/units/u127a/assembly.rs'); cargo=gt('rust/apps/dsh-gpui/Cargo.toml'); view=gt('rust/crates/client/ui-chat/src/units/u115a/view.rs'); u123b=gt('rust/crates/client/ui-user-questions/src/units/u123b/view.rs')
tool_row=render[render.find('pub fn tool_row('):]
exact_section=transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
completed_section=main[main.find('fn completed_process_rows'):main.find('#[derive(Clone, Debug, serde::Deserialize)]\nstruct NativeCommandInputDescriptor')]
terminal_failed_section=cards[cards.find('pub fn terminal_failed'):cards.find('pub fn terminal_exit_label')]
files=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/browser.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-chat/src/units/u116b/process_group.rs','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs','rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs','rust/crates/client/ui-tool/src/units/u127a/render.rs','rust/crates/client/ui-tool/src/units/u127a/cards.rs','rust/crates/client/ui-tool/src/units/u127a/assembly.rs','rust/crates/client/ui-tool/src/units/u127a/row.rs','rust/crates/client/ui-tool/src/units/u127a/ask.rs','rust/crates/client/ui-core/src/chat/process.rs','rust/crates/client/ui-user-questions/src/units/u123b/view.rs']
hashes={}
for f in files:
 row={}
 for label,commit in [('fleet58prior',P57),('candidate',C)]:
  p=subprocess.run(['git','-C',str(R),'show',f'{commit}:{f}'],capture_output=True)
  row[label]=None if p.returncode else hashlib.sha256(p.stdout).hexdigest()
 row['same_fleet58prior_candidate']=row['fleet58prior']==row['candidate']; hashes[f]=row
write('lane-file-hash-comparison.json',json.dumps({'generated_at':utc(),'commits':{'fleet58prior':P57,'candidate':C},'files':hashes},indent=2,sort_keys=True)+'\n')
checks={
 'generated_at':utc(),'candidate_commit':C,'candidate_subject':git(['log','-1','--format=%H %cI %s',C]).strip(),
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'oracle_dirty':bool(subprocess.check_output(['git','-C',str(O),'status','--porcelain'],text=True).strip()),
 'lane_files_different_from_fleet58prior':sorted(f for f,v in hashes.items() if not v['same_fleet58prior_candidate']),
 'production_render_chat_count':main.count('render_chat('),'production_render_chat_node_count':main.count('render_chat_node'),'production_process_group_mentions':main.count('process_group'),'production_chat_projection_mentions':main.count('ChatProjection'),
 'transcript_view_mentions_in_main':main.count('transcriptView'),'collapse_timing_mentions_in_main':main.count('collapseTiming'),'folded_replies_mentions_in_main':main.count('foldedReplies'),
 'nested_children_flattened_recursive':'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
 'nested_geometry_only_padding':'.pl(px((depth as f32) * 16.0))' in transcript,
 'exact_tool_parent_none_count':exact_section.count('parent_call_id: None'),'exact_tool_subcalls_empty_count':exact_section.count('sub_calls: Vec::new()'),
 'generic_header_colors_whole_row':'.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_collapsed_uses_business_icon':'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_has_chevron_down_outline_in_tool_row':'chevron-down-outline' in tool_row,'generic_has_hover_in_tool_row':'.hover(' in tool_row or 'on_hover' in tool_row or 'group_hover' in tool_row,
 'tool_row_has_running_text_shimmer':'text_shimmer(' in tool_row,'tool_row_title_plain_sharedstring':'.child(SharedString::from(model.title.clone()))' in render,'tool_row_summary_plain_sharedstring':'.child(SharedString::from(summary_text.clone()))' in render,
 'tool_key_includes_seq':'format!("tool:{seq}:{call_id}")' in main,'tool_seq_uses_result_or_call_time':'call.result_seq.unwrap_or(call.time)' in transcript,
 'turn_error_disclosure_removed':'let disclosure = if replacement_status { None } else { process };' in transcript,'turn_toggle_only_insert_remove':'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
 'turn_control_has_no_has_content_gate_in_production':'has_content' not in completed_section and 'hasContent' not in main,
 'completed_process_groups_bash_only':'matches!(&row, Row::Tool { name, .. } if name == "bash")' in completed_section,'completed_process_ignores_step_grouping_settings':'step_grouping' not in main.lower() and 'StepGrouping' not in main,
 'terminal_null_exit_flattened_to_success':'.flatten()' in terminal_failed_section and '.is_some_and(|exit_code| exit_code != 0)' in cards,
 'assembly_single_file_body_suppression_absent':'single_file' not in assembly,'assembly_auto_review_fallback_absent':'auto_review' not in assembly and 'localize_auto_review_denial' not in assembly,
 'assembly_terminal_failure_promotion_absent':'terminal_failed' not in assembly and 'ToolRowState::Error' not in assembly,
 'assembly_ask_question_running_summary_partial':'ask_question_row_model(' in assembly and 'AskQuestionInputs::default()' in assembly and 'base.state == ToolRowState::Running' in assembly,
 'trajectory_dependency_present':'dsh-client-ui-trajectory' in cargo,'trajectory_production_view_present':'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
 'unused_process_composition_exists_in_view':'pub fn render_chat(' in view and 'RenderEntry::Group' in view and 'process_group_row' in view,
}
write('static-checks.json',json.dumps(checks,indent=2,sort_keys=True)+'\n')
feature={
 'generated_at':utc(),'candidate_commit':C,
 'ask_result_model_used':'ask_question_row_model(' in assembly,
 'ask_inputs_default_only':'&AskQuestionInputs::default()' in assembly,
 'ask_action_not_copied':'action' not in (lambda lines: '\n'.join(lines[next(i for i,l in enumerate(lines) if l.strip()=='ToolRowRenderModel {'):next(i for i in range(next(j for j,l in enumerate(lines) if l.strip()=='ToolRowRenderModel {'),len(lines)) if lines[i].strip()=='}')+1]))(assembly.splitlines()),
 'ask_panel_action_not_rendered':'panel: None' in transcript,
 'question_reply_from_tool_result_present':'browser_tool_question_reply(call)' in transcript,
 'question_reply_context_surface_present':'source["kind"] == "user-question-reply"' in transcript,
 'question_reply_bubble_render_present':'question_reply_bubble(' in transcript,
 'question_reply_copy_feedback_wired':'copied_question_replies' in main and 'QuestionReplyInteraction' in main and 'if copied' in u123b,
 'question_reply_copy_feedback_test_present':'question_reply_copy_feedback_expires_per_reply' in main,
 'tool_row_text_shimmer_present':'text_shimmer(' in tool_row,
 'production_render_chat_count':main.count('render_chat('),
 'production_process_group_mentions':main.count('process_group'),
}
write('exact-feature-checks.json',json.dumps(feature,indent=2,sort_keys=True)+'\n')
# Machine-readable oracle predicates. Some oracle facts are compositional rather than
# one literal string (React icon imports/CSS class composition), so the basis is recorded.
def ofile(path): return (O/path).read_text()
otree=ofile('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx'); otreecss=ofile('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css')
odisc=ofile('packages/client/ui-primitives/src/DisclosureRow.tsx'); odiscss=ofile('packages/client/ui-primitives/src/DisclosureRow.module.css')
otoolrow=ofile('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx')
ogeneric=ofile('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx')
oturn=ofile('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx')
oseat=ofile('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx')
oterm=ofile('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts')
opgroups=ofile('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts')
opactivity=ofile('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts')
oask=ofile('packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx')
oracle_checks={
 'generated_at':utc(),'oracle_head':checks['oracle_head'],
 'nested_subcalls_container_present':'css.subCalls' in otree and 'data-subcalls' in otree and 'border-left' in otreecss and 'margin: 4px 0 2px 22px' in otreecss,
 'nested_subcalls_container_basis':'ToolCallTree.tsx uses css.subCalls/data-subcalls and recursive ToolCallBranch; module CSS .subCalls uses margin-left 22px, padding-left 8px, border-left',
 'disclosure_hover_chevron_present':'IconChevronDownOutlineRegular' in odisc and 'iconIdle' in odiscss and 'chevronHover' in odiscss and '.row:hover .chevronHover' in odiscss,
 'disclosure_hover_chevron_basis':'DisclosureRow.tsx uses IconChevronDownOutlineRegular with css.iconIdle/css.chevronHover; CSS hover fades iconIdle out and chevronHover in',
 'running_text_shimmer_present':'TextShimmer' in odisc,
 'tool_row_error_summary_segment_present':'css.errorSummary' in otoolrow and 'css.stoppedSummary' in otoolrow,
 'tool_row_error_summary_segment_basis':'ToolRow.tsx applies css.errorSummary/css.stoppedSummary only to the collapsed summary span, not DisclosureRow row/icon/title chrome',
 'generic_single_file_suppression_present':'singleFile' in ogeneric and 'bodyRaw={singleFile' in ogeneric,
 'generic_auto_review_fallback_present':'autoReview' in ogeneric and 'localizeAutoReviewDenial' in ogeneric,
 'generic_terminal_failure_promotion_present':'terminalFailed(terminal)' in ogeneric,
 'turn_process_has_content_gate_present':'hasContent' in oturn,
 'turn_inner_disclosure_reset_present':'disclosureReset' in oseat and 'hiddenOrCollapsing' in oseat,
 'turn_inner_disclosure_reset_basis':'ChatNodeSeat.tsx creates disclosureReset snapshot store and increments it when a hidden process member collapses',
 'terminal_explicit_null_failure_present':'exitCode !== undefined && exitCode !== 0' in oterm and 'exitCode == null' in oterm,
 'terminal_explicit_null_failure_basis':'terminalFailed treats exitCode !== undefined && exitCode !== 0 as failure; null satisfies both, and terminalExitLabel maps exitCode == null to terminal.noExitCode',
 'process_group_activity_projections_present':'ProcessGroup' in opgroups and 'processActivity' in opactivity,
 'ask_reopen_review_actions_present':'reopen' in oask and 'review' in oask,
}
write('oracle-feature-checks.json',json.dumps(oracle_checks,indent=2,sort_keys=True)+'\n')
# Grep evidence and lane diffs.
grepout=[]
for pat in ['render_chat','render_chat_node','process_group','ChatProjection','transcriptView','collapseTiming','foldedReplies','format!("tool:','StepGrouping','has_content','copied_question_replies']:
 p=subprocess.run(['git','-C',str(R),'grep','-n',pat,C,'--','rust/apps/dsh-gpui/src/main.rs'],text=True,capture_output=True)
 grepout.append(f'## git grep -n {pat!r} {C} -- rust/apps/dsh-gpui/src/main.rs\n'+p.stdout+p.stderr)
write('production-integration-grep.txt','\n'.join(grepout))
for args,name in [
 (['diff','--name-only',P57,C,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat','rust/crates/client/ui-tool','rust/crates/client/ui-core/src/chat/process.rs','rust/crates/client/ui-user-questions'],'fleet58-to-candidate-lane-diff.txt'),
 (['diff','--stat',P57,C],'fleet58-to-candidate-full-diff-stat.txt'),
 (['diff','--name-only',P57,C],'fleet58-to-candidate-full-diff-names.txt'),
 (['diff',P57,C,'--','rust/crates/client/ui-chat/src/units/u115a/transcript.rs'],'fleet58-to-candidate-transcript.diff'),
 (['diff',P57,C,'--','rust/apps/dsh-gpui/src/main.rs'],'fleet58-to-candidate-main.diff'),
 (['diff',P57,C,'--','rust/crates/client/ui-chat/src/units/u116b/reasoning.rs'],'fleet58-to-candidate-reasoning.diff'),
]: write(name,git(args))
# Binary verification only; do not copy binaries into artifacts.
def sha_size(bp):
 h=hashlib.sha256()
 with bp.open('rb') as fh:
  for chunk in iter(lambda:fh.read(1024*1024),b''): h.update(chunk)
 st=bp.stat(); return {'binary':str(bp),'sha256':h.hexdigest(),'size_bytes':st.st_size,'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z')}
mp=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json'); bv={'verified_at':utc(),'manifest':str(mp)}
if mp.exists():
 m=json.loads(mp.read_text()); rec=m.get('files',{}).get('dsh-gpui',{})
 bv.update({'manifest_candidate_commit':m.get('candidate_commit'),'manifest_built_at':m.get('built_at'),'build_exit':m.get('build_exit'),'candidate_matches':m.get('candidate_commit')==C,'manifest_sha256':rec.get('sha256'),'manifest_size':rec.get('size'),'manifest_mtime':rec.get('mtime')})
 for key,bp in [('target',pathlib.Path('/tmp/dshcentralrel-target/release/dsh-gpui')),('runtime_copy',pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh-gpui'))]:
  if bp.exists():
   row=sha_size(bp); row.update({'sha256_matches':row['sha256']==rec.get('sha256'),'size_matches':row['size_bytes']==rec.get('size'),'mtime_matches_manifest':datetime.fromtimestamp(bp.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z')==rec.get('mtime','').replace('+00:00','Z')})
   bv[key]=row
  else: bv[key]={'binary':str(bp),'error':'missing'}
else: bv['error']='manifest missing'
(L/'binary-verification.json').write_text(json.dumps(bv,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'features':feature,'binary':bv},indent=2,sort_keys=True))
