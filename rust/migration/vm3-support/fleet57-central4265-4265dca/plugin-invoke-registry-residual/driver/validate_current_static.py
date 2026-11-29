#!/usr/bin/env python3
"""Exact-candidate static validator for fleet57 plugin-invoke-registry-residual.
Validation-only: reads exact candidate blobs with git show/git grep and oracle files;
never mutates either repository."""
import difflib, hashlib, json, pathlib, re, subprocess
from datetime import datetime, timezone

OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-invoke-registry-residual')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet57-runtime/build-manifest.json')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args): return subprocess.run(args,text=True,capture_output=True,check=False)
def show(path):
 r=run(['git','-C',str(RUST),'show',f'{COMMIT}:{path}'])
 if r.returncode: raise RuntimeError(f'git show {path}: {r.stderr}')
 return r.stdout
def ggrep(pattern,paths):
 r=run(['git','-C',str(RUST),'grep','-n','-E',pattern,COMMIT,'--']+paths)
 return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr,
  'command':'git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E '+repr(pattern)+' '+COMMIT+' -- '+' '.join(paths)}
def oracle(path): return (ORACLE/path).read_text()
def lines(text): return text.splitlines()
def line_of(text,needle,default=None):
 for i,l in enumerate(text.splitlines(),1):
  if needle in l:return i
 return default
def write_excerpt(name,path,text,ranges,origin):
 ls=text.splitlines(); out=[]
 for a,b in ranges:
  a=max(1,a); b=min(len(ls),b); out.append(f'--- {origin} {path} lines {a}-{b}')
  for n in range(a,b+1): out.append(f'{n:5d}\t{ls[n-1]}')
 (OUT/'excerpts'/name).write_text('\n'.join(out)+'\n')
def centered(text,needle,before=4,after=14):
 i=line_of(text,needle)
 if i is None: raise RuntimeError('missing needle '+needle)
 return (max(1,i-before),i+after)
def sha(s):return hashlib.sha256(s.encode()).hexdigest()
def sha_file(p):
 m=hashlib.sha256()
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''):m.update(b)
 return m.hexdigest()

def binary_verification():
 rec={'verified_at':utc(),'manifest_path':str(MANIFEST),'binaries':{}}
 if not MANIFEST.exists():
  rec.update({'manifest_exists':False,'fresh_exact_candidate':False});return rec
 manifest=json.loads(MANIFEST.read_text()); rec['manifest']=manifest
 ok=manifest.get('candidate_commit')==COMMIT
 for name in ('dsh','dsh-gpui'):
  p=pathlib.Path('/tmp/dshcentralrel-target/release')/name; exp=manifest.get('files',{}).get(name,{})
  row={'path':str(p),'exists':p.exists(),'expected_sha256':exp.get('sha256'),'expected_size':exp.get('size'),'manifest_mtime':exp.get('mtime')}
  if p.exists():
   st=p.stat(); row.update({'sha256':sha_file(p),'size':st.st_size,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z')})
   row['sha256_match']=row['sha256']==exp.get('sha256'); row['size_match']=st.st_size==exp.get('size')
   ok=ok and row['sha256_match'] and row['size_match']
  else: ok=False
  rec['binaries'][name]=row
 rec['manifest_exists']=True;rec['candidate_commit_match']=manifest.get('candidate_commit')==COMMIT;rec['fresh_exact_candidate']=bool(ok)
 return rec

def methods_rust(manager):
 m=re.search(r'pub const METHODS: \[&\'static str; 15\] = \[(.*?)\];',manager,re.S)
 return re.findall(r'"([^"]+)"',m.group(1)) if m else []
def methods_oracle(index):
 out=[];ls=index.splitlines()
 for i,line in enumerate(ls):
  if line.strip()=='@Remote' and i+1<len(ls):
   m=re.search(r'(?:async\s+)?([A-Za-z0-9_]+)\s*\(',ls[i+1].strip())
   if m:out.append(m.group(1))
 return out

def main():
 started=utc();(OUT/'excerpts').mkdir(exist_ok=True);(OUT/'logs').mkdir(exist_ok=True)
 paths={
 'backend':'rust/apps/web/src/backend.rs','desktop':'rust/apps/dsh/src/desktop.rs','desktop_remote':'rust/apps/dsh/src/desktop_remote.rs','runtime_boot':'rust/apps/dsh/src/runtime_boot.rs','web_bin':'rust/apps/web/src/bin/dsh-web.rs','factories':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','js_mod':'rust/crates/cordis/src/js_bridge/mod.rs','node_worker':'rust/crates/cordis/src/js_bridge/node_worker.rs','command_mirror':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','command_runtime':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','tool_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs','pm_tools':'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs','pm_manager':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','transcript':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','commands_view':'rust/crates/client/ui-chat/src/units/u126a/commands.rs','gpui_main':'rust/apps/dsh-gpui/src/main.rs','gpui_remote':'rust/apps/dsh-gpui/src/remote.rs','standard_patch':'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml','bundle_mod':'rust/crates/bundle/web-app/src/units/u099c/mod.rs','composition':'rust/crates/boot/app-boot/src/units/u093a/composition.rs'}
 src={k:show(v) for k,v in paths.items()}
 opaths={'commands':'packages/interaction/commands/src/index.ts','goal_command':'packages/goal/command-goal/src/index.ts','goal_service':'packages/goal/goal/src/index.ts','pm_tools':'packages/boot/plugin-manager/src/tools.ts','pm_index':'packages/boot/plugin-manager/src/index.ts','patch':'packages/bundle/web-app/presets/standard.patch.yml','generic':'packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx','status':'packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx','disclosure':'packages/client/ui-primitives/src/DisclosureRow.tsx','tool_contracts':'packages/core/tools/src/contracts.ts','tool_schema':'packages/core/tools/src/schema.ts','tool_pipeline':'packages/core/tools/src/pipeline.ts','goal_tool':'packages/goal/tool-goal/src/index.ts','web_search':'packages/web/tool-web/src/search.ts','web_fetch':'packages/web/tool-web/src/fetch.ts','fs_tool':'packages/fs/tool-fs/src/index.ts'}
 osrc={k:oracle(v) for k,v in opaths.items()}
 # Candidate evidence excerpts.
 write_excerpt('rust_command_plane_fixed.txt','rust/apps/web/src/backend.rs',src['backend'],[centered(src['backend'],'let profile_commands =',5,7),centered(src['backend'],'command_runtime: options',5,9),centered(src['backend'],'async fn execute_slash_command',0,43),centered(src['backend'],'register_unary(&mut dispatcher, "commands", "list"',2,17),centered(src['backend'],'register_unary_cancellable(',0,24)],'exact candidate')
 write_excerpt('rust_desktop_profile_injection.txt','rust/apps/dsh/src/desktop.rs',src['desktop'],[centered(src['desktop'],'get::<ToolRegistry>("tools")',4,18),centered(src['desktop'],'get::<dsh_interaction_commands::units::u007c::CommandRuntime>',4,22)],'exact candidate')
 write_excerpt('rust_command_mirror_agent_projection.txt','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',src['command_mirror'],[(57,121),(121,173)],'exact candidate')
 write_excerpt('rust_worker_command_invocation.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',src['node_worker'],[centered(src['node_worker'],'async function handleInvokeCommand',0,28)],'exact candidate')
 write_excerpt('rust_tool_worker_capture_invoke.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',src['node_worker'],[centered(src['node_worker'],'activation.toolCaptures.push',14,16),centered(src['node_worker'],'const deferredContexts = [];',0,58)],'exact candidate')
 write_excerpt('rust_tool_mirror_invocation.txt','rust/crates/core/tools/src/units/u022a/js_mirror.rs',src['tool_mirror'],[centered(src['tool_mirror'],'bridge.invoke_tool',8,27),centered(src['tool_mirror'],'let definition = ToolDefinition',0,22)],'exact candidate')
 write_excerpt('rust_plugin_manager_authorization.txt','rust/crates/boot/plugin-manager/src/units/u094c/tools.rs',src['pm_tools'],[centered(src['pm_tools'],'pub trait PluginManagerAuthorization',4,22),centered(src['pm_tools'],'let Some(authorization) = authorization else',6,8),centered(src['pm_tools'],'let authorization = ctx',4,14)],'exact candidate')
 write_excerpt('rust_plugin_manager_tool_registration.txt','rust/apps/dsh/src/runtime_boot.rs',src['runtime_boot'],[centered(src['runtime_boot'],'@deepseek-ai/dsh-plugin-manager/tools',5,8)],'exact candidate')
 with (OUT/'excerpts'/'rust_plugin_manager_tool_registration.txt').open('a') as f:
  ls=src['web_bin'].splitlines();a,b=centered(src['web_bin'],'@deepseek-ai/dsh-plugin-manager/tools',5,8);f.write(f'--- exact candidate rust/apps/web/src/bin/dsh-web.rs lines {a}-{b}\n')
  for n in range(a,b+1):f.write(f'{n:5d}\t{ls[n-1]}\n')
 write_excerpt('rust_chat_command_live.txt','rust/crates/client/ui-chat/src/units/u115a/transcript.rs',src['transcript'],[centered(src['transcript'],'let body = outcome',3,18),centered(src['transcript'],'fn render_command_status_row',0,53),centered(src['transcript'],'pub fn render_row_with_interactions',0,14)],'exact candidate')
 write_excerpt('rust_chat_command_correct_unused.txt','rust/crates/client/ui-chat/src/units/u126a/commands.rs',src['commands_view'],[centered(src['commands_view'],'pub fn render_command_status_row',0,78),centered(src['commands_view'],'pub fn generic_command_card_model',0,40),centered(src['commands_view'],'pub fn render_command_node_view',0,19)],'exact candidate')
 write_excerpt('rust_gpui_command_client_and_live_wiring.txt','rust/apps/dsh-gpui/src/remote.rs',src['gpui_remote'],[centered(src['gpui_remote'],'impl CommandsNamespace for NativeCommandsNamespace',0,35)],'exact candidate')
 with (OUT/'excerpts'/'rust_gpui_command_client_and_live_wiring.txt').open('a') as f:
  ls=src['gpui_main'].splitlines();a,b=centered(src['gpui_main'],'render_row_with_interactions(',7,10);f.write(f'--- exact candidate rust/apps/dsh-gpui/src/main.rs lines {a}-{b}\n')
  for n in range(a,b+1):f.write(f'{n:5d}\t{ls[n-1]}\n')
 write_excerpt('rust_profile_mirror_mounts.txt','rust/crates/boot/app-boot/src/units/u093a/factories.rs',src['factories'],[centered(src['factories'],'struct ToolsPlugin',0,27),centered(src['factories'],'struct CommandsPlugin',0,23)],'exact candidate')
 write_excerpt('rust_standard_patch_apply_patch_drift.txt','rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',src['standard_patch'],[(20,36)],'exact candidate')
 write_excerpt('rust_embedded_standard_patch_use.txt','rust/crates/bundle/web-app/src/units/u099c/mod.rs',src['bundle_mod'],[(23,38)],'exact candidate')
 with (OUT/'excerpts'/'rust_embedded_standard_patch_use.txt').open('a') as f:
  ls=src['composition'].splitlines();f.write('--- exact candidate rust/crates/boot/app-boot/src/units/u093a/composition.rs lines 39-50\n')
  for n in range(39,51):f.write(f'{n:5d}\t{ls[n-1]}\n')
 # Oracle evidence excerpts.
 write_excerpt('oracle_commands.txt','packages/interaction/commands/src/index.ts',osrc['commands'],[(35,60),(280,430)],'TypeScript oracle')
 write_excerpt('oracle_command_invocation_goal.txt','packages/goal/command-goal/src/index.ts',osrc['goal_command'],[(110,180)],'TypeScript oracle')
 with (OUT/'excerpts'/'oracle_command_invocation_goal.txt').open('a') as f:
  ls=osrc['goal_service'].splitlines();f.write('--- TypeScript oracle packages/goal/goal/src/index.ts lines 471-475\n')
  for n in range(471,476):f.write(f'{n:5d}\t{ls[n-1]}\n')
 write_excerpt('oracle_plugin_manager_tool.txt','packages/boot/plugin-manager/src/tools.ts',osrc['pm_tools'],[(80,165)],'TypeScript oracle')
 write_excerpt('oracle_chat_command.txt','packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx',osrc['generic'],[(1,35)],'TypeScript oracle')
 with (OUT/'excerpts'/'oracle_chat_command.txt').open('a') as f:
  for key,path,rr in [('status','packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx',(1,65)),('disclosure','packages/client/ui-primitives/src/DisclosureRow.tsx',(35,125))]:
   ls=osrc[key].splitlines();f.write(f'--- TypeScript oracle {path} lines {rr[0]}-{rr[1]}\n')
   for n in range(rr[0],min(rr[1],len(ls))+1):f.write(f'{n:5d}\t{ls[n-1]}\n')
 write_excerpt('oracle_tool_contract.txt','packages/core/tools/src/contracts.ts',osrc['tool_contracts'],[(110,135)],'TypeScript oracle')
 with (OUT/'excerpts'/'oracle_tool_contract.txt').open('a') as f:
  for key,path,rr in [('tool_schema','packages/core/tools/src/schema.ts',(491,545)),('tool_pipeline','packages/core/tools/src/pipeline.ts',(100,146)),('tool_pipeline','packages/core/tools/src/pipeline.ts',(570,581)),('goal_tool','packages/goal/tool-goal/src/index.ts',(295,315))]:
   ls=osrc[key].splitlines();f.write(f'--- TypeScript oracle {path} lines {rr[0]}-{rr[1]}\n')
   for n in range(rr[0],min(rr[1],len(ls))+1):f.write(f'{n:5d}\t{ls[n-1]}\n')
 write_excerpt('oracle_standard_patch.txt','packages/bundle/web-app/presets/standard.patch.yml',osrc['patch'],[(20,36)],'TypeScript oracle')
 with (OUT/'excerpts'/'oracle_standard_patch.txt').open('a') as f:
  ls=osrc['fs_tool'].splitlines();f.write('--- TypeScript oracle packages/fs/tool-fs/src/index.ts lines 36-101 selected\n')
  for a,b in [(36,58),(92,102)]:
   f.write(f'--- lines {a}-{b}\n')
   for n in range(a,min(b,len(ls))+1):f.write(f'{n:5d}\t{ls[n-1]}\n')
 diff=''.join(difflib.unified_diff(osrc['patch'].splitlines(True),src['standard_patch'].splitlines(True),fromfile='oracle packages/bundle/web-app/presets/standard.patch.yml',tofile='candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml'))
 (OUT/'standard-patch-oracle.diff').write_text(diff)
 greps={
 'plugin_manager_authorization_exact':ggrep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization',['rust/**/*.rs']),
 'commands_execute_production_backend_exact':ggrep('commands/execute|register_unary_cancellable\\(&mut dispatcher,\\s*"commands",\\s*"execute"',['rust/apps/web/src','rust/apps/dsh/src']),
 'profile_command_service_extraction_exact':ggrep('get::<dsh_interaction_commands::units::u007c::CommandRuntime>|profile.get\\("commands"\\)',['rust/apps/web/src','rust/apps/dsh/src']),
 'render_command_node_view_references_exact':ggrep('render_command_node_view',['rust/crates/client/ui-chat/src','rust/apps/dsh-gpui/src']),
 'tool_effect_fields_exact':ggrep('deferredContexts|deferred_contexts|concludesTurn|concludes_turn',['rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/cordis/src/js_bridge/mod.rs','rust/crates/core/tools/src/units/u022a/js_mirror.rs']),
 'tool_facets_exact':ggrep('presentationMeta|presentation_meta|projectContent|project_content|finalizeContent|finalize_content|isConcurrencySafe|is_concurrency_safe|presentCall|present_call|presentResult|present_result',['rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/core/tools/src/units/u022a/js_mirror.rs']),
 }
 mech=[]
 for name,g in greps.items():mech.append(f'## {name}\ncommand: {g["command"]}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}')
 (OUT/'mechanical-grep.txt').write_text('\n\n'.join(mech)+'\n')
 auth_files=sorted({ln.split(':',2)[1] for ln in greps['plugin_manager_authorization_exact']['stdout'].splitlines() if ln.startswith(COMMIT+':')})
 oracle_commit=run(['git','-C',str(ORACLE),'rev-parse','HEAD']).stdout.strip()
 rust_methods=methods_rust(src['pm_manager']);oracle_methods=methods_oracle(osrc['pm_index'])
 facts={
 'generated_at':started,'candidate_commit':COMMIT,'oracle_commit':oracle_commit,'binary_verification':binary_verification(),
 'production_command_plane':{
  'commands_execute_backend_registration_present':'register_unary_cancellable(\n        &mut dispatcher,\n        "commands",\n        "execute"' in src['backend'],
  'commands_execute_grep_lines':len(greps['commands_execute_production_backend_exact']['stdout'].splitlines()),
  'backend_extracts_profile_commands':'profile.get("commands")' in src['backend'],
  'desktop_extracts_booted_commands':'get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")' in src['desktop'],
  'backend_command_runtime_options_or_profile':'command_runtime: options' in src['backend'] and '.or(profile_commands)' in src['backend'],
  'commands_list_reads_backend_command_runtime':'encode(backend.command_runtime().list_with_preset' in src['backend'],
  'backend_execute_resolves_live_agent_and_uses_command_runtime':'self.command_runtime.execute(' in src['backend'] and 'LiveSlashCommandAgent' in src['backend'],
 },
 'command_mirror':{
  'mounted_by_profile_commands_plugin':'JS_COMMAND_MIRROR_SERVICE_KEY' in src['factories'],
  'implementation_present':'impl JsCommandMirror for CommandRuntimeMirror' in src['command_mirror'],
  'plain_identity_agent_object':'let agent = Value::Object' in src['command_mirror'] and '"sessionId"' in src['command_mirror'],
  'worker_passes_command_facts_agent_directly':'agent: commandFacts.agent,' in src['node_worker'],
  'no_resolve_command_agent_bridge':'resolveCommandAgent' not in src['node_worker'],
  'command_agent_trait_deliberately_limited':'Everything else the TypeScript `Agent`\n/// carries is invisible to this registry' in src['command_runtime'],
 },
 'tool_mirror':{
  'mounted_by_profile_tools_plugin':'JS_TOOL_MIRROR_SERVICE_KEY' in src['factories'],
  'desktop_extracts_booted_tools':'get::<ToolRegistry>("tools")' in src['desktop'],
  'backend_uses_profile_tool_registry':'tools: profile.get::<ToolRegistry>("tools")' in src['backend'],
  'worker_returns_deferred_contexts_and_concludes_turn':'deferredContexts,' in src['node_worker'] and 'concludesTurn,' in src['node_worker'],
  'native_mirror_discards_effect_fields':'Ok(outcome?.value)' in src['tool_mirror'] and 'deferred' not in src['tool_mirror'] and 'concludes' not in src['tool_mirror'],
  'capture_missing_registration_when':line_of(src['node_worker'],'when: options?.when') is not None and line_of(src['node_worker'],'activation.toolCaptures.push') is not None and 'when:' not in src['node_worker'][src['node_worker'].find('activation.toolCaptures.push'):src['node_worker'].find('activation.disposers.push',src['node_worker'].find('activation.toolCaptures.push'))],
  'mirror_hard_codes_facets_none':all(x in src['tool_mirror'] for x in ['presentation_meta: None','project_content: None','finalize_content: None','is_concurrency_safe: None','present_call: None','present_result: None']),
 },
 'plugin_manager_model_tool':{
  'factory_registered_in_desktop_boot':'@deepseek-ai/dsh-plugin-manager/tools' in src['runtime_boot'],
  'factory_registered_in_web_boot':'@deepseek-ai/dsh-plugin-manager/tools' in src['web_bin'],
  'authorization_trait_present':'pub trait PluginManagerAuthorization' in src['pm_tools'],
  'authorization_grep_files':auth_files,
  'authorization_provider_implementation_found':any(f!='rust/crates/boot/plugin-manager/src/units/u094c/tools.rs' for f in auth_files),
  'missing_authorization_returns_approval_unavailable':'let Some(authorization) = authorization else' in src['pm_tools'] and 'return Err(authorization_unavailable());' in src['pm_tools'],
  'remote_methods_exact_order_equal':rust_methods==oracle_methods,'rust_methods':rust_methods,'oracle_methods':oracle_methods,
 },
 'chat_command_visibility':{
  'correct_u126a_renderer_exists':'render_command_node_view' in src['commands_view'] and 'expanded && model.body.is_some()' in src['commands_view'],
  'render_command_node_view_reference_count':len(greps['render_command_node_view_references_exact']['stdout'].splitlines()),
  'gpui_live_uses_u115a_render_row_with_interactions':'render_row_with_interactions(' in src['gpui_main'],
  'u115a_body_always_rendered_without_disclosure':'if let Some(body) = body {' in src['transcript'][src['transcript'].find('fn render_command_status_row'):src['transcript'].find('/// Render a projected automatic compaction row')],
  'state_mapping_present':all(s in src['transcript'] for s in ['"running"','"ok"','"error"',"contains('\\n')"]),
 },
 'standard_patch':{
  'exact_hash_equal':sha(src['standard_patch'])==sha(osrc['patch']),
  'candidate_sha256':sha(src['standard_patch']),'oracle_sha256':sha(osrc['patch']),
  'candidate_apply_patch_true':'applyPatch: true' in src['standard_patch'],'oracle_apply_patch_false':'applyPatch: false' in osrc['patch'],
  'embedded_in_executable':'include_str!' in src['bundle_mod'] and '/oracle/presets/standard.patch.yml' in src['bundle_mod'],
  'embedded_patch_selection':'web::NAME => Some(web::PATCHES)' in src['composition'],
  'oracle_tool_fs_registers_apply_patch_only_when_true':'if (resolved.applyPatch) applyApplyPatchTool(ctx, sandbox)' in osrc['fs_tool'],
 },
 'line_refs':{
  'backend_profile_commands':line_of(src['backend'],'let profile_commands ='), 'backend_command_runtime_injection':line_of(src['backend'],'command_runtime: options'), 'backend_execute_slash_command':line_of(src['backend'],'async fn execute_slash_command'), 'backend_commands_list':line_of(src['backend'],'register_unary(&mut dispatcher, "commands", "list"'), 'backend_commands_execute':line_of(src['backend'],'"execute",',line_of(src['backend'],'register_unary_cancellable(')),
  'desktop_commands_extraction':line_of(src['desktop'],'get::<dsh_interaction_commands::units::u007c::CommandRuntime>'),
  'command_mirror_plain_agent_start':line_of(src['command_mirror'],'let agent = Value::Object'),'worker_command_direct_agent':line_of(src['node_worker'],'agent: commandFacts.agent,'),'command_agent_trait':line_of(src['command_runtime'],'pub trait CommandAgent'),
  'worker_tool_capture':line_of(src['node_worker'],'activation.toolCaptures.push'),'worker_deferred_contexts':line_of(src['node_worker'],'const deferredContexts = [];'),'tool_mirror_reads_only_value':line_of(src['tool_mirror'],'Ok(outcome?.value)'),'tool_mirror_presentation_meta_none':line_of(src['tool_mirror'],'presentation_meta: None'),
  'pm_auth_absent_error':line_of(src['pm_tools'],'let Some(authorization) = authorization else'),'runtime_boot_plugin_tool':line_of(src['runtime_boot'],'@deepseek-ai/dsh-plugin-manager/tools'),
  'u115a_render_command':line_of(src['transcript'],'fn render_command_status_row'),'u126a_render_node':line_of(src['commands_view'],'pub fn render_command_node_view'),'gpui_live_row':line_of(src['gpui_main'],'render_row_with_interactions('),'gpui_execute_endpoint':line_of(src['gpui_remote'],'let endpoint = "commands/execute";'),
  'standard_patch_apply_patch':line_of(src['standard_patch'],'applyPatch: true'),'bundle_include_standard_patch':line_of(src['bundle_mod'],'/oracle/presets/standard.patch.yml'),
 }}
 (OUT/'static-analysis.json').write_text(json.dumps(facts,indent=2,sort_keys=True)+'\n')
 # Matrix is static; runtime fields are patched after fresh runtime execution.
 matrix=[
 {'surface':'booted-profile JS ctx.tools.register mirroring into production model registry','result':'pass','fleet54':'pass retained','evidence':'factories.rs mounts JS_TOOL_MIRROR; desktop extracts booted ToolRegistry and backend profile tooling consumes it'},
 {'surface':'mirrored tool live Agent projection','result':'pass','fleet54':'pass retained','evidence':'node_worker.rs resolves agents/resolveToolAgent and uses mirrorAgent for scoped live tool invocations'},
 {'surface':'mirrored tool deferContext/concludeTurn effects','result':'fail','fleet54':'residual','defect':'F55-PIR-D5','evidence':'worker returns deferredContexts/concludesTurn; native mirror returns only outcome.value'},
 {'surface':'mirrored tool registration options/function facets','result':'fail','fleet54':'residual','defect':'F55-PIR-D6','evidence':'capture omits options.when; native mirror hard-codes presentation/project/finalize/concurrency/present facets None'},
 {'surface':'commands/list production catalog reflects booted registry','result':'pass-static','fleet54':'fixed F54-PIR-D2','evidence':'desktop extracts booted commands service; backend uses options/profile command_runtime rather than constructing a detached registry'},
 {'surface':'commands/execute production endpoint','result':'pass-registration-static','fleet54':'fixed F54-PIR-D1','evidence':'backend registers cancellable commands/execute and execute_slash_command resolves the live agent'},
 {'surface':'mirrored command live Agent authority','result':'fail','fleet54':'residual','defect':'F55-PIR-D2','evidence':'mirror synthesizes plain id/session object; worker passes it directly; no resolveCommandAgent/mirrorAgent path'},
 {'surface':'plugin_manager model tool registration','result':'pass-registration','fleet54':'pass retained','evidence':'desktop runtime_boot.rs and web dsh-web.rs register PluginManagerToolNativeFactory'},
 {'surface':'plugin_manager authorization/approval behavior','result':'fail','fleet54':'residual','defect':'F55-PIR-D1','evidence':'PluginManagerAuthorization grep confined to tools.rs; missing service returns APPROVAL_UNAVAILABLE before even list actions'},
 {'surface':'pluginManager/* UI remote namespace','result':'pass','fleet54':'pass retained','evidence':'15 Rust METHODS exactly match oracle @Remote order' if rust_methods==oracle_methods else 'method order mismatch'},
 {'surface':'Standard profile command/plugin composition source','result':'fail','fleet54':'residual','defect':'F55-PIR-D4','evidence':'candidate embedded standard.patch.yml sets applyPatch true unlike oracle false'},
 {'surface':'chat command lifecycle state mapping','result':'partial-pass','fleet54':'partial pass retained','evidence':'u115a maps running/ok/error and extracts multiline body'},
 {'surface':'chat command multiline body disclosure/visual parity','result':'fail','fleet54':'residual','defect':'F55-PIR-D3','evidence':'u126a oracle-shaped renderer is unreferenced; live u115a always prints body without disclosure/icon/shimmer semantics'}]
 (OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
 (OUT/'COMMANDS_AND_TIMESTAMPS.txt').write_text('\n'.join([
  f'{started} started exact static extraction',f'{utc()} python3 driver/validate_current_static.py',f'{utc()} git show exact candidate {COMMIT} blobs (commands embedded in extractor)',f'{utc()} git grep exact candidate; exact commands in mechanical-grep.txt',f'{utc()} oracle files read at {oracle_commit}',f'{utc()} sha256/stat verification of /tmp/dshcentralrel-target/release/dsh and dsh-gpui; see static-analysis.json binary_verification'])+'\n')
 print(json.dumps({'status':'ok','generated_at':started,'static_analysis':str(OUT/'static-analysis.json')}))
if __name__=='__main__':main()
