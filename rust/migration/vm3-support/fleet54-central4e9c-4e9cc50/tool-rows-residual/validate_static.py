#!/usr/bin/env python3
"""Exact-commit static validation for fleet54 tool-rows-residual."""
import hashlib, json, pathlib, subprocess
from datetime import datetime, timezone
C='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
P53='6839679c8d6163bd9a392e397c242a1b385b661f'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/tool-rows-residual')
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
# Correct exact-candidate sections for 4e9cc501 (symbol locations verified with git grep).
write('rust-main-completed-process-rows.txt',rust('rust/apps/dsh-gpui/src/main.rs',1224,1326))
write('rust-main-production-transcript.txt',rust('rust/apps/dsh-gpui/src/main.rs',19776,19830)+'\n'+rust('rust/apps/dsh-gpui/src/main.rs',20043,20087)+'\n'+rust('rust/apps/dsh-gpui/src/main.rs',20185,20201))
write('rust-main-settings-only.txt',rust('rust/apps/dsh-gpui/src/main.rs',7595,7625)+'\n'+rust('rust/apps/dsh-gpui/src/main.rs',7708,7738)+'\n'+rust('rust/apps/dsh-gpui/src/main.rs',8588,8605))
write('rust-transcript-nested.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',440,495))
write('rust-transcript-exact-tool.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1553,1601))
write('rust-transcript-native-tool.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1728,1795))
write('rust-transcript-turnstatus.txt',rust('rust/crates/client/ui-chat/src/units/u115a/transcript.rs',2052,2129))
write('rust-u127a-tool-row.txt',rust('rust/crates/client/ui-tool/src/units/u127a/render.rs',1147,1437))
write('rust-running-shimmer.txt',rust('rust/crates/client/ui-tool/src/units/u127a/render.rs',1181,1360))
write('rust-u127a-terminal.txt',rust('rust/crates/client/ui-tool/src/units/u127a/cards.rs',937,964))
write('rust-u127a-assembly.txt',rust('rust/crates/client/ui-tool/src/units/u127a/assembly.rs',1,167))
write('rust-u127a-ask-dead-inputs.txt',rust('rust/crates/client/ui-tool/src/units/u127a/ask.rs',339,455)+'\n'+rust('rust/crates/client/ui-tool/src/units/u127a/row.rs',180,205)+'\n'+rust('rust/crates/client/ui-tool/src/units/u127a/row.rs',700,750))
write('rust-view-process-composition-unwired.txt',rust('rust/crates/client/ui-chat/src/units/u115a/view.rs',974,1125)+'\n'+rust('rust/crates/client/ui-chat/src/units/u115a/view.rs',1803,1890))
write('rust-u116b-process-group.txt',rust('rust/crates/client/ui-chat/src/units/u116b/process_group.rs',277,345))
write('rust-u126a-turn-process.txt',rust('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',160,183)+'\n'+rust('rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs',320,390))
# Oracle excerpts (oracle checkout is clean and HEAD is recorded below).
write('oracle-tool-call-tree.txt',oracle('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',62,103)+'\n'+oracle('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css',1,12)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/tool.ts',121,163)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/tool.ts',202,263))
write('oracle-ask-question-row.txt',oracle('packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx',214,386))
write('oracle-disclosure-row.txt',oracle('packages/client/ui-primitives/src/DisclosureRow.tsx',43,100)+'\n'+oracle('packages/client/ui-primitives/src/DisclosureRow.module.css',30,102))
write('oracle-running-shimmer.txt',oracle('packages/client/ui-primitives/src/DisclosureRow.tsx',74,120)+'\n'+oracle('packages/client/ui-primitives/src/TextShimmer.tsx',37,62))
write('oracle-tool-row.txt',oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',214,331)+'\n'+oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',459,478)+'\n'+oracle('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css',165,173))
write('oracle-generic-tool-card.txt',oracle('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',47,86))
write('oracle-turn-process.txt',oracle('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',10,60)+'\n'+oracle('packages/client/ui-chat/src/client/contract/turn-process.ts',48,58)+'\n'+oracle('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx',55,131)+'\n'+oracle('packages/client/ui-chat/src/client/chat/use-disclosure.ts',11,35))
write('oracle-process-groups.txt',oracle('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts',120,170)+'\n'+oracle('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts',130,170))
write('oracle-terminal.txt',oracle('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',88,113))
# Exact source text and mechanical predicates.
main=gt('rust/apps/dsh-gpui/src/main.rs'); transcript=gt('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'); render=gt('rust/crates/client/ui-tool/src/units/u127a/render.rs'); cards=gt('rust/crates/client/ui-tool/src/units/u127a/cards.rs'); assembly=gt('rust/crates/client/ui-tool/src/units/u127a/assembly.rs'); cargo=gt('rust/apps/dsh-gpui/Cargo.toml'); view=gt('rust/crates/client/ui-chat/src/units/u115a/view.rs')
tool_row=render[render.find('pub fn tool_row('):]
exact_section=transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
completed_section=main[main.find('fn completed_process_rows'):main.find('#[derive(Clone, Debug, serde::Deserialize)]\nstruct NativeCommandInputDescriptor')]
terminal_failed_section=cards[cards.find('pub fn terminal_failed'):cards.find('pub fn terminal_exit_label')]
files=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/browser.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-chat/src/units/u116b/process_group.rs','rust/crates/client/ui-chat/src/units/u126a/turn_process_view.rs','rust/crates/client/ui-tool/src/units/u127a/render.rs','rust/crates/client/ui-tool/src/units/u127a/cards.rs','rust/crates/client/ui-tool/src/units/u127a/assembly.rs','rust/crates/client/ui-tool/src/units/u127a/row.rs','rust/crates/client/ui-core/src/chat/process.rs']
hashes={}
for f in files:
 row={}
 for label,commit in [('fleet53',P53),('candidate',C)]:
  try: data=subprocess.check_output(['git','-C',str(R),'show',f'{commit}:{f}'])
  except subprocess.CalledProcessError: row[label]=None; continue
  row[label]=hashlib.sha256(data).hexdigest()
 row['same_fleet53_candidate']=row['fleet53']==row['candidate']; hashes[f]=row
write('lane-file-hash-comparison.json',json.dumps({'generated_at':utc(),'commits':{'fleet53':P53,'candidate':C},'files':hashes},indent=2,sort_keys=True)+'\n')
checks={
 'generated_at':utc(),'candidate_commit':C,'candidate_subject':git(['log','-1','--format=%H %cI %s',C]).strip(),
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'oracle_dirty':bool(subprocess.check_output(['git','-C',str(O),'status','--porcelain'],text=True).strip()),
 'lane_files_different_from_fleet53':sorted(f for f,v in hashes.items() if not v['same_fleet53_candidate']),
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
 'assembly_ask_question_absent':'ask_question_row_model' not in assembly and 'ask_question: None' in assembly,
 'assembly_ask_question_model_absent':'ask_question: None' in assembly,
 'assembly_ask_question_running_summary_partial':'ask_question_row_model(' in assembly and 'AskQuestionInputs::default()' in assembly and 'base.state == ToolRowState::Running' in assembly,
 'assembly_ask_question_only_summary_used':'.summary' in assembly and 'ask_question: None' in assembly,
 'terminal_failure_promoted':'terminal_failed' in assembly and 'ToolRowState::Error' in assembly,'single_file_body_raw_suppressed':'single_file' in assembly,
 'trajectory_dependency_present':'dsh-client-ui-trajectory' in cargo,'trajectory_production_view_present':'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
 'unused_process_composition_exists_in_view':'pub fn render_chat(' in view and 'RenderEntry::Group' in view and 'process_group_row' in view,
}
write('static-checks.json',json.dumps(checks,indent=2,sort_keys=True)+'\n')
# Grep evidence and diffs.
grepout=[]
for pat in ['render_chat','render_chat_node','process_group','ChatProjection','transcriptView','collapseTiming','foldedReplies','format!("tool:','StepGrouping','has_content']:
 p=subprocess.run(['git','-C',str(R),'grep','-n',pat,C,'--','rust/apps/dsh-gpui/src/main.rs'],text=True,capture_output=True)
 grepout.append(f'## git grep -n {pat!r} {C} -- rust/apps/dsh-gpui/src/main.rs\n'+p.stdout+p.stderr)
write('production-integration-grep.txt','\n'.join(grepout))
for args,name in [
 (['diff','--name-only',P53,C,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat','rust/crates/client/ui-tool','rust/crates/client/ui-core/src/chat/process.rs'],'fleet53-to-candidate-lane-diff.txt'),
 (['diff','--stat',P53,C],'fleet53-to-candidate-full-diff-stat.txt'),
 (['diff','--name-only',P53,C],'fleet53-to-candidate-full-diff-names.txt'),
 (['diff',P53,C,'--','rust/crates/client/ui-tool/src/units/u127a/assembly.rs'],'fleet53-to-candidate-assembly.diff'),
 (['diff',P53,C,'--','rust/apps/dsh-gpui/src/main.rs'],'fleet53-to-candidate-main.diff'),
]: write(name,git(args))
# Binary verification: target and canonical copy, no copying into artifacts.
def sha_size(bp):
 h=hashlib.sha256()
 with bp.open('rb') as fh:
  for chunk in iter(lambda:fh.read(1024*1024),b''): h.update(chunk)
 st=bp.stat(); return {'binary':str(bp),'sha256':h.hexdigest(),'size_bytes':st.st_size,'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z')}
mp=pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json'); bv={'verified_at':utc(),'manifest':str(mp)}
if mp.exists():
 m=json.loads(mp.read_text()); rec=m.get('files',{}).get('dsh-gpui',{})
 bv.update({'manifest_candidate_commit':m.get('candidate_commit'),'manifest_built_at':m.get('built_at'),'build_exit':m.get('build_exit'),'candidate_matches':m.get('candidate_commit')==C,'manifest_sha256':rec.get('sha256'),'manifest_size':rec.get('size'),'manifest_mtime':rec.get('mtime')})
 for key,bp in [('target',pathlib.Path('/tmp/dshcentralrel-target/release/dsh-gpui')),('runtime_copy',pathlib.Path('/Users/devin/dsh-fleet54-runtime/dsh-gpui'))]:
  if bp.exists():
   row=sha_size(bp); row.update({'sha256_matches':row['sha256']==rec.get('sha256'),'size_matches':row['size_bytes']==rec.get('size'),'mtime_matches_manifest':datetime.fromtimestamp(bp.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z')==rec.get('mtime','').replace('+00:00','Z')})
   bv[key]=row
  else: bv[key]={'binary':str(bp),'error':'missing'}
else: bv['error']='manifest missing'
(L/'binary-verification.json').write_text(json.dumps(bv,indent=2,sort_keys=True)+'\n')
lock=pathlib.Path('/tmp/dsh54-runtime-lock'); li={'checked_at':utc(),'path':str(lock),'present':lock.exists()}
if lock.exists():
 li['entries']=sorted(p.name for p in lock.iterdir())
 try: li['owner']=(lock/'owner').read_text(errors='replace')
 except Exception as e: li['owner_error']=str(e)
(L/'runtime-lock-initial.json').write_text(json.dumps(li,indent=2,sort_keys=True)+'\n')
(A/'commands.txt').write_text(f'''# Principal exact commands
mkdir -p {A}
cat /Users/devin/dsh-fleet54-runtime/build-manifest.json
shasum -a 256 /tmp/dshcentralrel-target/release/dsh-gpui /Users/devin/dsh-fleet54-runtime/dsh-gpui
stat -f '%N %z %m %Sm' /tmp/dshcentralrel-target/release/dsh-gpui /Users/devin/dsh-fleet54-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse --verify {C}^{{commit}}
git -C /Users/devin/repos/deepseek-harness-gpui show {C}:<path>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> {C} -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat rust/crates/client/ui-tool
git -C /Users/devin/repos/deepseek-harness-gpui diff {P53} {C} -- <lane paths>
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
python3 {A}/validate_static.py
python3 {A}/scripts/runtime_interaction.py
python3 {A}/write_reports.py
# Runtime serialization: mkdir /tmp/dsh54-runtime-lock is owned by scripts/runtime_interaction.py; no lock was stolen.
''')
print(json.dumps({'checks':checks,'binary':bv,'lock':li},indent=2,sort_keys=True))
