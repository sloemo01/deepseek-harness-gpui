#!/usr/bin/env python3
import subprocess,hashlib,json,re
from pathlib import Path
R='/Users/devin/repos/deepseek-harness-gpui'
A='94dca89161d346718661593dcac0d0b06be36273'
B='95f4830e7a686e3877023d3e25579d64674e42f2'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/commands-compact-export-feedback-residual')
def show(c,p):
    return subprocess.check_output(['git','-C',R,'show',f'{c}:{p}']).decode()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_of(text, needle):
    i=text.find(needle)
    return None if i<0 else text[:i].count('\n')+1
def extract_between(text,start,end):
    a=text.index(start)
    b=text.index(end,a)
    return text[a:b]
def extract_fn(text,name,indent='    '):
    start=text.index(f'{indent}fn {name}')
    nxt=text.find(f'\n{indent}fn ',start+1)
    if nxt<0: nxt=len(text)
    return text[start:nxt]
paths=['rust/apps/web/src/command_handlers.rs','rust/crates/compaction/command-compact/src/units/u037a/mod.rs','rust/crates/feedback/command-feedback/src/units/u004c/mod.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh/src/desktop.rs','rust/apps/web/src/backend.rs','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/session-query/session-log-export/src/units/u030b/routes.rs','rust/crates/session-query/session-log-export/src/units/u030b/client.rs']
file_rows=[]
for p in paths:
    a,b=show(A,p),show(B,p)
    file_rows.append({'path':p,'fleet45_sha256':sha(a),'candidate_sha256':sha(b),'byte_identical':a==b,'candidate_lines':len(b.splitlines())})
# Function/block comparison for files whose whole-file hash changed for unrelated wave26/central work.
surface_a,surface_b=show(A,'rust/crates/client/ui-commands/src/units/u144b/surface.rs'),show(B,'rust/crates/client/ui-commands/src/units/u144b/surface.rs')
main_a,main_b=show(A,'rust/apps/dsh-gpui/src/main.rs'),show(B,'rust/apps/dsh-gpui/src/main.rs')
cmd_b=show(B,'rust/apps/web/src/command_handlers.rs')
desktop_b=show(B,'rust/apps/dsh/src/desktop.rs')
blocks=[]
def block(name,path,a,b,line):
    blocks.append({'name':name,'path':path,'fleet45_sha256':sha(a),'candidate_sha256':sha(b),'byte_identical':a==b,'candidate_start_line':line})
def extract_pubfn(text,name):
    start=text.index(f'pub fn {name}')
    nxt=text.find('\n#[cfg(test)]',start)
    return text[start:nxt]
block('admit_outcome','rust/crates/client/ui-commands/src/units/u144b/surface.rs',extract_pubfn(surface_a,'admit_outcome'),extract_pubfn(surface_b,'admit_outcome'),line_of(surface_b,'pub fn admit_outcome'))
for name in ['execute_command_line','pick_command_candidate','execute_claimed_command']:
    aa=extract_fn(main_a,name); bb=extract_fn(main_b,name)
    block(name,'rust/apps/dsh-gpui/src/main.rs',aa,bb,line_of(main_b,f'fn {name}'))
# Download block keyed by stable row id through closing row; whitespace exact comparison.
marker='rows = rows.child(native_header_menu_row(\n                    "session-download-log",'
endmarker='rows = rows.child(div().h(px(1.0)).my(px(4.0)).bg(p.alias_border_l3));'
aa=extract_between(main_a,marker,endmarker); bb=extract_between(main_b,marker,endmarker)
block('session-download-log menu block','rust/apps/dsh-gpui/src/main.rs',aa,bb,line_of(main_b,'"session-download-log"'))
# Static production facts at exact candidate.
invoke_start=line_of(cmd_b,'impl CommandHandler for CatalogCommandHandler')
export_arm=line_of(cmd_b,'"export" =>')
feedback_arm=line_of(cmd_b,'"feedback" =>')
fallback=line_of(cmd_b,'name => unsupported(name)')
register_compact=line_of(cmd_b,'"@deepseek-ai/dsh-command-compact"')
facts={
 'candidate_commit':B,
 'baseline_commit':A,
 'file_comparisons':file_rows,
 'relevant_block_comparisons':blocks,
 'command_handler_facts':{
   'compact_registered_line':register_compact,
   'invoke_impl_line':invoke_start,
   'export_arm_line':export_arm,
   'feedback_arm_line':feedback_arm,
   'fallback_line':fallback,
   'has_compact_arm':bool(re.search(r'"compact"\s*=>',cmd_b)),
   'feedback_hardcoded_anonymous_line':line_of(cmd_b,'"anonymous",'),
   'feedback_append_kind_line':line_of(cmd_b,'.append_session_event("feedback"'),
   'feedback_source_seq_line':line_of(cmd_b,'source_event_seq: Some(seq)'),
 },
 'gpui_facts':{
   'execute_command_line_line':line_of(main_b,'fn execute_command_line'),
   'execute_command_line_discards_ok_false':'if let Err(error) = session.command(line).await' in extract_fn(main_b,'execute_command_line'),
   'claimed_execute_maps_none_line':line_of(main_b,'return Err(format!("unknown or malformed command: {line}"));'),
   'bare_no_input_detached_call_line':line_of(main_b,'this.execute_command_line(format!("/{}", command.name), true, cx);'),
   'menu_no_input_detached_call_line':line_of(main_b,'self.execute_command_line(format!("/{}", command.name), false, cx);'),
   'download_fixed_json_line':line_of(main_b,'dsh-session-log.json'),
   'download_write_line':line_of(main_b,'std::fs::write(path, log.clone())'),
   'has_command_executed_listener':'command/executed' in main_b,
   'has_session_export_route_use':'session.export' in main_b or 'includeDescendants' in main_b,
 },
 'desktop_facts':{
   'desktop_admission_line':line_of(desktop_b,'DesktopAdmission::new'),
   'webserver_attach_line':line_of(desktop_b,'.with_webserver(webserver)'),
   'uses_host_authentication_desktop':('authentication_desktop' in desktop_b or 'DesktopAuthenticationProvider' in desktop_b),
 },
}
(ART/'static-analysis.json').write_text(json.dumps(facts,indent=2)+'\n')
print(json.dumps(facts,indent=2))
