#!/usr/bin/env python3
"""Supplemental exact-candidate validation for fleet57 lane: command attachment
admission and post-activation registration mirroring. Read-only."""
import json, pathlib, subprocess
from datetime import datetime, timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-invoke-registry-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
PREV='71192adb8480ad4c6102f808a241edc620829e61'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args): return subprocess.run(args,text=True,capture_output=True)
def show(path):
 r=run(['git','-C',RUST,'show',f'{COMMIT}:{path}'])
 if r.returncode: raise RuntimeError(r.stderr)
 return r.stdout
def ggrep(pattern,paths):
 r=run(['git','-C',RUST,'grep','-n','-E',pattern,COMMIT,'--']+paths)
 return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr,'command':'git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E '+repr(pattern)+' '+COMMIT+' -- '+' '.join(paths)}
def line_of(text,needle,start=1):
 for i,l in enumerate(text.splitlines(),1):
  if i>=start and needle in l:return i
 return None
def excerpt(name, pieces):
 out=[]
 for path,text,a,b,label in pieces:
  lines=text.splitlines(); a=max(1,a); b=min(len(lines),b)
  out.append(f'--- {label} {path} lines {a}-{b}')
  for n in range(a,b+1):out.append(f'{n:5d}\t{lines[n-1]}')
 (OUT/'excerpts'/name).write_text('\n'.join(out)+'\n')
def centered(text,needle,before,after):
 i=line_of(text,needle)
 if i is None: raise RuntimeError('missing '+needle)
 return max(1,i-before),i+after
def main():
 started=utc()
 backend=show('rust/apps/web/src/backend.rs')
 command_plane=show('rust/apps/web/src/command_plane.rs')
 runtime=show('rust/crates/interaction/commands/src/units/u007c/runtime.rs')
 worker=show('rust/crates/cordis/src/js_bridge/node_worker.rs')
 factories=show('rust/crates/boot/app-boot/src/units/u093a/factories.rs')
 greps={
 'production_attachment_runtime_wiring_exact':ggrep('set_attachment_store|register_file_receipt_resolver',['rust/apps','rust/crates/boot','rust/crates/bundle']),
 'all_attachment_runtime_wiring_exact':ggrep('set_attachment_store|register_file_receipt_resolver',['rust']),
 'postcommit_tool_command_live_mirror_exact':ggrep('hostServiceCall\\([\'\"](tools|commands)/(register|dispose)|activation\\.committed.*toolCaptures|activation\\.committed.*commandCaptures',['rust/crates/cordis/src/js_bridge/node_worker.rs']),
 'web_postcommit_live_contrast_exact':ggrep('web/registerRoute|web/disposeRoute|activation && !activation\\.committed',['rust/crates/cordis/src/js_bridge/node_worker.rs']),
 'tool_command_capture_exact':ggrep('activation\\.toolCaptures\\.push|activation\\.commandCaptures\\.push|toolCaptures: activation\\.toolCaptures|commandCaptures: activation\\.commandCaptures',['rust/crates/cordis/src/js_bridge/node_worker.rs']),
 }
 # Evidence excerpts.
 a1,b1=centered(backend,'let attachments = crate::command_plane::open_attachment_store',4,8)
 a2,b2=centered(backend,'command_runtime: options',4,10)
 a3,b3=centered(command_plane,'pub fn open_attachment_store',2,16)
 a4,b4=centered(runtime,'attachment_store: None,',8,16)
 a5,b5=centered(runtime,'pub fn set_attachment_store',2,18)
 a6,b6=centered(runtime,'attachments are unavailable because no attachment store is composed',7,11)
 excerpt('rust_command_attachment_store_gap.txt',[
  ('rust/apps/web/src/backend.rs',backend,a1,b1,'exact candidate'),
  ('rust/apps/web/src/backend.rs',backend,a2,b2,'exact candidate'),
  ('rust/apps/web/src/command_plane.rs',command_plane,a3,b3,'exact candidate'),
  ('rust/crates/interaction/commands/src/units/u007c/runtime.rs',runtime,a4,b4,'exact candidate'),
  ('rust/crates/interaction/commands/src/units/u007c/runtime.rs',runtime,a5,b5,'exact candidate'),
  ('rust/crates/interaction/commands/src/units/u007c/runtime.rs',runtime,a6,b6,'exact candidate'),
 ])
 a,b=centered(worker,'activation.toolCaptures.push',10,15); p1=( 'rust/crates/cordis/src/js_bridge/node_worker.rs',worker,a,b,'exact candidate')
 a,b=centered(worker,'activation.commandCaptures.push',10,15); p2=( 'rust/crates/cordis/src/js_bridge/node_worker.rs',worker,a,b,'exact candidate')
 a,b=centered(worker,'activation.committed = true;',0,18); p3=( 'rust/crates/cordis/src/js_bridge/node_worker.rs',worker,a,b,'exact candidate')
 a,b=centered(worker,"hostServiceCall('web/registerRoute'",9,13); p4=( 'rust/crates/cordis/src/js_bridge/node_worker.rs',worker,a,b,'exact candidate')
 excerpt('rust_postcommit_registration_capture_gap.txt',[p1,p2,p3,p4])
 diff=run(['git','-C',RUST,'diff','--name-only',PREV,COMMIT,'--','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/core/tools/src/units/u022a/js_mirror.rs','rust/crates/boot/plugin-manager/src/units/u094c/tools.rs','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u126a/commands.rs','rust/crates/bundle/web-app/oracle/presets/standard.patch.yml','rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs'])
 prod_lines=[l for l in greps['production_attachment_runtime_wiring_exact']['stdout'].splitlines() if l.strip()]
 non_test_lines=[l for l in prod_lines if '/tests.rs:' not in l and ':tests/' not in l]
 facts={
  'generated_at':started,
  'candidate_commit':COMMIT,
  'baseline_commit':PREV,
  'relevant_file_delta_from_fleet55':diff.stdout.splitlines(),
  'attachment_admission':{
   'backend_opens_command_plane_attachment_store':'open_attachment_store(state_root)' in backend,
   'backend_passes_store_to_command_plane_services':command_plane.count('attachments')>0 and 'attachments,' in backend,
   'production_set_attachment_store_grep_lines':prod_lines,
   'production_non_test_wiring_lines':non_test_lines,
   'production_non_test_wiring_present':bool(non_test_lines),
   'runtime_default_attachment_store_none':line_of(runtime,'attachment_store: None,'),
   'runtime_no_store_error_line':line_of(runtime,'attachments are unavailable because no attachment store is composed'),
   'commands_plugin_apply_lines':line_of(factories,'impl Plugin for CommandsPlugin'),
   'commands_plugin_sets_attachment_store':'set_attachment_store' in factories,
  },
  'post_activation_registration':{
   'tool_capture_push_line':line_of(worker,'activation.toolCaptures.push'),
   'command_capture_push_line':line_of(worker,'activation.commandCaptures.push'),
   'activation_committed_line':line_of(worker,'activation.committed = true;'),
   'activation_result_returns_copies_once_line':line_of(worker,'toolCaptures: activation.toolCaptures',6300),
   'tools_register_host_call_present':'tools/register' in worker,
   'commands_register_host_call_present':'commands/register' in worker,
   'web_route_live_postcommit_contrast_present':"hostServiceCall('web/registerRoute'" in worker,
   'grep_postcommit_stdout':greps['postcommit_tool_command_live_mirror_exact']['stdout'],
  },
  'line_refs':{
   'backend_open_attachment_store':line_of(backend,'let attachments = crate::command_plane::open_attachment_store'),
   'backend_command_runtime_injection':line_of(backend,'command_runtime: options'),
   'runtime_set_attachment_store':line_of(runtime,'pub fn set_attachment_store'),
   'runtime_register_file_receipt_resolver':line_of(runtime,'pub fn register_file_receipt_resolver'),
   'runtime_no_store_error':line_of(runtime,'attachments are unavailable because no attachment store is composed'),
   'worker_tool_capture':line_of(worker,'activation.toolCaptures.push'),
   'worker_command_capture':line_of(worker,'activation.commandCaptures.push'),
   'worker_activation_commit':line_of(worker,'activation.committed = true;'),
  },
  'greps':greps,
 }
 (OUT/'supplemental-static-analysis.json').write_text(json.dumps(facts,indent=2,sort_keys=True)+'\n')
 with (OUT/'mechanical-grep.txt').open('a') as f:
  for name,g in greps.items():
   f.write(f'\n\n## {name}\ncommand: {g["command"]}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}')
 print(json.dumps({'status':'ok','generated_at':started,'path':str(OUT/'supplemental-static-analysis.json')}))
if __name__=='__main__':main()
