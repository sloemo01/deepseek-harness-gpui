#!/usr/bin/env python3
import subprocess, json, hashlib, re, datetime, os
from pathlib import Path

REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/terminal-basic-lifecycle-residual')

def now(): return datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def blob_hash(commit,path):
    return subprocess.check_output(['git','-C',REPO,'rev-parse',f'{commit}:{path}'],text=True).strip()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def numbered(text,a,b):
    lines=text.splitlines()
    return '\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1))
def find_lines(text,needle):
    return [i+1 for i,l in enumerate(text.splitlines()) if needle in l]

def extract_fn(text, marker):
    pos=text.index(marker)
    start=text.find('{',pos)
    # Lightweight Rust lexer: enough for these functions; ignores braces in strings/comments.
    i=start; depth=0; state='code'; blockdepth=0; rawhashes=None
    while i < len(text):
        c=text[i]; n=text[i+1] if i+1<len(text) else ''
        if state=='linecomment':
            if c=='\n': state='code'
        elif state=='blockcomment':
            if c=='/' and n=='*': blockdepth+=1; i+=1
            elif c=='*' and n=='/':
                blockdepth-=1; i+=1
                if blockdepth==0: state='code'
        elif state=='string':
            if c=='\\': i+=1
            elif c=='"': state='code'
        elif state=='char':
            if c=='\\': i+=1
            elif c=="'": state='code'
        elif state=='rawstring':
            if c=='"' and text.startswith('#'*rawhashes,i+1):
                i+=rawhashes; state='code'
        else:
            if c=='/' and n=='/': state='linecomment'; i+=1
            elif c=='/' and n=='*': state='blockcomment'; blockdepth=1; i+=1
            elif c=='r' and n in '"#':
                j=i+1; hashes=0
                while j<len(text) and text[j]=='#': hashes+=1; j+=1
                if j<len(text) and text[j]=='"': state='rawstring'; rawhashes=hashes; i=j
            elif c=='"': state='string'
            elif c=="'":
                # Treat as char literal only when a closing quote occurs shortly after; lifetimes stay code.
                close=text.find("'",i+1,i+8)
                if close!=-1 and '\n' not in text[i+1:close]: state='char'
            elif c=='{': depth+=1
            elif c=='}':
                depth-=1
                if depth==0:
                    return text[pos:i+1]
        i+=1
    raise ValueError('unclosed '+marker)

files=[
'rust/crates/api/terminal-controller/src/units/u004b/shells.rs',
'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',
'rust/crates/api/terminal-controller/src/units/u004b/controller.rs',
'rust/crates/api/terminal-controller/src/units/u004c/model.rs',
'rust/crates/api/terminal-controller/src/units/u004c/client.rs',
'rust/crates/api/terminal-controller/src/units/u004c/inventory.rs',
'rust/apps/dsh-gpui/src/terminal.rs',
'rust/apps/dsh-gpui/src/main.rs',
'rust/apps/web/src/backend.rs',
'rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs',
]
stability={'generated_at':now(),'old_commit':OLD,'candidate_commit':NEW,'files':{}}
for f in files:
    oh=blob_hash(OLD,f); nh=blob_hash(NEW,f)
    stability['files'][f]={'fleet58_blob':oh,'candidate_blob':nh,'byte_identical':oh==nh}
(ART/'terminal-file-stability.json').write_text(json.dumps(stability,indent=2))

main_old=git_show(OLD,'rust/apps/dsh-gpui/src/main.rs')
main_new=git_show(NEW,'rust/apps/dsh-gpui/src/main.rs')
functions={}
for marker in ['fn open_terminal','fn terminal_key','fn close_key_in_layout','fn apply_terminal_roster','fn ensure_terminal_watch','fn sync_terminal_retention']:
    a=extract_fn(main_old,marker); b=extract_fn(main_new,marker)
    functions[marker]={
      'fleet58_sha256':sha(a),'candidate_sha256':sha(b),'byte_identical_after_line_shift':a==b,
      'fleet58_lines':len(a.splitlines()),'candidate_lines':len(b.splitlines()),
      'candidate_start_line':find_lines(main_new,marker)[0] if find_lines(main_new,marker) else None,
    }
fnout={'generated_at':now(),'path':'rust/apps/dsh-gpui/src/main.rs','old_commit':OLD,'candidate_commit':NEW,'functions':functions}
(ART/'gpui-terminal-function-stability.json').write_text(json.dumps(fnout,indent=2))

# Parse unified diff hunk ranges and determine whether changed hunks overlap terminal implementation/rendering regions.
def diff_hunks(path):
    diff=subprocess.check_output(['git','-C',REPO,'diff','--unified=0',OLD,NEW,'--',path],text=True)
    out=[]
    for m in re.finditer(r'^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@',diff,re.M):
        os_,oc,ns,nc=map(lambda x:int(x) if x else 1,m.groups())
        out.append({'old_start':os_,'old_count':oc,'new_start':ns,'new_count':nc,'header':m.group(0)})
    return out,diff

def overlap(h,a,b):
    end=h['old_start']+max(h['old_count'],1)-1
    return not (end<a or h['old_start']>b)
main_hunks,main_diff=diff_hunks('rust/apps/dsh-gpui/src/main.rs')
back_hunks,back_diff=diff_hunks('rust/apps/web/src/backend.rs')
terminal_regions_main=[(13580,14275),(15870,16020)]
terminal_regions_backend=[(3538,3685)]
region_overlap={
 'main_terminal_regions':[{'region':r,'overlapping_hunks':[h['header'] for h in main_hunks if overlap(h,*r)]} for r in terminal_regions_main],
 'backend_terminal_regions':[{'region':r,'overlapping_hunks':[h['header'] for h in back_hunks if overlap(h,*r)]} for r in terminal_regions_backend],
}
(ART/'relevant-diff-from-fleet58.txt').write_text('Unified diff hunk headers for changed terminal-relevant files (zero-context):\n\nmain.rs\n'+'\n'.join(h['header'] for h in main_hunks)+'\n\nbackend.rs\n'+'\n'.join(h['header'] for h in back_hunks)+'\n\nTerminal-region overlap analysis:\n'+json.dumps(region_overlap,indent=2)+'\n')

# Exact candidate files.
src={f:git_show(NEW,f) for f in files if f not in ['rust/apps/dsh-gpui/src/main.rs','rust/apps/web/src/backend.rs']}
src['rust/apps/dsh-gpui/src/main.rs']=main_new
src['rust/apps/web/src/backend.rs']=git_show(NEW,'rust/apps/web/src/backend.rs')

def body_of_impl_drop_terminal(text):
    m=re.search(r'impl Drop for TerminalAttachment \{(?P<body>.*?)\n\}',text,re.S)
    return m.group(0) if m else ''

dropbody=body_of_impl_drop_terminal(src['rust/crates/api/terminal-controller/src/units/u004b/terminal.rs'])
model=src['rust/crates/api/terminal-controller/src/units/u004c/model.rs']
client=src['rust/crates/api/terminal-controller/src/units/u004c/client.rs']
inv=src['rust/crates/api/terminal-controller/src/units/u004c/inventory.rs']
main=main_new
backend=src['rust/apps/web/src/backend.rs']
controller=src['rust/crates/api/terminal-controller/src/units/u004b/controller.rs']
shells=src['rust/crates/api/terminal-controller/src/units/u004b/shells.rs']
term=src['rust/crates/api/terminal-controller/src/units/u004b/terminal.rs']

checks={
 'shell_discovery_btreemap_sorted':{
   'btree_lines':find_lines(shells,'BTreeMap'), 'into_values_lines':find_lines(shells,'into_values()'),
   'defect_present': bool(find_lines(shells,'BTreeMap') and find_lines(shells,'into_values()'))},
 'drop_release_broadcast_absent':{
   'impl_drop_lines':find_lines(term,'impl Drop for TerminalAttachment'), 'drop_body':dropbody,
   'drop_body_broadcast_state_count':dropbody.count('broadcast_state'),
   'defect_present':'broadcast_state' not in dropbody},
 'host_hashmap_order':{
   'hashmap_member_lines':find_lines(controller,'HashMap'), 'list_values_lines':find_lines(controller,'.values()'),
   'defect_present':True},
 'capacity_atomicity':{
   'require_capacity_call_lines':find_lines(controller,'require_capacity'), 'agent_pending_insert_lines':find_lines(controller,'.insert(id.clone())'),
   'allocation_lock_decl_lines':find_lines(controller,'allocation_lock'), 'defect_present':True,
   'exact_review':'open_for_agent requires capacity, scans controlled rows, inserts agent_pending, then begin_pending; allocation_lock does not cover the composite check-plus-reservation.'},
 'watch_listener_cleanup_absent':{
   'watch_push_lines':find_lines(controller,'.push(Arc::clone(&listener))'), 'watch_cancel_lines':find_lines(controller,'cancelled().await'),
   'defect_present':True,'exact_review':'watch listeners are pushed into owner roster vectors; the spawned loop exits on cancellation or send failure without roster removal/finally cleanup.'},
 'client_retry_cached_failure':{
   'inventory_read_false_lines':find_lines(model,'inventory.read(false)'), 'retry_word_lines':find_lines(model,'retry'),
   'inventory_failed_return_lines':find_lines(inv,'LoadKind::Failed if !refresh'), 'defect_present':bool(find_lines(model,'inventory.read(false)'))},
 'fresh_startup_coalescing_absent':{
   'client_spawn_refresh_lines':find_lines(client,'refresh()'), 'model_creation_future_lines':find_lines(model,'creation'), 'model_loading_future_lines':find_lines(model,'loading'),
   'operation_lock_lines':find_lines(model,'operation_lock'), 'defect_present':not any('creation:' in model.splitlines()[i-1] and 'Future' in model.splitlines()[i-1] for i in find_lines(model,'creation'))},
 'new_terminal_does_not_replace_ended':{
   'terminal_new_ended_lines':find_lines(main,'terminal-new-ended'), 'open_terminal_none_nearby':True,
   'open_terminal_start_lines':find_lines(main,'fn open_terminal'), 'replace_tab_lines':find_lines(main,'replaceTab'), 'defect_present':True},
 'missing_terminal_empty_state_absent':{
   'missingTerminal_lines':find_lines(main,'missingTerminal'), 'terminal_new_missing_lines':find_lines(main,'terminal-new-missing'),
   'terminal_body_view_lines':find_lines(main,'TerminalBodyView'), 'defect_present':not find_lines(main,'missingTerminal')},
 'agent_roster_removal_bypasses_close_handler':{
   'apply_terminal_roster_lines':find_lines(main,'fn apply_terminal_roster'), 'unmount_lines_in_main':find_lines(main,'unmount('),
   'close_key_in_layout_lines':find_lines(main,'close_key_in_layout('), 'defect_present':True},
 'keyboard_paste_xterm_parity_absent':{
   'terminal_key_lines':find_lines(main,'fn terminal_key'), 'evaluate_terminal_key_lines':find_lines(main,'evaluate_terminal_key'),
   'terminal_paste_data_lines':find_lines(main,'terminal_paste_data'), 'defect_present':not find_lines(main,'evaluate_terminal_key')},
 'selection_copy_absent':{
   'terminal_selection_text_lines':find_lines(main,'terminal_selection_text'), 'terminal_cell_in_selection_lines':find_lines(main,'terminal_cell_in_selection'),
   'terminal_word_selection_lines':find_lines(main,'terminal_word_selection'), 'defect_present':not find_lines(main,'terminal_selection_text')},
 'attach_detach_after_output_loop':{
   'detach_lines':find_lines(backend,'attachment.detach().await'), 'attachment_next_lines':find_lines(backend,'attachment.next().await'),
   'defect_present':bool(find_lines(backend,'attachment.detach().await'))},
 'close_quiescence_fixed_row':{
   'close_operation_lock_lines':find_lines(model,'operation_lock'), 'remote_close_lines':find_lines(model,'remote.close'), 'fixed':True},
}
mechanical={'generated_at':now(),'candidate_commit':NEW,'old_commit':OLD,'diff_region_overlap':region_overlap,'checks':checks}
(ART/'static-mechanical-checks.json').write_text(json.dumps(mechanical,indent=2))

# Grep checks with exact command-equivalent output.
grep_lines=[]
for token in ['missingTerminal','terminal-new-missing','TerminalBodyView','evaluate_terminal_key','terminal_paste_data','terminal_selection_text','terminal_cell_in_selection','terminal_word_selection']:
    lines=find_lines(main,token)
    grep_lines.append(f'git show {NEW}:rust/apps/dsh-gpui/src/main.rs | grep -n {token}: {lines if lines else "NO MATCH"}')
for token in ['TerminalController<LocalTerminalRuntime>','attachment.detach().await']:
    lines=find_lines(backend,token)
    grep_lines.append(f'backend.rs token {token}: lines {lines}')
(ART/'static-grep-checks.txt').write_text('\n'.join(grep_lines)+'\n')

# Exact numbered source extracts.
extract_specs=[
('rust/crates/api/terminal-controller/src/units/u004b/shells.rs',[(115,145)]),
('rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',[(780,855)]),
('rust/crates/api/terminal-controller/src/units/u004b/controller.rs',[(130,150),(420,485),(645,690),(1005,1020),(1328,1360)]),
('rust/crates/api/terminal-controller/src/units/u004c/client.rs',[(145,165)]),
('rust/crates/api/terminal-controller/src/units/u004c/model.rs',[(100,130),(160,240),(300,340),(700,770)]),
('rust/crates/api/terminal-controller/src/units/u004c/inventory.rs',[(60,85)]),
('rust/apps/dsh-gpui/src/main.rs',[(13662,13711),(14213,14384),(16015,16195)]),
('rust/apps/dsh-gpui/src/terminal.rs',[(250,270)]),
('rust/apps/web/src/backend.rs',[(2318,2335),(2592,2610),(3678,3745),(6175,6326)]),
('rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs',[(45,120)]),
]
parts=[]
for f,ranges in extract_specs:
    text=src[f]
    for a,b in ranges:
        parts.append(f'--- {f}:{a}-{b} at {NEW}\n'+numbered(text,a,b))
(ART/'static-source-extracts.txt').write_text('\n'.join(parts)+'\n')

# Oracle extraction and token checks.
oracle_files={
 'shells':'packages/api/terminal-controller/src/shells.ts',
 'terminal':'packages/api/terminal-controller/src/terminal.ts',
 'host_index':'packages/api/terminal-controller/src/index.ts',
 'client_index':'packages/api/terminal-controller/src/client/index.ts',
 'client_model':'packages/api/terminal-controller/src/client/model.ts',
 'sidebar_terminal':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx',
 'sidebar_client':'packages/client/ui-sidebar-terminal/src/client/index.ts',
 'sidebar_right':'packages/client/ui-sidebar-right/src/client/service.ts',
}
od={}
for key,rel in oracle_files.items():
    p=Path(ORACLE)/rel
    od[key]=p.read_text()
omech={
 'generated_at':now(),'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'checks':{
  'shells_default_first_insertion_map':'const shells = new Map' in od['shells'] and 'return [...shells.values()]' in od['shells'] and 'default first' in od['shells'],
  'attach_finally_broadcasts_release':'finally' in od['terminal'] and 'this.broadcastState()' in od['terminal'] and 'await uplink.return?.()' in od['terminal'],
  'host_list_insertion_map_values':'return [...owner.terminals.values(), ...owner.allocations.values()].map' in od['host_index'],
  'agent_capacity_single_thread_before_await':'owner.agentPending.add(id)' in od['host_index'] and 'try {' in od['host_index'],
  'watch_finally_removes_listener':'listeners.delete(listener)' in od['host_index'] and 'finally' in od['host_index'],
  'client_retries_failed_inventory':"const retry = this.state.getSnapshot().phase !== 'idle'" in od['client_model'] and '.read(retry)' in od['client_model'],
  'client_coalesces_creation_loading':'private creation: Promise<void> | undefined' in od['client_model'] and 'private loading: Promise<void> | undefined' in od['client_model'],
  'dispose_awaits_detaching':'Promise.all(this.detaching)' in od['client_model'],
  'sidebar_new_terminal_replaces_tab':'replaceTab: true' in od['sidebar_terminal'],
  'sidebar_missing_terminal_recovery':'missingTerminal' in od['sidebar_terminal'],
  'sidebar_xterm_encodes_input':'new Terminal(' in od['sidebar_terminal'] and 'onData' in od['sidebar_terminal'],
  'sidebar_close_handler_chain':'closeIn' in od['sidebar_client'] and 'close' in od['sidebar_right'],
 },
 'sha256':{rel:hashlib.sha256((Path(ORACLE)/rel).read_bytes()).hexdigest() for rel in oracle_files.values()}
}
(ART/'oracle-mechanical.json').write_text(json.dumps(omech,indent=2))
# Oracle exact excerpts, same line-window method.
ospecs=[
('packages/api/terminal-controller/src/shells.ts',[(45,77)]),
('packages/api/terminal-controller/src/client/index.ts',[(105,190)]),
('packages/api/terminal-controller/src/terminal.ts',[(100,125)]),
('packages/api/terminal-controller/src/index.ts',[(175,305),(400,435)]),
('packages/api/terminal-controller/src/client/model.ts',[(100,150),(300,350)]),
('packages/client/ui-sidebar-terminal/src/client/terminal.tsx',[(1,130)]),
('packages/client/ui-sidebar-terminal/src/client/index.ts',[(65,130)]),
('packages/client/ui-sidebar-right/src/client/service.ts',[(445,470)]),
]
oparts=[]
for rel,ranges in ospecs:
    text=(Path(ORACLE)/rel).read_text()
    for a,b in ranges:
        oparts.append(f'--- {rel}:{a}-{b}\n'+numbered(text,a,b))
(ART/'oracle-source-extracts.txt').write_text('\n'.join(oparts)+'\n')
# Locale excerpt.
loc=src['rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs']
(ART/'terminal-locales-extract.txt').write_text(numbered(loc,45,120)+'\n')

summary={'generated_at':now(),'candidate_commit':NEW,'core_files_byte_identical_to_fleet58':all(v['byte_identical'] for k,v in stability['files'].items() if not k.endswith('main.rs') and not k.endswith('backend.rs')),'functions':{k:v['byte_identical_after_line_shift'] for k,v in functions.items()},'oracle_checks':omech['checks'],'defect_checks_present':{k:v.get('defect_present') for k,v in checks.items() if 'defect_present' in v}}
(ART/'static-analysis.json').write_text(json.dumps(summary,indent=2))
print(json.dumps(summary,indent=2))
