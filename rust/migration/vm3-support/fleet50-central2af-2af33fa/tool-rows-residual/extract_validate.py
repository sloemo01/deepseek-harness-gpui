#!/usr/bin/env python3
import json, pathlib, subprocess, hashlib
from datetime import datetime, timezone
C='2af33fae601a4cfcadca2582fa313f4737286564'
PREV45='94dca89161d346718661593dcac0d0b06be36273'
PREV48='95f4830e7a686e3877023d3e25579d64674e42f2'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/tool-rows-residual')
S=A/'static'; L=A/'logs'; S.mkdir(parents=True,exist_ok=True); L.mkdir(parents=True,exist_ok=True)
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(args, check=True):
    p=subprocess.run(['git','-C',str(R)]+args,text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(p.stderr)
    return p.stdout
def git_text(commit,path): return git(['show',f'{commit}:{path}'])
def numbered(lines,a,b):
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(max(1,a),min(b,len(lines))+1))
def lines_text(commit,path,a,b): return numbered(git_text(commit,path).splitlines(),a,b)
def around(commit,path,needle,before=25,after=45,occurrence=0):
    lines=git_text(commit,path).splitlines(); hits=[i for i,x in enumerate(lines,1) if needle in x]
    if not hits or len(hits)<=occurrence: return f'PATTERN NOT FOUND: {needle}\n'
    h=hits[occurrence]; return numbered(lines,h-before,h+after)
def write(name,text): (S/name).write_text(text)
# Exact-candidate line-numbered excerpts, anchored on defect-bearing constructs rather than stale fixed ranges.
write('rust-nested-push.txt', around(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','push_browser_tool(rows, child, depth + 1)',35,35)+'\n--- flatten/use lossless rows ---\n'+around(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','push_browser_tool(rows',20,30))
write('rust-exact-tool-block.txt', around(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','fn exact_tool_block',0,85))
write('rust-turn-process.txt', around(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','replacement_status',35,60))
write('rust-tool-row-render.txt', around(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs','pub fn tool_row(',0,115)+'\n--- row color/title ---\n'+around(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs','row_color',20,45)+'\n--- state/summary ---\n'+around(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs','ToolRowState::Error',20,45))
write('rust-terminal-failed.txt', around(C,'rust/crates/client/ui-tool/src/units/u127a/cards.rs','pub fn terminal_failed',0,55)+'\n--- assembly promotion ---\n'+around(C,'rust/crates/client/ui-tool/src/units/u127a/assembly.rs','terminal_failed_state',25,40))
write('rust-assembly-current.txt', lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/assembly.rs',18,100)+'\n--- production caller/actions ---\n'+lines_text(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1753,1792))
write('rust-render-shimmer-removal.txt', lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1228,1265)+'\n--- summary render ---\n'+lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1340,1375))
write('rust-expansion-keys.txt', around(C,'rust/apps/dsh-gpui/src/main.rs','format!("tool:{seq}:{call_id}")',35,45)+'\n--- turn toggle ---\n'+around(C,'rust/apps/dsh-gpui/src/main.rs','process_open_rows',25,70,1))
write('rust-process-group-unwired.txt', around(C,'rust/crates/client/ui-chat/src/units/u115a/view.rs','render_chat',25,65)+'\n--- main flat transcript projection ---\n'+lines_text(C,'rust/apps/dsh-gpui/src/main.rs',19545,19625)+'\n--- main flat row render ---\n'+lines_text(C,'rust/apps/dsh-gpui/src/main.rs',19970,19996)+'\n--- main render integration probe ---\n'+around(C,'rust/apps/dsh-gpui/src/main.rs','transcript_view',20,60))
# Oracle excerpts from the clean oracle checkout (HEAD recorded in static-checks).
def oracle_lines(path,a,b):
    p=subprocess.run(['git','-C',str(O),'show',f'HEAD:{path}'],text=True,capture_output=True)
    if p.returncode: return p.stderr
    return numbered(p.stdout.splitlines(),a,b)
write('oracle-nested-tool-rows.txt', oracle_lines('packages/client/ui-tool/src/client/tool/ToolCallTree.tsx',1,110)+'\n--- css ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/ToolCallTree.module.css',1,30)+'\n--- model parent ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/models/tool-call-model.ts',385,415))
write('oracle-generic-tool-row.txt', oracle_lines('packages/client/ui-primitives/src/DisclosureRow.tsx',35,95)+'\n--- disclosure css ---\n'+oracle_lines('packages/client/ui-primitives/src/DisclosureRow.module.css',30,110)+'\n--- tool row state color ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',300,325)+'\n--- tool row disclosure ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.tsx',450,490)+'\n--- tool row css ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/components/ToolRow.module.css',155,180))
write('oracle-turn-control.txt', oracle_lines('packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx',1,75)+'\n--- contract ---\n'+oracle_lines('packages/client/ui-chat/src/client/contract/turn-process.ts',40,70)+'\n--- seat reset ---\n'+oracle_lines('packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx',45,140)+'\n--- disclosure hook ---\n'+oracle_lines('packages/client/ui-chat/src/client/chat/use-disclosure.ts',1,45))
write('oracle-process-group-rules.txt', oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/process-groups.ts',115,180)+'\n--- process activity ---\n'+oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/process-activity.ts',125,180)+'\n--- README ---\n'+oracle_lines('packages/client/ui-chat/src/client/conversation-nodes/README.md',105,240))
write('oracle-generic-card.txt', oracle_lines('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',80,125)+'\n--- parse/null ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts',280,310)+'\n--- generic assembly state/body ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',35,90))
write('oracle-question-and-shimmer.txt', oracle_lines('packages/client/ui-tool/src/client/tool/components/QuestionToolRow.tsx',20,65)+'\n--- disclosure shimmer/chevron ---\n'+oracle_lines('packages/client/ui-primitives/src/DisclosureRow.tsx',43,120)+'\n--- ask registration ---\n'+oracle_lines('packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx',330,385))
write('oracle-tool-icons.txt', oracle_lines('packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx',1,32))
# Hash lane-relevant exact files across candidates.
files=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/browser.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-tool/src/units/u127a/render.rs','rust/crates/client/ui-tool/src/units/u127a/cards.rs','rust/crates/client/ui-tool/src/units/u127a/assembly.rs','rust/crates/client/ui-tool/src/units/u127a/row.rs','rust/crates/client/ui-tool/src/units/u127d/mod.rs','rust/crates/client/ui-tool/src/units/u127d/rows.rs','rust/crates/client/ui-tool/src/units/u127d/ask.rs','rust/crates/client/ui-core/src/chat/process.rs']
for p in git(['ls-tree','-r','--name-only',C,'rust/crates/client/ui-chat/src/units/u115c','rust/crates/client/ui-chat/src/units/u116b']).splitlines(): files.append(p)
hashes={}
for f in files:
    row={}
    for label,commit in [('fleet45',PREV45),('fleet48',PREV48),('candidate',C)]:
        try: data=subprocess.check_output(['git','-C',str(R),'show',f'{commit}:{f}'],stderr=subprocess.DEVNULL)
        except subprocess.CalledProcessError: row[label]=None; continue
        row[label]=hashlib.sha256(data).hexdigest()
    row['same_fleet45_candidate']=row['fleet45']==row['candidate']
    row['same_fleet48_candidate']=row['fleet48']==row['candidate']
    hashes[f]=row
(S/'lane-file-hash-comparison.json').write_text(json.dumps({'generated_at':utc(),'commits':{'fleet45':PREV45,'fleet48':PREV48,'candidate':C},'files':hashes},indent=2,sort_keys=True)+'\n')
# Exact-commit mechanical checks.
main=git_text(C,'rust/apps/dsh-gpui/src/main.rs')
transcript=git_text(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
render=git_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs')
cards=git_text(C,'rust/crates/client/ui-tool/src/units/u127a/cards.rs')
assembly=git_text(C,'rust/crates/client/ui-tool/src/units/u127a/assembly.rs')
cargo=git_text(C,'rust/apps/dsh-gpui/Cargo.toml')
tool_row=render[render.find('pub fn tool_row('):]
exact_section=transcript[transcript.find('fn exact_tool_block'):transcript.find('fn translate_conversation')]
checks={
 'generated_at':utc(),
 'candidate_commit':C,
 'candidate_subject':git(['log','-1','--format=%H %cI %s',C]).strip(),
 'oracle_head':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),
 'oracle_dirty':bool(subprocess.check_output(['git','-C',str(O),'status','--porcelain'],text=True).strip()),
 'all_lane_files_same_as_fleet48':all(v['same_fleet48_candidate'] for v in hashes.values()),
 'lane_files_different_from_fleet48':sorted(f for f,v in hashes.items() if not v['same_fleet48_candidate']),
 'production_render_chat_count':main.count('render_chat('),
 'production_render_chat_node_count':main.count('render_chat_node'),
 'production_process_group_mentions':main.count('process_group'),
 'transcript_view_mentions_in_main':main.count('transcriptView'),
 'collapse_timing_mentions_in_main':main.count('collapseTiming'),
 'folded_replies_mentions_in_main':main.count('foldedReplies'),
 'nested_children_flattened_recursive':'for child in &call.sub_calls' in transcript and 'push_browser_tool(rows, child, depth + 1)' in transcript,
 'nested_geometry_only_padding':'.pl(px((depth as f32) * 16.0))' in transcript,
 'exact_tool_parent_none_count':exact_section.count('parent_call_id: None'),
 'exact_tool_subcalls_empty_count':exact_section.count('sub_calls: Vec::new()'),
 'generic_header_colors_whole_row':'.text_color(row_color);' in render and 'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_collapsed_uses_business_icon':'icon(icon_name(model.variant)).size(14.0).color(row_color)' in render,
 'generic_has_chevron_down_outline_in_tool_row':'chevron-down-outline' in tool_row,
 'generic_has_hover_in_tool_row':'.hover(' in tool_row or 'on_hover' in tool_row,
 'tool_key_includes_seq':'format!("tool:{seq}:{call_id}")' in main,
 'tool_seq_uses_result_or_call_time':'call.result_seq.unwrap_or(call.time)' in transcript,
 'turn_error_disclosure_removed':'let disclosure = if replacement_status { None } else { process };' in transcript,
 'turn_toggle_only_insert_remove':'rows.remove(index);' in main and 'rows.push_back(key.clone());' in main,
 'terminal_null_exit_flattened_to_success':'.flatten()' in cards[cards.find('pub fn terminal_failed'):cards.find('pub fn terminal_exit_label')] and '.is_some_and(|exit_code| exit_code != 0)' in cards,
 'terminal_failure_promoted':'terminal_failed_state' in assembly and 'ToolRowState::Error' in assembly,
 'single_file_body_raw_suppressed':'if single_file || auto_review.is_some()' in assembly,
 'assembly_accepts_ask_inputs':'assemble_tool_row_with_ask_inputs' in assembly,
 'assembly_ask_question_hardcoded_none':'ask_question: None' in assembly,
 'assembly_localizes_auto_review':'localize_auto_review_denial' in assembly,
 'assembly_suppresses_specialized_cards_for_auto_review':'specialized_allowed' in assembly,
 'render_uses_text_shimmer':'text_shimmer(' in render,
 'production_tool_actions_file_url_panel_none':'open_file: None' in transcript and 'open_url: None' in transcript and 'panel: None' in transcript,
 'trajectory_dependency_present':'dsh-client-ui-trajectory' in cargo,
 'trajectory_production_view_present':'NativeSessionView::Trajectory' in main and 'trajectory_table.clone()' in main,
}
(S/'static-checks.json').write_text(json.dumps(checks,indent=2,sort_keys=True)+'\n')
# Grep evidence and delta evidence.
grepout=[]
for pat in ['render_chat','render_chat_node','process_group','transcriptView','collapseTiming','foldedReplies','format!("tool:']:
    p=subprocess.run(['git','-C',str(R),'grep','-n',pat,C,'--','rust/apps/dsh-gpui/src/main.rs'],text=True,capture_output=True)
    grepout.append(f'## git grep -n {pat!r} {C} -- rust/apps/dsh-gpui/src/main.rs\n'+p.stdout+p.stderr)
(S/'production-integration-grep.txt').write_text('\n'.join(grepout))
for args,name in [
 (['diff','--name-only',PREV48,C,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat','rust/crates/client/ui-tool','rust/crates/client/ui-core/src/chat/process.rs'],'fleet48-to-candidate-lane-diff.txt'),
 (['diff','--stat',PREV48,C],'fleet48-to-candidate-full-diff-stat.txt'),
 (['diff','--name-only',PREV48,C],'fleet48-to-candidate-full-diff-names.txt'),
]: (S/name).write_text(git(args))
# Runtime manifest/binary verification without launching.
manifest_path=pathlib.Path('/Users/devin/dsh-fleet50-runtime/build-manifest.json')
binary_ver={'verified_at':utc()}
if manifest_path.exists():
    m=json.loads(manifest_path.read_text()); rec=m.get('binaries',{}).get('dsh-gpui',{})
    bp=pathlib.Path('/Users/devin/dsh-fleet50-runtime/dsh-gpui')
    if bp.exists():
        data=bp.read_bytes(); st=bp.stat(); digest=hashlib.sha256(data).hexdigest()
        binary_ver.update({'manifest':str(manifest_path),'candidate_commit':m.get('candidate_commit'),'validation_head':m.get('validation_head'),'central_commit':m.get('central_commit'),'built_at':m.get('built_at'),'binary':str(bp),'sha256':digest,'manifest_sha256':rec.get('sha256'),'sha256_matches':digest==rec.get('sha256'),'size_bytes':st.st_size,'manifest_size':rec.get('size'),'size_matches':st.st_size==rec.get('size'),'mtime_epoch':st.st_mtime,'manifest_mtime':rec.get('mtime'),'candidate_matches':m.get('candidate_commit')==C})
    else: binary_ver['error']='dsh-gpui missing'
else: binary_ver['error']='manifest missing'
(L/'binary-verification.json').write_text(json.dumps(binary_ver,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'binary':binary_ver},indent=2,sort_keys=True))
