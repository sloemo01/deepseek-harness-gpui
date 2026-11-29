#!/usr/bin/env python3
"""Exact-candidate static validation for fleet57 usage-panel-dismiss-residual.
Reads immutable git objects only; writes small machine-readable excerpts/JSON in this artifact dir.
"""
import hashlib, json, os, pathlib, re, subprocess
from datetime import datetime, timezone

COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
PRIOR45='94dca89161d346718661593dcac0d0b06be36273'
PRIOR48='95f4830e7a686e3877023d3e25579d64674e42f2'
PRIOR52='c9ff5b7565c004d124b2c523119c712b01256938'
PRIOR53='6839679c8d6163bd9a392e397c242a1b385b661f'
PRIOR54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
PRIOR55='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
PRIOR56='71192adb8480ad4c6102f808a241edc620829e61'
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/usage-panel-dismiss-residual')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')
RUNTIME=pathlib.Path('/Users/devin/dsh-fleet57-runtime')
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args,cwd=None,check=True):
    return subprocess.run(args,cwd=cwd,text=True,capture_output=True,check=check).stdout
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

def line_numbers(lines,needle): return [i for i,l in enumerate(lines,1) if needle in l]
def line_no(lines,needle):
    rows=line_numbers(lines,needle)
    return rows[0] if rows else None

def extract_same_indent_function(lines,fn_name,indent='    '):
    start=line_no(lines,fn_name)
    if start is None: return '', None, None
    end=len(lines)
    for i in range(start+1,len(lines)+1):
        if lines[i-1].startswith(indent+'fn ') and i != start:
            end=i-1; break
    return '\n'.join(lines[start-1:end]), start, end

files={
 'usage':'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
 'turn_tail':'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs',
 'controls':'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'format':'rust/crates/client/ui-core/src/chat/format.rs',
 'legacy_u115a':'rust/crates/client/ui-chat/src/units/u115a/view.rs',
}
src={k:gitshow(COMMIT,p) for k,p in files.items()}
lines={k:v.splitlines() for k,v in src.items()}
main_lines=lines['main']; usage_lines=lines['usage']

usage_open_lines=line_numbers(main_lines,'usage_open_turns')
usage_mutation_lines=[i for i in usage_open_lines if any(x in main_lines[i-1] for x in ['insert','remove','clear']) or 'usage_open_turns:' in main_lines[i-1]]

escape_fn,escape_start,escape_end=extract_same_indent_function(main_lines,'fn escape_key_down')
drawer_fn,drawer_start,drawer_end=extract_same_indent_function(main_lines,'fn close_drawer_surface')
close_stats_fn,close_stats_start,close_stats_end=extract_same_indent_function(main_lines,'fn close_stats_popover_on_escape')

# Dynamic regions of interest.
def region_around(center,before,after):
    a=max(1,center-before); b=min(len(main_lines),center+after)
    return a,b,numbered(src['main'],a,b)
regions={}
for key,needle,before,after in [
 ('close_stats_popover_on_escape','fn close_stats_popover_on_escape',0,12),
 ('escape_key_down','fn escape_key_down',0,14),
 ('close_drawer_surface','fn close_drawer_surface',0,30),
 ('usage_toggle','let usage_toggle = {',0,20),
 ('shell_key_mouse_wiring','.on_key_down(cx.listener(Self::escape_key_down))',4,24),
 ('session_switch_clear','// statistics dialog never survives a session switch.',0,8),
 ('detailed_mode_projection','let detailed_usage = self',0,8),
]:
    n=line_no(main_lines,needle)
    if n:
        a,b,text=region_around(n,before,after); regions[key]=(a,b,text)
# All usage_open_turns occurrences with enough context to classify mutation ownership.
occurrence_excerpt=[]
for n in usage_open_lines:
    a=max(1,n-4); b=min(len(main_lines),n+5)
    occurrence_excerpt.append(f'-- usage_open_turns occurrence main.rs:{n} context {a}-{b} --\n'+numbered(src['main'],a,b))

# Panel placement scope: the `if open` block in render_turn_usage_panel.
render_line=line_no(usage_lines,'pub fn render_turn_usage_panel')
open_line=None
if render_line:
    for i in range(render_line,len(usage_lines)+1):
        if usage_lines[i-1].strip()=='if open {': open_line=i; break
panel_end=open_line
if open_line:
    for i in range(open_line,len(usage_lines)+1):
        if 'root.into_any_element()' in usage_lines[i-1]: panel_end=i; break
    panel_scope='\n'.join(usage_lines[open_line-1:panel_end])
else:
    panel_scope=''
control_scope=src['controls']
# Toggle scope extends through the RowCallback cast.
toggle_start=line_no(main_lines,'let usage_toggle = {')
toggle_scope=''
if toggle_start:
    toggle_end=min(len(main_lines),toggle_start+24)
    for i in range(toggle_start,min(len(main_lines),toggle_start+35)+1):
        toggle_end=i
        if 'as dsh_client_ui_chat::units::u116b::controls::RowCallback' in main_lines[i-1]: break
    toggle_scope='\n'.join(main_lines[toggle_start-1:toggle_end])
# Root wiring segment begins at the shell Escape registration and covers the root mouse handler.
key_reg=line_no(main_lines,'.on_key_down(cx.listener(Self::escape_key_down))')
root_mouse_scope=''
if key_reg:
    root_mouse_scope='\n'.join(main_lines[key_reg-1:min(len(main_lines),key_reg+25)])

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

def try_gitshow(commit,path):
    r=subprocess.run(['git','-C',str(RUST),'show',f'{commit}:{path}'],text=True,capture_output=True)
    return r.stdout if r.returncode==0 else ''

hash_compare={}
for key,path in files.items():
    row={'path':path,'candidate_sha256':sha(src[key])}
    for label,commit in [('fleet45',PRIOR45),('fleet48',PRIOR48),('fleet52',PRIOR52),('fleet53',PRIOR53),('fleet54',PRIOR54),('fleet55',PRIOR55),('fleet56',PRIOR56)]:
        old=try_gitshow(commit,path)
        row[label+'_sha256']=sha(old) if old else None
        row['changed_since_'+label]=(sha(old)!=row['candidate_sha256']) if old else None
    hash_compare[key]=row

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

def lock_observation():
    info={'path':str(LOCK),'checked_at':utc(),'present':LOCK.exists()}
    if LOCK.exists():
        info['entries']=sorted(p.name for p in LOCK.iterdir())
        info['owner_raw_utf8']=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
        info['pid_raw_utf8']=(LOCK/'pid').read_text(errors='replace') if (LOCK/'pid').exists() else ''
        try:
            pid=int(info['pid_raw_utf8'].strip())
            info['pid_process_alive']=subprocess.run(['kill','-0',str(pid)]).returncode==0
        except Exception:
            info['pid_process_alive']=None
        info['runtime_probe']='not launched: serialized runtime lock exists; this lane never steals another lane\'s lock'
    else:
        info['runtime_probe']='not launched: static exact-source proof was decisive; no dsh/dsh-gpui process started by this lane'
    return info
lockinfo=lock_observation()

usage_module=src['usage']
turn_tail=src['turn_tail']
format_src=src['format']
oracle_stat=(ORACLE/oracle_files['stat-dialog.ts']).read_text()
oracle_outside=(ORACLE/oracle_files['useDismissOnOutsidePointer.ts']).read_text()
oracle_css=(ORACLE/oracle_files['stat-dialog.module.css']).read_text()
oracle_usage=(ORACLE/oracle_files['TurnUsagePanel.tsx']).read_text()
oracle_turn=(ORACLE/oracle_files['TurnTailNodeView.tsx']).read_text()

checks={
  'candidate_panel_fixed_above_trigger':'.bottom(px(36.0))' in panel_scope and '.left(px(0.0))' in panel_scope,
  'candidate_panel_has_max_height':'.max_h' in panel_scope or 'max_height' in panel_scope,
  'candidate_panel_has_overflow_scroll':'overflow_y' in panel_scope or '.overflow_scroll' in panel_scope,
  'candidate_panel_has_flip_or_position_fallback':'position-try' in panel_scope or 'flip' in panel_scope,
  'candidate_usage_module_has_outside_handler':'on_mouse_down_out' in usage_module,
  'candidate_usage_module_has_key_handler':'on_key_down' in usage_module or 'KeyDownEvent' in usage_module,
  'candidate_main_usage_open_turn_lines':usage_open_lines,
  'candidate_usage_mutation_lines':usage_mutation_lines,
  'escape_key_down_mentions_usage':'usage_open_turns' in escape_fn,
  'close_drawer_surface_mentions_usage':'usage_open_turns' in drawer_fn,
  'close_stats_popover_mentions_usage':'usage_open_turns' in close_stats_fn,
  'root_mouse_handlers_mention_usage':'usage_open_turns' in root_mouse_scope,
  'toggle_is_multi_member_btree_set':'usage_open_turns: BTreeSet<u32>' in src['main'] and '.insert(turn)' in toggle_scope,
  'toggle_clears_siblings_before_insert': bool(re.search(r'usage_open_turns\.clear\(\).*insert\(turn\)',toggle_scope,re.S)),
  'toggle_capacity_eviction_only':'MAX_RESIDENT_TURN_TAILS' in toggle_scope,
  'trigger_activation_uses_on_click':'.on_click' in control_scope,
  'trigger_activation_no_mouse_down':'on_mouse_down' not in control_scope,
  'keyboard_enter_space_activation':'enter' in control_scope and 'space' in control_scope,
  'usage_rendered_only_after_closing':'let Some(closing) = &data.closing else' in turn_tail and turn_tail.find('let Some(closing) = &data.closing else') < turn_tail.find('let usage_action'),
  'usage_rendered_only_detailed':'if model.detailed_usage' in turn_tail and 'data.token_usage.as_ref()' in turn_tail,
  'detailed_mode_projection_matches_setting':'setting("ui-chat", "performanceUsage")' in src['main'] and 'PerformanceUsageMode::Detailed' in src['main'],
  'content_rows_include_oracle_optional_facts':all(x in usage_module for x in ['TurnUsageDetailRow','message.turnUsage.model','message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output','message.turnUsage.reasoning']),
  'legacy_u115a_still_present':'fn usage_lines' in src['legacy_u115a'],
  'oracle_escape_any_keydown':"if (e.key === 'Escape') setOpen(false)" in oracle_stat,
  'oracle_outside_pointerdown':'pointerdown' in oracle_outside,
  'oracle_capture_click_sibling_close':"document.addEventListener('click', onClick, true)" in oracle_stat,
  'oracle_panel_clamps_flips_scrolls': all(x in oracle_css for x in ['max-height','overflow-y: auto','position-try-fallbacks']),
  'oracle_content_rows': all(x in oracle_usage for x in ['message.turnUsage.model','message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output','message.turnUsage.reasoning']),
  'oracle_completed_timing': 'if (closing === null)' in oracle_turn and 'usageAction={detailed' in oracle_turn,
  'oracle_trigger_click': 'onClick={() => { setOpen(!open) }}' in oracle_usage,
}

# Dynamic exact candidate references.
def ref(path,src_lines,needle,span=0):
    n=line_no(src_lines,needle)
    if n is None: return None
    return f'{path}:{n}' if span==0 else f'{path}:{n}-{n+span}'
line_refs={
  'usage_panel_placement':f"rust/crates/client/ui-chat/src/units/u116b/usage.rs:{open_line}-{panel_end}" if open_line else None,
  'usage_trigger_content':'rust/crates/client/ui-chat/src/units/u116b/usage.rs:198-242',
  'usage_dialog_content':'rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111,113-197',
  'click_keyboard_control':'rust/crates/client/ui-chat/src/units/u116b/controls.rs:14-35',
  'completed_timing':'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs:157-174',
  'usage_toggle':ref(files['main'],main_lines,'let usage_toggle = {',17),
  'escape_key_down':f'rust/apps/dsh-gpui/src/main.rs:{escape_start}-{escape_end}' if escape_start else None,
  'close_drawer_surface':f'rust/apps/dsh-gpui/src/main.rs:{drawer_start}-{drawer_end}' if drawer_start else None,
  'close_stats_popover':f'rust/apps/dsh-gpui/src/main.rs:{close_stats_start}-{close_stats_end}' if close_stats_start else None,
  'shell_mouse_wiring':f'rust/apps/dsh-gpui/src/main.rs:{key_reg}-{min(len(main_lines),key_reg+19)}' if key_reg else None,
  'session_switch_clear':ref(files['main'],main_lines,'self.usage_open_turns.clear();',0),
  'detailed_mode_projection':ref(files['main'],main_lines,'let detailed_usage = self',6),
  'usage_open_turns_all_lines':[f'rust/apps/dsh-gpui/src/main.rs:{n}' for n in usage_open_lines],
}

mechanical={
 'validated_at':utc(),
 'candidate_commit':COMMIT,
 'oracle_commit':oracle_commit,
 'oracle_status_porcelain_empty':oracle_status.strip()=='',
 'hash_compare':hash_compare,
 'line_refs':line_refs,
 'checks':checks,
 'usage_open_turns_mutation_inventory':[{
    'line':n,
    'text':main_lines[n-1].strip(),
    'nearest_context':numbered(src['main'],max(1,n-2),min(len(main_lines),n+2)),
 } for n in usage_open_lines],
}

# Write excerpts.
write('excerpts/rust-u116b-usage-numbered.txt',numbered(src['usage'],1,253))
write('excerpts/rust-u116b-turn-tail-numbered.txt',numbered(src['turn_tail'],145,205))
write('excerpts/rust-u116b-controls-numbered.txt',numbered(src['controls'],1,45))
write('excerpts/rust-main-relevant-numbered.txt','\n'.join(f'-- {k} {v[0]}-{v[1]} --\n{v[2]}' for k,v in regions.items()))
write('excerpts/rust-main-usage-open-turns-all-occurrences.txt','\n'.join(occurrence_excerpt))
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
git -C {RUST} grep -n usage_open_turns {COMMIT} -- rust/apps/dsh-gpui/src/main.rs
git -C {ORACLE} rev-parse HEAD
git -C {ORACLE} status --porcelain
shasum -a 256 {RUNTIME}/dsh {RUNTIME}/dsh-gpui   # implemented in Python as streaming sha256
stat {RUNTIME}/dsh {RUNTIME}/dsh-gpui             # implemented in Python as pathlib.stat
cat {MANIFEST}
if [ -d /tmp/dsh57-runtime-lock ]; then cat /tmp/dsh57-runtime-lock/owner /tmp/dsh57-runtime-lock/pid; fi
python3 validate_static.py
'''
write('commands.txt',commands)

print(json.dumps({'mechanical':checks,'binary_ok':binver['ok'],'lock':lockinfo,'line_refs':line_refs},indent=2,sort_keys=True))
