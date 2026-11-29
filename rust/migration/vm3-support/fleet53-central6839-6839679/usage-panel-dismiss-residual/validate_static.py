#!/usr/bin/env python3
"""Exact-candidate static validation for fleet53 usage-panel-dismiss-residual.
Reads immutable git objects only; writes small machine-readable excerpts/JSON in this artifact dir.
"""
import hashlib, json, os, pathlib, re, subprocess
from datetime import datetime, timezone

COMMIT='6839679c8d6163bd9a392e397c242a1b385b661f'
PRIOR45='94dca89161d346718661593dcac0d0b06be36273'
PRIOR48='95f4830e7a686e3877023d3e25579d64674e42f2'
PRIOR52='c9ff5b7565c004d124b2c523119c712b01256938'
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/usage-panel-dismiss-residual')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json')
RUNTIME=pathlib.Path('/Users/devin/dsh-fleet53-runtime')
LOCK=pathlib.Path('/tmp/dsh53-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args,cwd=None):
    return subprocess.run(args,cwd=cwd,text=True,capture_output=True,check=True).stdout
def gitshow(commit,path):
    return run(['git','-C',str(RUST),'show',f'{commit}:{path}'])
def sha(text): return hashlib.sha256(text.encode()).hexdigest()
def numbered(text,start=1,end=None):
    lines=text.splitlines(); end=len(lines) if end is None else min(end,len(lines))
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,end+1))
def oracle_numbered(path,start,end):
    lines=(ORACLE/path).read_text().splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def write(rel,text):
    p=ART/rel; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(text)
def sha_file(path):
    h=hashlib.sha256(); n=0
    with open(path,'rb') as f:
        while True:
            b=f.read(1024*1024)
            if not b: break
            h.update(b); n+=len(b)
    return h.hexdigest(),n

files={
 'usage':'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
 'turn_tail':'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs',
 'controls':'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'format':'rust/crates/client/ui-core/src/chat/format.rs',
 'legacy_u115a':'rust/crates/client/ui-chat/src/units/u115a/view.rs',
}
src={k:gitshow(COMMIT,p) for k,p in files.items()}
main_lines=src['main'].splitlines()
usage_lines=src['usage'].splitlines()

def find_line(lines,needle):
    return [i for i,l in enumerate(lines,1) if needle in l]
usage_open_lines=find_line(main_lines,'usage_open_turns')
usage_mutation_lines=[i for i in usage_open_lines if any(x in main_lines[i-1] for x in ['insert','remove','clear']) or 'usage_open_turns:' in main_lines[i-1]]

# Extract exact regions of interest.
regions={
 'close_stats_popover_on_escape':(7807,7814),
 'escape_key_down':(9727,9737),
 'close_drawer_surface':(10828,10852),
 'usage_toggle':(20138,20155),
 'shell_key_mouse_wiring':(20694,20714),
 'session_switch_clear':(20556,20565),
}
region_text={k:numbered(src['main'],a,b) for k,(a,b) in regions.items()}

# Mechanical predicates. `panel_scope` begins at the `if open` placement block, avoiding the trigger's overflow_hidden.
panel_scope='\n'.join(usage_lines[243:251])
control_scope=src['controls']
toggle_scope='\n'.join(main_lines[20137:20155])
escape_scope='\n'.join(main_lines[9726:9737])
drawer_scope='\n'.join(main_lines[10827:10852])
root_mouse_scope='\n'.join(main_lines[20696:20714])
close_stats_scope='\n'.join(main_lines[7806:7814])

# Oracle facts.
oracle_files={
 'TurnUsagePanel.tsx':'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx',
 'stat-dialog.ts':'packages/client/ui-chat/src/client/chat/stat-dialog.ts',
 'useDismissOnOutsidePointer.ts':'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts',
 'stat-dialog.module.css':'packages/client/ui-chat/src/client/chat/stat-dialog.module.css',
 'TurnTailNodeView.tsx':'packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx',
 'token-format.ts':'packages/client/ui-chat/src/client/chat/token-format.ts',
}
oracle_commit=run(['git','-C',str(ORACLE),'rev-parse','HEAD']).strip()
oracle_status=run(['git','-C',str(ORACLE),'status','--porcelain'])

hash_compare={}
for key,path in files.items():
    hash_compare[key]={
      'path':path,
      'fleet45_sha256':sha(gitshow(PRIOR45,path)),
      'fleet48_sha256':sha(gitshow(PRIOR48,path)),
      'fleet52_sha256':sha(gitshow(PRIOR52,path)),
      'candidate_sha256':sha(src[key]),
    }
    hash_compare[key]['changed_since_fleet48']=hash_compare[key]['fleet48_sha256']!=hash_compare[key]['candidate_sha256']
    hash_compare[key]['changed_since_fleet52']=hash_compare[key]['fleet52_sha256']!=hash_compare[key]['candidate_sha256']

manifest=json.loads(MANIFEST.read_text())
binver={'manifest_candidate_commit':manifest.get('candidate_commit'),'required_candidate_commit':COMMIT,'candidate_match':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'verified_at':utc(),'binaries':{},'ok':manifest.get('candidate_commit')==COMMIT}
for name,exp in manifest.get('files',{}).items():
    p=RUNTIME/name
    rec={'path':str(p),'exists':p.exists(),'expected_sha256':exp.get('sha256'),'expected_size':exp.get('size'),'expected_mtime':exp.get('mtime')}
    if p.exists():
        digest,size=sha_file(p); st=p.stat()
        rec.update({'sha256':digest,'size':size,'mtime_epoch':st.st_mtime,'sha256_match':digest==exp.get('sha256'),'size_match':size==exp.get('size')})
        binver['ok']=binver['ok'] and rec['sha256_match'] and rec['size_match']
    else:
        binver['ok']=False
    binver['binaries'][name]=rec

lockinfo={'path':str(LOCK),'checked_at':utc(),'present':LOCK.exists()}
if LOCK.exists():
    lockinfo['owner']=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
    lockinfo['pid']=(LOCK/'pid').read_text(errors='replace') if (LOCK/'pid').exists() else ''
    lockinfo['runtime_probe']='not launched: serialized runtime lock owned by another lane; never steal another lane\'s lock'
else:
    lockinfo['runtime_probe']='not launched: static exact-source proof was decisive; no dsh/dsh-gpui process started by this lane'

mechanical={
 'validated_at':utc(),
 'candidate_commit':COMMIT,
 'oracle_commit':oracle_commit,
 'oracle_status_porcelain_empty':oracle_status.strip()=='',
 'hash_compare':hash_compare,
 'line_refs':{
   'usage_panel_placement':'rust/crates/client/ui-chat/src/units/u116b/usage.rs:243-251',
   'usage_trigger_content':'rust/crates/client/ui-chat/src/units/u116b/usage.rs:204-242',
   'usage_dialog_content':'rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111,113-197',
   'click_keyboard_control':'rust/crates/client/ui-chat/src/units/u116b/controls.rs:14-35',
   'completed_timing':'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs:157-174',
   'usage_toggle':'rust/apps/dsh-gpui/src/main.rs:20138-20155',
   'escape_key_down':'rust/apps/dsh-gpui/src/main.rs:9727-9737',
   'close_drawer_surface':'rust/apps/dsh-gpui/src/main.rs:10828-10852',
   'shell_mouse_wiring':'rust/apps/dsh-gpui/src/main.rs:20697-20714',
   'session_switch_clear':'rust/apps/dsh-gpui/src/main.rs:20556-20565',
 },
 'checks':{
   'candidate_panel_fixed_above_trigger':'.bottom(px(36.0))' in panel_scope and '.left(px(0.0))' in panel_scope,
   'candidate_panel_has_max_height':'.max_h' in panel_scope or 'max_height' in panel_scope,
   'candidate_panel_has_overflow_scroll':'overflow_y' in panel_scope or '.overflow_scroll' in panel_scope,
   'candidate_panel_has_flip_or_position_fallback':'position-try' in panel_scope or 'flip' in panel_scope,
   'candidate_usage_module_has_outside_handler':'on_mouse_down_out' in src['usage'],
   'candidate_usage_module_has_key_handler':'on_key_down' in src['usage'] or 'KeyDownEvent' in src['usage'],
   'candidate_main_usage_open_turn_lines':usage_open_lines,
   'candidate_usage_mutation_lines':usage_mutation_lines,
   'escape_key_down_mentions_usage':'usage_open_turns' in escape_scope,
   'close_drawer_surface_mentions_usage':'usage_open_turns' in drawer_scope,
   'close_stats_popover_mentions_usage':'usage_open_turns' in close_stats_scope,
   'root_mouse_handlers_mention_usage':'usage_open_turns' in root_mouse_scope,
   'toggle_is_multi_member_btree_set':'BTreeSet<u32>' in src['main'] and '.insert(turn)' in toggle_scope,
   'toggle_clears_siblings_before_insert': bool(re.search(r'usage_open_turns\.clear\(\).*insert\(turn\)',toggle_scope,re.S)),
   'toggle_capacity_eviction_only':'MAX_RESIDENT_TURN_TAILS' in toggle_scope,
   'trigger_activation_uses_on_click':'.on_click' in control_scope,
   'trigger_activation_no_mouse_down':'on_mouse_down' not in control_scope,
   'keyboard_enter_space_activation':'enter' in control_scope and 'space' in control_scope,
   'usage_rendered_only_after_closing':'let Some(closing) = &data.closing else' in src['turn_tail'] and src['turn_tail'].find('let Some(closing) = &data.closing else') < src['turn_tail'].find('let usage_action'),
   'usage_rendered_only_detailed':'if model.detailed_usage' in src['turn_tail'] and 'data.token_usage.as_ref()' in src['turn_tail'],
   'legacy_u115a_still_present':'fn usage_lines' in src['legacy_u115a'],
   'oracle_escape_any_keydown':"if (e.key === 'Escape') setOpen(false)" in (ORACLE/oracle_files['stat-dialog.ts']).read_text(),
   'oracle_outside_pointerdown':'pointerdown' in (ORACLE/oracle_files['useDismissOnOutsidePointer.ts']).read_text(),
   'oracle_capture_click_sibling_close':"document.addEventListener('click', onClick, true)" in (ORACLE/oracle_files['stat-dialog.ts']).read_text(),
   'oracle_panel_clamps_flips_scrolls': all(x in (ORACLE/oracle_files['stat-dialog.module.css']).read_text() for x in ['max-height','overflow-y: auto','position-try-fallbacks']),
 }
}

# Write excerpts.
write('excerpts/rust-u116b-usage-numbered.txt',numbered(src['usage'],1,253))
write('excerpts/rust-u116b-turn-tail-numbered.txt',numbered(src['turn_tail'],145,205))
write('excerpts/rust-u116b-controls-numbered.txt',numbered(src['controls'],1,45))
write('excerpts/rust-main-relevant-numbered.txt','\n'.join(f'-- {k} {regions[k]} --\n{v}' for k,v in region_text.items()))
write('excerpts/rust-format-head-numbered.txt',numbered(src['format'],1,140))
write('excerpts/oracle-TurnUsagePanel-numbered.txt',oracle_numbered(pathlib.Path(oracle_files['TurnUsagePanel.tsx']),1,110))
write('excerpts/oracle-stat-dialog-numbered.txt',oracle_numbered(pathlib.Path(oracle_files['stat-dialog.ts']),1,55))
write('excerpts/oracle-useDismissOnOutsidePointer-numbered.txt',oracle_numbered(pathlib.Path(oracle_files['useDismissOnOutsidePointer.ts']),1,40))
write('excerpts/oracle-stat-dialog-css-numbered.txt',oracle_numbered(pathlib.Path(oracle_files['stat-dialog.module.css']),1,149))
write('excerpts/oracle-TurnTailNodeView-numbered.txt',oracle_numbered(pathlib.Path(oracle_files['TurnTailNodeView.tsx']),27,80))
write('build-manifest-copy.json',json.dumps(manifest,indent=2,sort_keys=True)+'\n')
write('binary-verification.json',json.dumps(binver,indent=2,sort_keys=True)+'\n')
write('runtime-lock.json',json.dumps(lockinfo,indent=2,sort_keys=True)+'\n')
write('mechanical_compare.json',json.dumps(mechanical,indent=2,sort_keys=True)+'\n')

commands=f'''# Exact commands represented by validate_static.py (run {utc()})
git -C {RUST} show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C {RUST} show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs
git -C {RUST} show {COMMIT}:rust/crates/client/ui-chat/src/units/u116b/controls.rs
git -C {RUST} show {COMMIT}:rust/apps/dsh-gpui/src/main.rs
git -C {RUST} show {COMMIT}:rust/crates/client/ui-core/src/chat/format.rs
git -C {RUST} show {COMMIT}:rust/crates/client/ui-chat/src/units/u115a/view.rs
git -C {ORACLE} rev-parse HEAD
git -C {ORACLE} status --porcelain
shasum -a 256 {RUNTIME}/dsh {RUNTIME}/dsh-gpui   # implemented in Python as streaming sha256
stat {RUNTIME}/dsh {RUNTIME}/dsh-gpui             # implemented in Python as pathlib.stat
cat {MANIFEST}
if [ -d /tmp/dsh53-runtime-lock ]; then cat /tmp/dsh53-runtime-lock/owner /tmp/dsh53-runtime-lock/pid; fi
python3 validate_static.py
'''
write('commands.txt',commands)

print(json.dumps({'mechanical':mechanical['checks'],'binary_ok':binver['ok'],'lock':lockinfo},indent=2,sort_keys=True))
