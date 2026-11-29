#!/usr/bin/env python3
"""Validation-only exact-candidate static evidence extractor for fleet48."""
import json, pathlib, re, subprocess
from datetime import datetime, timezone

OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/plugin-invoke-registry-residual')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT='95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args,cwd=None): return subprocess.run(args,cwd=cwd,text=True,capture_output=True)
def git_show(path):
 r=run(['git','-C',str(RUST),'show',f'{COMMIT}:{path}'])
 if r.returncode: raise RuntimeError(r.stderr)
 return r.stdout
def grep(pattern,paths):
 r=run(['git','-C',str(RUST),'grep','-n','-E',pattern,COMMIT,'--']+paths)
 return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
def oracle_text(path): return (ORACLE/path).read_text()
def oracle_commit(): return run(['git','-C',str(ORACLE),'rev-parse','HEAD']).stdout.strip()
def lines(text): return text.splitlines()
def find_line(text,needle,default=None):
 for i,l in enumerate(text.splitlines(),1):
  if needle in l: return i
 return default
def excerpt(name,source,ranges,origin):
 out=[]; ls=source.splitlines()
 for a,b in ranges:
  a=max(1,a); b=min(len(ls),b); out.append(f'--- {origin} lines {a}-{b}')
  for n in range(a,b+1): out.append(f'{n:5d}\t{ls[n-1]}')
 (OUT/'excerpts'/name).write_text('\n'.join(out)+'\n')
def centered(source,needle,before=8,after=18):
 n=find_line(source,needle)
 return None if n is None else (max(1,n-before),n+after)
def oracle_excerpt(name,path,ranges): excerpt(name,oracle_text(path),ranges,'oracle '+path)

def split_top_level(text):
 parts=[]; start=depth=0; string=esc=False
 for i,ch in enumerate(text):
  if string:
   if esc: esc=False
   elif ch=='\\': esc=True
   elif ch=='"': string=False
   continue
  if ch=='"': string=True
  elif ch in '([{': depth+=1
  elif ch in ')]}': depth-=1
  elif ch==',' and depth==0:
   parts.append(text[start:i].strip()); start=i+1
 parts.append(text[start:].strip())
 return parts

def catalog_rows(source):
 rows=[]; pos=0
 while True:
  idx=source.find('catalog_definition(\n            "',pos)
  if idx<0: break
  i=idx+len('catalog_definition('); depth=1; string=esc=False; j=i
  while j<len(source) and depth:
   ch=source[j]
   if string:
    if esc: esc=False
    elif ch=='\\': esc=True
    elif ch=='"': string=False
   else:
    if ch=='"': string=True
    elif ch=='(': depth+=1
    elif ch==')': depth-=1
   j+=1
  args=split_top_level(source[i:j-1])
  def unquote(v):
   m=re.fullmatch(r'"((?:[^"\\]|\\.)*)"',v.strip())
   return bytes(m.group(1),'utf8').decode('unicode_escape') if m else v.strip()
  row={'definition_id':unquote(args[0]),'name':unquote(args[1]),'description':unquote(args[2]),'input_expr':args[3],'record_input_expr':args[4]}
  m=re.search(r'command_input\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*(true|false)\s*,?\s*\)',args[3],re.S)
  row['input']={'hint':bytes(m.group(1),'utf8').decode('unicode_escape'),'attachments':m.group(2)=='true'} if m else None
  row['record_input']={'Some(false)':False,'Some(true)':True}.get(args[4].strip())
  row['line']=source[:idx].count('\n')+1
  rows.append(row); pos=j
 return rows

def main():
 (OUT/'excerpts').mkdir(parents=True,exist_ok=True); (OUT/'logs').mkdir(parents=True,exist_ok=True)
 files={
  'backend':'rust/apps/web/src/backend.rs',
  'command_handlers':'rust/apps/web/src/command_handlers.rs',
  'desktop':'rust/apps/dsh/src/desktop.rs',
  'desktop_remote':'rust/apps/dsh/src/desktop_remote.rs',
  'runtime_boot':'rust/apps/dsh/src/runtime_boot.rs',
  'composer':'rust/crates/api/session-controller/src/units/u002/composer.rs',
  'js_bridge':'rust/crates/cordis/src/js_bridge/mod.rs',
  'command_mirror':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',
  'tool_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs',
  'factories':'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
  'plugin_tools':'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs',
  'plugin_manager':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',
  'transcript':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
  'commands_view':'rust/crates/client/ui-chat/src/units/u126a/commands.rs',
  'gpui_main':'rust/apps/dsh-gpui/src/main.rs',
 }
 src={k:git_show(p) for k,p in files.items()}
 # Exact candidate excerpts, centered on current line positions rather than stale fleet45 line numbers.
 excerpt('rust_js_bridge_command_capture.txt',src['js_bridge'],[(68,95),(432,475),(795,820),(887,907),(1430,1468)],'candidate '+files['js_bridge'])
 excerpt('rust_command_mirror.txt',src['command_mirror'],[(1,45),(61,126),(132,176)],'candidate '+files['command_mirror'])
 excerpt('rust_boot_command_tool_mirrors.txt',src['factories'],[(1198,1252)],'candidate '+files['factories'])
 excerpt('rust_backend_options_and_registries.txt',src['backend'],[(1611,1664),(3078,3105),(3216,3320),(3448,3490)],'candidate '+files['backend'])
 excerpt('rust_commands_endpoints.txt',src['backend'],[(690,738),(5828,5852)],'candidate '+files['backend'])
 excerpt('rust_command_catalog.txt',src['command_handlers'],[(744,835)],'candidate '+files['command_handlers'])
 excerpt('rust_desktop_composition.txt',src['desktop'],[(164,205)],'candidate '+files['desktop'])
 excerpt('rust_desktop_remote.txt',src['desktop_remote'],[(681,734)],'candidate '+files['desktop_remote'])
 excerpt('rust_runtime_boot_plugin_manager.txt',src['runtime_boot'],[(1068,1082)],'candidate '+files['runtime_boot'])
 excerpt('rust_plugin_manager_tools.txt',src['plugin_tools'],[(375,450),(488,560)],'candidate '+files['plugin_tools'])
 excerpt('rust_plugin_manager_remote_methods.txt',src['plugin_manager'],[(2279,2305)],'candidate '+files['plugin_manager'])
 excerpt('rust_turn_composer.txt',src['composer'],[(2150,2185)],'candidate '+files['composer'])
 excerpt('rust_chat_command_live.txt',src['transcript'],[(338,391),(111,163),(2001,2010)],'candidate '+files['transcript'])
 # The second tuple above is intentionally corrected below if it falls outside the true helper location.
 # Write a focused live renderer excerpt using search positions.
 lr=find_line(src['transcript'],'fn render_command_status_row') or 111
 rowdisp=find_line(src['transcript'],'Row::Command') or 2001
 excerpt('rust_chat_command_live.txt',src['transcript'],[(330,392),(lr,lr+58),(max(1,rowdisp-5),rowdisp+15)],'candidate '+files['transcript'])
 excerpt('rust_chat_command_correct_unused.txt',src['commands_view'],[(60,230),(323,390)],'candidate '+files['commands_view'])
 rr=find_line(src['gpui_main'],'render_row_with_interactions(') or 20341
 excerpt('rust_gpui_live_row_wiring.txt',src['gpui_main'],[(106,110),(rr-8,rr+10)],'candidate '+files['gpui_main'])
 excerpt('rust_gpui_commands_remote_usage.txt',src['gpui_main'],[(12405,12435),(12625,12650)],'candidate '+files['gpui_main'])
 # Oracle excerpts and refs.
 oracle_files={
  'commands_readme':'packages/interaction/commands/README.md','commands_index':'packages/interaction/commands/src/index.ts',
  'plugin_index':'packages/boot/plugin-manager/src/index.ts','plugin_tools':'packages/boot/plugin-manager/src/tools.ts',
  'standard_patch':'packages/bundle/web-app/presets/standard.patch.yml','core_tools':'packages/core/tools/src/index.ts',
  'generic_card':'packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx','status_row':'packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx','disclosure':'packages/client/ui-primitives/src/DisclosureRow.tsx',
  'compact':'packages/compaction/command-compact/src/index.ts','export':'packages/session-query/session-log-export/src/index.ts','feedback':'packages/feedback/command-feedback/src/index.ts','goal':'packages/goal/command-goal/src/index.ts','permission':'packages/interaction/permission-presets/src/index.ts','plan':'packages/plan/plan-mode/src/index.ts'}
 osrc={k:oracle_text(p) for k,p in oracle_files.items()}
 oracle_excerpt('oracle_commands.txt',oracle_files['commands_readme'],[(30,53)])
 with (OUT/'excerpts'/'oracle_commands.txt').open('a') as f:
  ls=osrc['commands_index'].splitlines()
  for a,b in [(258,320),(332,430)]:
   f.write(f'--- oracle {oracle_files["commands_index"]} lines {a}-{b}\n')
   for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
 oracle_excerpt('oracle_plugin_manager_tool.txt',oracle_files['plugin_tools'],[(90,163)])
 oracle_excerpt('oracle_standard_patch.txt',oracle_files['standard_patch'],[(125,139)])
 oracle_excerpt('oracle_core_tools_registry.txt',oracle_files['core_tools'],[(111,150)])
 oracle_excerpt('oracle_plugin_manager_remote_methods.txt',oracle_files['plugin_index'],[(417,480),(505,512),(611,630),(687,690),(745,748),(936,940),(954,958),(976,980),(1128,1141),(1155,1158)])
 oracle_excerpt('oracle_chat_command.txt',oracle_files['generic_card'],[(1,28)])
 with (OUT/'excerpts'/'oracle_chat_command.txt').open('a') as f:
  for path,ranges in [(oracle_files['status_row'],[(23,58)]),(oracle_files['disclosure'],[(43,122)])]:
   ls=oracle_text(path).splitlines()
   for a,b in ranges:
    f.write(f'--- oracle {path} lines {a}-{b}\n')
    for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
 with (OUT/'excerpts'/'oracle_first_party_command_catalog.txt').open('w') as f:
  for path,ranges in [(oracle_files['compact'],[(98,108)]),(oracle_files['export'],[(80,88)]),(oracle_files['feedback'],[(118,127)]),(oracle_files['goal'],[(191,199)]),(oracle_files['permission'],[(262,268)]),(oracle_files['plan'],[(248,255)])]:
   ls=oracle_text(path).splitlines()
   for a,b in ranges:
    f.write(f'--- oracle {path} lines {a}-{b}\n')
    for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
 # Greps.
 greps={
  'cordis_command_word_in_js_bridge':grep('command|Command',['rust/crates/cordis/src/js_bridge/mod.rs']),
  'command_mirror_wiring':grep('CommandRuntimeMirror|JS_COMMAND_MIRROR_SERVICE_KEY|JsCommandMirror',['rust/**/*.rs']),
  'legacy_tooling_and_mirror':grep('JsToolMirror|legacy_tools|LegacyTool',['rust/**/*.rs']),
  'plugin_manager_model_tool_in_active_backend':grep('PluginManagerTool|tool-plugin-manager',['rust/apps/web','rust/crates/api/session-controller','rust/crates/core/tools']),
  'plugin_manager_authorization':grep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization',['rust/**/*.rs']),
  'render_command_node_view_references':grep('render_command_node_view',['rust/crates/client/ui-chat/src','rust/apps/dsh-gpui/src']),
 }
 (OUT/'mechanical-grep.txt').write_text('\n\n'.join(f'## {n}\ncommand: git grep -n -E {g["pattern"]!r} {COMMIT} -- {" ".join(g["paths"])}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}' for n,g in greps.items()))
 # Method comparison.
 mm=re.search(r'pub const METHODS: \[&\'static str; 15\] = \[(.*?)\];',src['plugin_manager'],re.S)
 rust_methods=re.findall(r'"([^"]+)"',mm.group(1)) if mm else []
 oracle_methods=[]; ol=osrc['plugin_index'].splitlines()
 oracle_method_lines={}
 for i,l in enumerate(ol):
  if l.strip()=='@Remote' and i+1<len(ol):
   m=re.search(r'(?:async\s+)?([A-Za-z0-9_]+)\s*\(',ol[i+1].strip())
   if m: oracle_methods.append(m.group(1)); oracle_method_lines[m.group(1)]=i+2
 rows=catalog_rows(src['command_handlers'])
 rust_projection=[{k:r[k] for k in ('definition_id','name','description','input','record_input')} for r in rows]
 oracle_projection=[
  {'definition_id':'@deepseek-ai/dsh-command-compact','name':'compact','description':'Compact older conversation history','input':None,'record_input':None},
  {'definition_id':'@deepseek-ai/dsh-session-log-export','name':'export','description':'Download this Session log as a ZIP archive','input':None,'record_input':None},
  {'definition_id':'@deepseek-ai/dsh-command-feedback','name':'feedback','description':'Record feedback about this session','input':{'hint':'<text>','attachments':False},'record_input':False},
  {'definition_id':'@deepseek-ai/dsh-command-goal','name':'goal','description':'Set or view the goal for a long-running task','input':{'hint':'[<objective>|clear|edit <objective>|pause|resume]','attachments':True},'record_input':None},
  {'definition_id':'@deepseek-ai/dsh-permission-presets','name':'permission','description':'Switch the permission preset (sandbox mode + approval policy)','input':{'hint':'<preset>','attachments':False},'record_input':None},
  {'definition_id':'@deepseek-ai/dsh-plan-mode','name':'plan','description':'Enter or leave plan mode','input':{'hint':'[off|message]','attachments':True},'record_input':None},
 ]
 diff=run(['git','-C',str(RUST),'diff','--name-only',FLEET45,COMMIT,'--','rust/crates/cordis','rust/crates/interaction/commands','rust/crates/boot/plugin-manager','rust/crates/boot/app-boot','rust/apps/web/src/backend.rs','rust/apps/web/src/command_handlers.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/runtime_boot.rs','rust/crates/client/ui-chat','rust/crates/client/ui-plugin-manager'])
 (OUT/'fleet45-to-candidate-relevant-files.txt').write_text(diff.stdout)
 live_fn=src['transcript'][src['transcript'].find('fn render_command_status_row'):src['transcript'].find('/// Render a projected automatic compaction row')]
 static={
  'generated_at':utc(),'candidate_commit':COMMIT,'fleet45_candidate_commit':FLEET45,'oracle_commit':oracle_commit(),
  'relevant_files_changed_since_fleet45':diff.stdout.splitlines(),
  'plugin_manager_remote_method_comparison':{'rust_methods':rust_methods,'oracle_methods':oracle_methods,'oracle_method_lines':oracle_method_lines,'exact_order_equal':rust_methods==oracle_methods,'rust_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2280-2296','oracle_ref':'packages/boot/plugin-manager/src/index.ts @Remote lines 417-1155'},
  'first_party_command_catalog_comparison':{'rust_rows':rust_projection,'oracle_rows':oracle_projection,'exact_equal':rust_projection==oracle_projection,'rust_ref':'rust/apps/web/src/command_handlers.rs:762-828'},
  'negative_and_composition_facts':{
   'js_bridge_command_word_match_count':len(greps['cordis_command_word_in_js_bridge']['stdout'].splitlines()),
   'js_bridge_has_command_capture_type':'pub struct JsCommandCapture' in src['js_bridge'],
   'js_bridge_activation_mirrors_commands':'mirror_command(capture' in src['js_bridge'],
   'app_boot_commands_plugin_installs_command_mirror':'JS_COMMAND_MIRROR_SERVICE_KEY' in src['factories'],
   'browser_backend_options_fields':['documents_directory','documents_lookup_timeout','directory_picker','legacy_tools','compose_plugin_manager','workspace_file_max_entries'],
   'browser_backend_options_has_external_command_runtime_field':'command_runtime' in src['backend'][src['backend'].find('pub struct BrowserBackendOptions'):src['backend'].find('impl Default for BrowserBackendOptions')],
   'browser_backend_options_has_external_tool_registry_field':'tool_registry' in src['backend'][src['backend'].find('pub struct BrowserBackendOptions'):src['backend'].find('impl Default for BrowserBackendOptions')],
   'browser_backend_default_legacy_tools_none':'legacy_tools: None' in src['backend'],
   'browser_backend_creates_fresh_tool_registry':'let tool_registry = Arc::new(ToolRegistry::new());' in src['backend'],
   'browser_backend_creates_fresh_command_runtime':'let command_runtime = Arc::new(CommandRuntime::new());' in src['backend'],
   'desktop_extracts_tools_service':'.get::<dsh_core_tools' in src['desktop'] or '.get::<ToolRegistry' in src['desktop'] or '"tools"' in src['desktop'],
   'desktop_extracts_commands_service':'"commands"' in src['desktop'] or 'CommandRuntime' in src['desktop'],
   'desktop_remote_uses_default_options_except_plugin_manager':'..dsh_app_web::backend::BrowserBackendOptions::default()' in src['desktop_remote'],
   'active_backend_plugin_manager_model_tool_mentions':len(greps['plugin_manager_model_tool_in_active_backend']['stdout'].splitlines()),
   'authorization_grep_files':sorted({(x[len(COMMIT)+1:].split(':',1)[0] if x.startswith(COMMIT+':') else x.split(':',1)[0]) for x in greps['plugin_manager_authorization']['stdout'].splitlines()}),
   'turn_composer_consumes_backend_registry':'CanonicalToolResolver::new' in src['composer'] and 'services.tool_registry' in src['composer'],
  },
  'chat_command_visibility':{
   'candidate_fold_has_correct_state_mapping':all(s in src['transcript'] for s in ['"running".into()','"ok".into()','"error".into()','text.contains(\'\\n\')']),
   'correct_u126a_renderer_exists':'render_command_node_view' in src['commands_view'] and 'expanded && model.body.is_some()' in src['commands_view'],
   'render_command_node_view_reference_count':len(greps['render_command_node_view_references']['stdout'].splitlines()),
   'gpui_live_uses_u115a_render_row_with_interactions':'render_row_with_interactions(' in src['gpui_main'],
   'u115a_body_always_rendered_without_disclosure':'if let Some(body) = body {' in live_fn and 'expanded &&' not in live_fn,
   'u115a_has_chevron_or_command_icon_in_live_renderer':'chevron' in live_fn or 'api-outline' in live_fn,
  }
 }
 (OUT/'static-analysis.json').write_text(json.dumps(static,indent=2,sort_keys=True)+'\n')
 matrix=[
  {'surface':'commands/list desktop host endpoint','candidate_static':'pass','classification':'still-fixed','evidence':'backend.rs registers commands/list at 5838-5848; desktop_remote.rs:717-728 derives owner routes from dispatcher inventory','runtime':'blocked_lock_contention_static_only'},
  {'surface':'commands/execute desktop host endpoint','candidate_static':'pass','classification':'still-fixed','evidence':'backend.rs:696-734 registers commands/execute; execution uses backend command_runtime at 3467-3479; inventory derivation exposes it','runtime':'blocked_lock_contention_static_only'},
  {'surface':'first-party command registry/catalog composition','candidate_static':'pass' if rust_projection==oracle_projection else 'fail','classification':'still-fixed' if rust_projection==oracle_projection else 'changed','evidence':'command_handlers.rs catalog projection exact comparison in static-analysis.json','runtime':'blocked_lock_contention_static_only'},
  {'surface':'installed-plugin ctx.commands.register mirroring into production GPUI commands/list+execute','candidate_static':'fail','classification':'residual fleet45 PIR-D1, changed implementation','evidence':'capture/mirror now exists in js_bridge+app_boot, but BrowserBackendOptions cannot accept the booted CommandRuntime and backend.rs:3274 creates a fresh registry; desktop extracts no commands service','runtime':'not-viable-without-production-wiring'},
  {'surface':'installed/legacy plugin ctx.tools.register reaching production model registry','candidate_static':'fail','classification':'residual fleet45 PIR-D2','evidence':'booted tools mirror exists, but backend.rs:3218 creates a fresh ToolRegistry; options/default legacy_tools None; desktop extracts no tools service and turn composer consumes only backend services.tool_registry','runtime':'not-viable-without-production-wiring'},
  {'surface':'plugin_manager model tool in active GPUI model registry','candidate_static':'fail','classification':'residual fleet45 PIR-D3','evidence':'zero PluginManagerTool/tool-plugin-manager matches in active backend/session-controller/core-tools; fresh registry registers bash/jobs/file only','runtime':'statically-decisive'},
  {'surface':'plugin_manager authorization adapter','candidate_static':'fail','classification':'residual fleet45 PIR-D4','evidence':'PluginManagerAuthorization occurs only as trait/wrapper/key/consumption in u094c/tools.rs; no provider implementation in rust/','runtime':'masked-by-active-registry-absence'},
  {'surface':'pluginManager/* UI remote namespace','candidate_static':'pass' if rust_methods==oracle_methods else 'fail','classification':'still-pass' if rust_methods==oracle_methods else 'changed','evidence':'15 oracle @Remote method names exact-order comparison in static-analysis.json','runtime':'blocked_lock_contention_static_only'},
  {'surface':'chat-visible command lifecycle state mapping','candidate_static':'partial-pass','classification':'still-pass-for-state-mapping','evidence':'u115a fold maps absent/success/failure outcome to running/ok/error and carries multiline body','runtime':'blocked_lock_contention_static_only'},
  {'surface':'chat command multiline body disclosure/visual parity','candidate_static':'fail','classification':'residual fleet45 PIR-D5','evidence':'correct u126a renderer remains unreferenced; live GPUI uses u115a renderer whose body is appended unconditionally without expanded state, chevron, command icon, or disclosure interaction','runtime':'blocked_lock_contention_static_only'},
 ]
 (OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
 print(json.dumps({'generated_at':static['generated_at'],'catalog_exact':rust_projection==oracle_projection,'remote_exact':rust_methods==oracle_methods}))
if __name__=='__main__': main()
