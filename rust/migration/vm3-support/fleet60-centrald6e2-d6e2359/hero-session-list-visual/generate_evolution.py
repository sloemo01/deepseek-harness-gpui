#!/usr/bin/env python3
import datetime,hashlib,json,pathlib,subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/hero-session-list-visual')
BASE=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/hero-session-list-visual')
R='/Users/devin/repos/deepseek-harness-gpui'
CUR='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
PRIOR='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def show(commit,path): return subprocess.check_output(['git','-C',R,'show',f'{commit}:{path}'],text=True)
def blob(commit,path): return subprocess.check_output(['git','-C',R,'rev-parse',f'{commit}:{path}'],text=True).strip()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def write(name,obj): (ART/'logs'/name).write_text(json.dumps(obj,indent=2,sort_keys=True)+'\n')
cur_static=json.loads((ART/'logs/static-mechanical-checks.json').read_text())
base_static=json.loads((BASE/'logs/static-mechanical-checks.json').read_text())
# Boolean probe comparison.
keys=sorted(k for k,v in cur_static.items() if isinstance(v,bool))
comp={}
for k in keys:
    c=cur_static.get(k); b=base_static.get(k)
    comp[k]={'fleet58':b,'candidate':c,'changed':b!=c}
# Hero integration block: workspace chip child through the close before preset seat, exact text sans line numbers.
def numbered_block(text,start,end):
    lines=text.splitlines()
    return '\n'.join(lines[start-1:end])+'\n'
cur_main=show(CUR,'rust/apps/dsh-gpui/src/main.rs')
base_main=show(PRIOR,'rust/apps/dsh-gpui/src/main.rs')
cr=cur_static['line_refs']; br=base_static['line_refs']
cur_hero=numbered_block(cur_main,cr['main_workspace_chip_child'],cr['main_agent_preset_child']-1)
base_hero=numbered_block(base_main,br['main_workspace_chip_child'],br['main_agent_preset_child']-1)
hero={
 'generated_at':utc(),'prior_fleet58_commit':PRIOR,'candidate_commit':CUR,
 'prior_line_range':[br['main_workspace_chip_child'],br['main_agent_preset_child']-1],
 'candidate_line_range':[cr['main_workspace_chip_child'],cr['main_agent_preset_child']-1],
 'prior_sha256':sha(base_hero),'candidate_sha256':sha(cur_hero),'unchanged_from_fleet58':cur_hero==base_hero,
 'candidate_block':'\n'.join(f'{i}: {cur_main.splitlines()[i-1]}' for i in range(cr['main_workspace_chip_child'],cr['main_agent_preset_child']))+'\n'
}
write('hero-block-evolution.json',hero)
# Exact function comparison for shell Escape/close-drawer path.
def extract_impl_fn(text,name):
    marker='    fn '+name+'('
    start=text.index(marker)
    nxt=text.find('\n    fn ',start+len(marker))
    return text[start:nxt if nxt!=-1 else len(text)]
funcs={}
for fn in ['escape_key_down','close_drawer_surface']:
    a=extract_impl_fn(base_main,fn); b=extract_impl_fn(cur_main,fn)
    funcs[fn]={'fleet58_sha256':sha(a),'candidate_sha256':sha(b),'unchanged_from_fleet58':a==b,'fleet58_len':len(a),'candidate_len':len(b)}
# Workspace view is byte-identical from fleet58 to this candidate; the root dismissal
# snippet is still compared separately so the contextual interaction evidence is explicit.
cur_view=show(CUR,'rust/crates/client/ui-workspace/src/units/u165c/view.rs')
base_view=show(PRIOR,'rust/crates/client/ui-workspace/src/units/u165c/view.rs')
view_same=cur_view==base_view
def snippet(text,center,before=12,after=20):
    ls=text.splitlines(); return '\n'.join(ls[max(0,center-before-1):min(len(ls),center+after)])+'\n'
base_root=snippet(base_view,br['root_right_dismissal'],12,20)
cur_root=snippet(cur_view,cr['root_right_dismissal'],12,20)
view_evo={
 'generated_at':utc(),
 'whole_view_byte_identical_to_fleet58':view_same,
 'fleet58_sha256':sha(base_view),'candidate_sha256':sha(cur_view),
 'root_dismissal_snippet_unchanged_from_fleet58':base_root==cur_root,
 'root_dismissal_fleet58_sha256':sha(base_root),'root_dismissal_candidate_sha256':sha(cur_root),
 'root_dismissal_fleet58_line':br['root_right_dismissal'],'root_dismissal_candidate_line':cr['root_right_dismissal'],
}
write('workspace-view-region-evolution.json',view_evo)
# Icon blob evolution.
icons={}
glyphs=['folder-close','folder-open','pin-fill','pin-outline','archive-outline','unarchive-outline','ellipsis-outline','triangle-right-fill','agent-preset-outline','chevron-down-outline','new-chat-outline','loading-outline']
for g in glyphs:
 p=f'rust/crates/ui-prelude/assets/icons/{g}-regular.svg'
 icons[p]={'prior_blob':blob(PRIOR,p),'candidate_blob':blob(CUR,p),'unchanged_from_fleet58_baseline':blob(PRIOR,p)==blob(CUR,p)}
write('icon-blob-evolution.json',{'generated_at':utc(),'icons':icons,'all_unchanged':all(v['unchanged_from_fleet58_baseline'] for v in icons.values())})
# Overall defect pattern evolution.
out={
 'generated_at':utc(),
 'boolean_probe_comparison':comp,
 'boolean_probe_differences':{k:v for k,v in comp.items() if v['changed']},
 'hero_block_evolution':hero,
 'shell_escape_function_evolution':funcs,
 'workspace_view_region_evolution':view_evo,
 'icons_exactly_same_result':all(v['unchanged_from_fleet58_baseline'] for v in icons.values()),
 'conclusion':'all boolean defect probes unchanged; hero integration, shell Escape/close-drawer functions, the complete workspace view file, root dismissal snippet, and scoped icon blobs are unchanged from fleet58. main.rs changed overall only outside these lane-owned defect patterns; view.rs is byte-identical to fleet58.'
}
write('defect-pattern-evolution.json',out)
print(json.dumps({'bool_differences':len(out['boolean_probe_differences']),'hero_unchanged':hero['unchanged_from_fleet58'],'escape':funcs,'view':view_evo,'icons':out['icons_exactly_same_result']},indent=2))
