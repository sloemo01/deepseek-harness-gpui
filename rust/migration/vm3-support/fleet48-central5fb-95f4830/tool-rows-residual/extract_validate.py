#!/usr/bin/env python3
import json, pathlib, subprocess, hashlib, os, time
from datetime import datetime, timezone
C='95f4830e7a686e3877023d3e25579d64674e42f2'
PREV45='94dca89161d346718661593dcac0d0b06be36273'
PREV47='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
R=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
O=pathlib.Path('/Users/devin/repos/deepseek-harness')
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/tool-rows-residual')
S=A/'static'; L=A/'logs'; S.mkdir(parents=True,exist_ok=True); L.mkdir(parents=True,exist_ok=True)
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(args, check=True):
    p=subprocess.run(['git','-C',str(R)]+args,text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(p.stderr)
    return p.stdout
def git_text(commit,path): return git(['show',f'{commit}:{path}'])
def lines_text(commit,path,a,b):
    lines=git_text(commit,path).splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(a,min(b,len(lines))+1))
def write(name,text): (S/name).write_text(text)
# Exact-candidate line-numbered excerpts.
write('rust-nested-push.txt', lines_text(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',440,545))
write('rust-exact-tool-block.txt', lines_text(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',1558,1605))
write('rust-turn-process.txt', lines_text(C,'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',2036,2113))
write('rust-tool-row-render.txt', lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1200,1245)+'\n'+lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1268,1282)+'\n'+lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1348,1362)+'\n'+lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/render.rs',1401,1437))
write('rust-terminal-failed.txt', lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/cards.rs',930,965)+'\n'+lines_text(C,'rust/crates/client/ui-tool/src/units/u127a/assembly.rs',135,165))
write('rust-expansion-keys.txt', lines_text(C,'rust/apps/dsh-gpui/src/main.rs',19880,19965)+'\n'+lines_text(C,'rust/apps/dsh-gpui/src/main.rs',20185,20235))
write('rust-process-group-unwired.txt', lines_text(C,'rust/crates/client/ui-chat/src/units/u115a/view.rs',1810,1905))
# Hash lane-relevant exact files across candidates.
files=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/browser.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/ui-tool/src/units/u127a/render.rs','rust/crates/client/ui-tool/src/units/u127a/cards.rs','rust/crates/client/ui-tool/src/units/u127a/assembly.rs','rust/crates/client/ui-tool/src/units/u127a/row.rs','rust/crates/client/ui-core/src/chat/process.rs']
# include composition/rendering ports
for p in git(['ls-tree','-r','--name-only',C,'rust/crates/client/ui-chat/src/units/u115c','rust/crates/client/ui-chat/src/units/u116b']).splitlines(): files.append(p)
hashes={}
for f in files:
    row={}
    for label,commit in [('fleet45',PREV45),('fleet47',PREV47),('candidate',C)]:
        try: data=subprocess.check_output(['git','-C',str(R),'show',f'{commit}:{f}'])
        except subprocess.CalledProcessError: row[label]=None; continue
        row[label]=hashlib.sha256(data).hexdigest()
    row['same_fleet45_candidate']=row['fleet45']==row['candidate']
    row['same_fleet47_candidate']=row['fleet47']==row['candidate']
    hashes[f]=row
(S/'lane-file-hash-comparison.json').write_text(json.dumps({'generated_at':utc(),'commits':{'fleet45':PREV45,'fleet47':PREV47,'candidate':C},'files':hashes},indent=2,sort_keys=True)+'\n')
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
 'all_lane_files_same_as_fleet47':all(v['same_fleet47_candidate'] for v in hashes.values()),
 'lane_files_different_from_fleet47':sorted(f for f,v in hashes.items() if not v['same_fleet47_candidate']),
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
# narrow diff evidence
for args,name in [
 (['diff','--name-only',PREV47,C,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat','rust/crates/client/ui-tool','rust/crates/client/ui-core/src/chat/process.rs'],'fleet47-to-candidate-lane-diff.txt'),
 (['diff','--stat',PREV47,C],'fleet47-to-candidate-full-diff-stat.txt'),
 (['diff','--name-only',PREV47,C],'fleet47-to-candidate-full-diff-names.txt'),
]:
    (S/name).write_text(git(args))
# Binary verification without launching.
manifest_path=pathlib.Path('/Users/devin/dsh-fleet48-runtime/build-manifest.json')
binary_ver={'verified_at':utc()}
if manifest_path.exists():
    m=json.loads(manifest_path.read_text()); rec=m.get('binaries',{}).get('dsh-gpui',{})
    bp=pathlib.Path('/Users/devin/dsh-fleet48-runtime/dsh-gpui')
    if bp.exists():
        data=bp.read_bytes(); st=bp.stat()
        binary_ver.update({'manifest':str(manifest_path),'candidate_commit':m.get('candidate_commit'),'validation_head':m.get('validation_head'),'central_commit':m.get('central_commit'),'built_at':m.get('built_at'),'binary':str(bp),'sha256':hashlib.sha256(data).hexdigest(),'manifest_sha256':rec.get('sha256'),'sha256_matches':hashlib.sha256(data).hexdigest()==rec.get('sha256'),'size_bytes':st.st_size,'manifest_size':rec.get('size'),'size_matches':st.st_size==rec.get('size'),'mtime_epoch':st.st_mtime,'manifest_mtime':rec.get('mtime'),'candidate_matches':m.get('candidate_commit')==C})
    else: binary_ver['error']='dsh-gpui missing'
else: binary_ver['error']='manifest missing'
(L/'binary-verification.json').write_text(json.dumps(binary_ver,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'binary':binary_ver},indent=2,sort_keys=True))
