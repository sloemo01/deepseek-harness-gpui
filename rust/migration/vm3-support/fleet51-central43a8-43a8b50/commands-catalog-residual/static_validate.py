#!/usr/bin/env python3
"""Exact-commit static oracle/candidate comparison for fleet51 commands-catalog-residual."""
import json, subprocess, hashlib
from datetime import datetime, timezone
from pathlib import Path

CANDIDATE='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
FLEET50='2af33fae601a4cfcadca2582fa313f4737286564'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
TS=Path('/Users/devin/repos/deepseek-harness')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-catalog-residual')
OUT.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(repo,*args):
 p=subprocess.run(['git','-C',str(repo),*args],text=True,capture_output=True)
 if p.returncode: raise RuntimeError(p.stderr)
 return p.stdout
def blob(path,commit=CANDIDATE):
 p=subprocess.run(['git','-C',str(RUST),'show',f'{commit}:rust/{path}'],text=True,capture_output=True)
 return p.stdout if p.returncode==0 else None
def line_of(text,needle):
 for n,line in enumerate(text.splitlines(),1):
  if needle in line:return n
 raise AssertionError(f'missing {needle!r}')
def sha(text):return hashlib.sha256(text.encode()).hexdigest()
def excerpt(path,text,centers,radius=4):
 lines=text.splitlines();out=[]
 for center in centers:
  lo=max(1,center-radius);hi=min(len(lines),center+radius)
  out.append(f'--- {path} lines {lo}-{hi} ---')
  out.extend(f'{n}: {lines[n-1]}' for n in range(lo,hi+1))
 return '\n'.join(out)+'\n'

expected=[
 {"definitionId":"@deepseek-ai/dsh-command-compact","name":"compact","description":"Compact older conversation history"},
 {"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},
 {"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},
 {"definitionId":"@deepseek-ai/dsh-command-goal","name":"goal","description":"Set or view the goal for a long-running task","input":{"hint":"[<objective>|clear|edit <objective>|pause|resume]","attachments":True}},
 {"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}},
 {"definitionId":"@deepseek-ai/dsh-plan-mode","name":"plan","description":"Enter or leave plan mode","input":{"hint":"[off|message]","attachments":True}},
]
reg_files={
 'compact':'packages/compaction/command-compact/src/index.ts',
 'export':'packages/session-query/session-log-export/src/index.ts',
 'feedback':'packages/feedback/command-feedback/src/index.ts',
 'goal':'packages/goal/command-goal/src/index.ts',
 'permission':'packages/interaction/permission-presets/src/index.ts',
 'plan':'packages/plan/plan-mode/src/index.ts',
}
oracle_refs={};oracle_checks=[];oracle_excerpts=[]
for row in expected:
 name=row['name'];path=reg_files[name];text=(TS/path).read_text()
 reg_start=text.find(f"name: '{name}'");reg_end=text.find('handler',reg_start);window=text[reg_start:reg_end if reg_end>=0 else len(text)]
 checks={
  'definitionId':row['definitionId'] in text,
  'name':f"name: '{name}'" in text,
  'description':f"description: '{row['description']}'" in text,
 }
 lines={'definitionId':line_of(text,row['definitionId']),'name':line_of(text,f"name: '{name}'"),'description':line_of(text,f"description: '{row['description']}'")}
 if 'input' in row:
  checks['input_hint']=f"hint: '{row['input']['hint']}'" in text
  lines['input_hint']=line_of(text,f"hint: '{row['input']['hint']}'")
  if row['input'].get('attachments') is True:checks['attachments_true']='attachments: true' in window
  else:checks['attachments_not_true_in_registration']='attachments: true' not in window
 else:checks['no_input_in_registration']='input:' not in window
 oracle_refs[name]={'file':path,'lines':lines,'checks':checks}
 oracle_checks.append({'command':name,'pass':all(checks.values()),'checks':checks})
 oracle_excerpts.append(excerpt(path,text,list(lines.values()),3))
commands_index=(TS/'packages/interaction/commands/src/index.ts').read_text()
oracle_refs['descriptor_projection']={'file':'packages/interaction/commands/src/index.ts','lines':{'attachments_true_only':line_of(commands_index,"? { attachments: true } : {}"),'descriptor':line_of(commands_index,'const descriptor = Object.freeze'),'list':line_of(commands_index,'list(agent: Agent)'),'sort':line_of(commands_index,'.sort((left, right) =>')}}
oracle_excerpts.append(excerpt('packages/interaction/commands/src/index.ts',commands_index,list(oracle_refs['descriptor_projection']['lines'].values()),7))

paths={
 'backend':'apps/web/src/backend.rs','runtime':'crates/interaction/commands/src/units/u007c/runtime.rs','types':'crates/interaction/commands/src/units/u007c/types.rs','desktop_remote':'apps/dsh/src/desktop_remote.rs','host_rpc':'crates/host/src/rpc.rs','gpui_main':'apps/dsh-gpui/src/main.rs','gpui_remote':'apps/dsh-gpui/src/remote.rs','factories':'crates/boot/app-boot/src/units/u093a/factories.rs','js_mirror':'crates/interaction/commands/src/units/u007c/js_mirror.rs','compact':'crates/compaction/command-compact/src/units/u037a/mod.rs','goal':'crates/goal/command-goal/src/units/u035b/mod.rs','permission':'crates/interaction/permission-presets/src/units/u006b/types.rs','plan':'crates/plan/plan-mode/src/units/u032b/controller.rs','feedback':'crates/feedback/command-feedback/src/units/u004c/mod.rs','export':'crates/session-query/session-log-export/src/units/u030b/mod.rs'}
blobs={k:blob(v) for k,v in paths.items()}
missing=[k for k,v in blobs.items() if v is None]
if missing:raise AssertionError(f'missing exact candidate blobs: {missing}')
backend=blobs['backend'];runtime=blobs['runtime'];types=blobs['types'];desktop=blobs['desktop_remote'];hostrpc=blobs['host_rpc'];gpui=blobs['gpui_main'];remote=blobs['gpui_remote'];factories=blobs['factories'];mirror=blobs['js_mirror']

def grep_candidate(pattern):
 p=subprocess.run(['git','-C',str(RUST),'grep','-n',pattern,CANDIDATE,'--','rust'],text=True,capture_output=True)
 return p.stdout.splitlines() if p.returncode==0 else []
runtime_new=grep_candidate('CommandRuntime::new()')
production_new=[x for x in runtime_new if '/tests.rs:' not in x and 'js_mirror.rs:180' not in x and 'js_mirror.rs:314' not in x]
cmdrt_refs=grep_candidate('command_runtime()')
refs={
 'backend_registry':{'file':'rust/apps/web/src/backend.rs','lines':{
  'canonical_comment':line_of(backend,'Canonical slash-command registry owning the `commands/list` Remote'),
  'construct_empty_runtime':line_of(backend,'command_runtime: Arc::new(CommandRuntime::new()),'),
  'accessor':line_of(backend,'pub fn command_runtime(&self) -> Arc<CommandRuntime>'),
  'endpoint_registration':line_of(backend,'register_unary(&mut dispatcher, "commands", "list"'),
  'endpoint_live_read':line_of(backend,'encode(backend.command_runtime().list(Some(&scope)))')}},
 'command_runtime':{'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{
  'constructor':line_of(runtime,'pub fn new() -> Self'),'register':line_of(runtime,'pub fn register('),'list':line_of(runtime,'pub fn list(&self, scope: Option<&ScopeKey>'),'sort_by_name':line_of(runtime,'descriptors.sort_by(|left, right| left.name.cmp(&right.name));')}},
 'profile_factory':{'file':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','lines':{
  'provide_commands_service':line_of(factories,'ctx.provide("commands", self.runtime.clone())?;'),'provide_js_mirror':line_of(factories,'JS_COMMAND_MIRROR_SERVICE_KEY'),'factory_construct_second_runtime':line_of(factories,'runtime: Arc::new(CommandRuntime::new()),'),'default_factory_registration':line_of(factories,'registry.register_default("@deepseek-ai/dsh-commands", Arc::new(CommandsFactory));')}},
 'js_mirror':{'file':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','lines':{
  'runtime_field':line_of(mirror,'runtime: Arc<CommandRuntime>,'),'mirror_command':line_of(mirror,'fn mirror_command('),'register_into_mirror_runtime':line_of(mirror,'.register(definition, None)')}},
 'desktop_router':{'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{
  'missing_route_defect_comment':line_of(desktop,'durable fix for the missing-route defect class'),'inventory_capture':line_of(desktop,'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();'),'inventory_loop':line_of(desktop,'for endpoint in dispatcher_unary_endpoints'),'route_register':line_of(desktop,'register(router, &endpoint, target)?;'),'runtime_regression_test':line_of(desktop,'desktop_remote_commands_list_serves_the_session_command_catalog'),'test_only_requires_array':line_of(desktop,'listed["result"]["value"].is_array(),')}},
 'router_404':{'file':'rust/crates/host/src/rpc.rs','lines':{'lookup':line_of(hostrpc,'.get(endpoint)'),'not_found':line_of(hostrpc,'return (StatusCode::NOT_FOUND, "not found").into_response();')}},
 'wire_shape':{'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{'input_attachments':line_of(types,'pub attachments: Option<bool>,'),'descriptor_struct':line_of(types,'pub struct CommandDescriptor')}},
 'gpui_caller':{'file':'rust/apps/dsh-gpui/src/main.rs','lines':{'commands_list_literal':line_of(gpui,'"commands/list"')}},
}
checks={
 'oracle_catalog_exactly_six':len(expected)==6 and all(x['pass'] for x in oracle_checks),
 'oracle_order_name_sorted':[r['name'] for r in expected]==sorted(r['name'] for r in expected),
 'backend_commands_list_registered':'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]' in backend,
 'backend_reads_backend_owned_registry':'encode(backend.command_runtime().list(Some(&scope)))' in backend,
 'backend_constructs_own_empty_registry':'command_runtime: Arc::new(CommandRuntime::new()),' in backend,
 'runtime_sorts_by_name':'descriptors.sort_by(|left, right| left.name.cmp(&right.name));' in runtime,
 'profile_factory_constructs_separate_registry':'runtime: Arc::new(CommandRuntime::new()),' in factories,
 'profile_commands_mirror_registers_into_factory_runtime':'.register(definition, None)' in mirror and 'CommandRuntimeMirror::new(self.runtime.clone())' in factories,
 'exactly_two_production_command_runtime_instances':len(production_new)==2 and any('apps/web/src/backend.rs:' in x for x in production_new) and any('factories.rs:' in x for x in production_new),
 'only_command_runtime_accessor_use_is_endpoint_read':all('encode(backend.command_runtime().list' in x for x in cmdrt_refs),
 'desktop_registers_dispatcher_inventory':'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();' in desktop and 'for endpoint in dispatcher_unary_endpoints' in desktop and 'register(router, &endpoint, target)?;' in desktop,
 'host_404_only_unregistered':'.get(endpoint)' in hostrpc and 'StatusCode::NOT_FOUND' in hostrpc,
 'wire_omits_absent_optional_fields':'#[serde(skip_serializing_if = "Option::is_none", default)]' in types,
 'gpui_calls_commands_list':'"commands/list"' in gpui,
 'unary_client_surfaces_non_success_http':'is_success()' in remote and 'failed with HTTP' in remote,
 'desktop_regression_test_pins_exact_catalog':all(x in desktop[desktop.find('desktop_remote_commands_list_serves_the_session_command_catalog'):] for x in ['compact','export','feedback','goal','permission','plan']) and 'assert_eq' in desktop[desktop.find('desktop_remote_commands_list_serves_the_session_command_catalog'):],
}
native={
 'compact':{'file':'rust/'+paths['compact'],'metadata_present':all(x in blobs['compact'] for x in ['@deepseek-ai/dsh-command-compact','compact','Compact older conversation history'])},
 'export':{'file':'rust/'+paths['export'],'metadata_present':all(x in blobs['export'] for x in ['@deepseek-ai/dsh-session-log-export','Download this Session log as a ZIP archive'])},
 'feedback':{'file':'rust/'+paths['feedback'],'metadata_present':all(x in blobs['feedback'] for x in ['@deepseek-ai/dsh-command-feedback','Record feedback about this session','<text>'])},
 'goal':{'file':'rust/'+paths['goal'],'metadata_present':all(x in blobs['goal'] for x in ['@deepseek-ai/dsh-command-goal','goal','Set or view the goal for a long-running task','[<objective>|clear|edit <objective>|pause|resume]','attachments: true'])},
 'permission':{'file':'rust/'+paths['permission'],'metadata_present':all(x in blobs['permission'] for x in ['@deepseek-ai/dsh-permission-presets','permission','Switch the permission preset (sandbox mode + approval policy)','<preset>'])},
 'plan':{'file':'rust/'+paths['plan'],'metadata_present':all(x in blobs['plan'] for x in ['@deepseek-ai/dsh-plan-mode','plan','Enter or leave plan mode','[off|message]','attachments: true'])},
}
# Compare relevant exact blobs with earlier fleet candidates without treating either as authority.
cmp_files=['apps/web/src/backend.rs','apps/dsh/src/desktop_remote.rs','crates/interaction/commands/src/units/u007c/runtime.rs','crates/interaction/commands/src/units/u007c/types.rs','crates/host/src/rpc.rs','apps/dsh-gpui/src/main.rs','apps/dsh-gpui/src/remote.rs','crates/boot/app-boot/src/units/u093a/factories.rs','crates/interaction/commands/src/units/u007c/js_mirror.rs','apps/web/src/command_handlers.rs']
comparison={'candidate':CANDIDATE,'fleet50':FLEET50,'fleet45':FLEET45,'files':{}}
for f in cmp_files:
 cur=blob(f,CANDIDATE);b50=blob(f,FLEET50);b45=blob(f,FLEET45)
 comparison['files']['rust/'+f]={'candidate_exists':cur is not None,'fleet50_exists':b50 is not None,'fleet45_exists':b45 is not None,'sha256_candidate':sha(cur) if cur is not None else None,'sha256_fleet50':sha(b50) if b50 is not None else None,'sha256_fleet45':sha(b45) if b45 is not None else None,'byte_identical_to_fleet50':cur is not None and b50 is not None and cur==b50,'byte_identical_to_fleet45':cur is not None and b45 is not None and cur==b45}
# Excerpts.
cand_ex=[]
for key,path,centers in [
 ('backend','rust/apps/web/src/backend.rs',list(refs['backend_registry']['lines'].values())),
 ('runtime','rust/crates/interaction/commands/src/units/u007c/runtime.rs',list(refs['command_runtime']['lines'].values())),
 ('factories','rust/crates/boot/app-boot/src/units/u093a/factories.rs',list(refs['profile_factory']['lines'].values())),
 ('js_mirror','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',list(refs['js_mirror']['lines'].values())),
 ('desktop_remote','rust/apps/dsh/src/desktop_remote.rs',list(refs['desktop_router']['lines'].values())),
 ('host_rpc','rust/crates/host/src/rpc.rs',list(refs['router_404']['lines'].values())),
 ('types','rust/crates/interaction/commands/src/units/u007c/types.rs',list(refs['wire_shape']['lines'].values())),
 ('gpui_main','rust/apps/dsh-gpui/src/main.rs',[refs['gpui_caller']['lines']['commands_list_literal']])]:
 cand_ex.append(excerpt(path,blobs[key],centers,5))
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected,indent=2,ensure_ascii=False)+'\n')
(OUT/'oracle-source-excerpts.txt').write_text('\n'.join(oracle_excerpts))
(OUT/'candidate-source-excerpts.txt').write_text('\n'.join(cand_ex))
(OUT/'fleet45-fleet50-relevant-blob-comparison.json').write_text(json.dumps(comparison,indent=2)+'\n')
(OUT/'production-command-runtime-instances.txt').write_text('\n'.join(runtime_new)+'\n')
(OUT/'backend-command-runtime-uses.txt').write_text('\n'.join(cmdrt_refs)+'\n')
static_matrix=[
 {'surface':'oracle catalog metadata','expected':'six exact first-party rows','actual':'all literals located in TypeScript oracle registrations' if checks['oracle_catalog_exactly_six'] else 'oracle literal mismatch','status':'pass' if checks['oracle_catalog_exactly_six'] else 'fail'},
 {'surface':'oracle/candidate ordering rule','expected':'name sort compact/export/feedback/goal/permission/plan','actual':'oracle and Rust runtime both sort descriptor names' if checks['oracle_order_name_sorted'] and checks['runtime_sorts_by_name'] else 'sorting rule missing','status':'pass' if checks['oracle_order_name_sorted'] and checks['runtime_sorts_by_name'] else 'fail'},
 {'surface':'commands/list route registration','expected':'implemented unary endpoint registered on desktop Host router, no 404','actual':'dispatcher inventory is registered wholesale' if checks['desktop_registers_dispatcher_inventory'] and checks['backend_commands_list_registered'] else 'route implementation/registration missing','status':'pass' if checks['desktop_registers_dispatcher_inventory'] and checks['backend_commands_list_registered'] else 'fail'},
 {'surface':'commands/list catalog population','expected':'endpoint reads same registry receiving first-party command registrations','actual':'endpoint reads BrowserBackend-owned runtime; profile mirror/native service uses CommandsFactory-owned separate runtime' if checks['exactly_two_production_command_runtime_instances'] and checks['only_command_runtime_accessor_use_is_endpoint_read'] and checks['profile_commands_mirror_registers_into_factory_runtime'] else 'registry wiring unclear','status':'fail' if checks['exactly_two_production_command_runtime_instances'] and checks['only_command_runtime_accessor_use_is_endpoint_read'] and checks['profile_commands_mirror_registers_into_factory_runtime'] else 'fail'},
 {'surface':'regression coverage','expected':'test pins exact six-row catalog','actual':'desktop regression test only asserts array shape' if not checks['desktop_regression_test_pins_exact_catalog'] else 'test pins exact catalog','status':'pass' if checks['desktop_regression_test_pins_exact_catalog'] else 'fail'},
 {'surface':'wire optional metadata shape','expected':'optional input/attachments omitted when absent; camelCase descriptor','actual':'serde optional/camelCase shape retained' if checks['wire_omits_absent_optional_fields'] else 'wire shape mismatch','status':'pass' if checks['wire_omits_absent_optional_fields'] else 'fail'},
]
analysis={'lane':'commands-catalog-residual','generated_at':utc(),'candidate_commit':CANDIDATE,'rust_checkout_head_when_inspected':git(RUST,'rev-parse','HEAD').strip(),'oracle_repo_head':git(TS,'rev-parse','HEAD').strip(),'oracle_repo_status_porcelain_empty':git(TS,'status','--porcelain').strip()=='','oracle_expected_catalog':expected,'oracle_expected_order':[r['name'] for r in expected],'oracle_order_rule':'name-sorted descriptors after scoped shadowing','oracle_registration_checks':oracle_checks,'oracle_references':oracle_refs,'candidate_references':refs,'candidate_checks':checks,'production_command_runtime_new_occurrences':runtime_new,'production_command_runtime_new_filtered':production_new,'backend_command_runtime_use_occurrences':cmdrt_refs,'native_metadata_observations':native,'static_predicted_commands_list_value':[],'source_blob_sha256':{'rust/'+paths[k]:sha(blobs[k]) for k in paths},'fleet_overlap_static':{'fleet45':'fleet45 exact catalog passed; 43a8 mechanically differs because handwritten catalog file rust/apps/web/src/command_handlers.rs is absent and live-registry composition is split. The original 404 route defect remains fixed statically.','fleet50':'fleet50 registry-split/empty-catalog defect remains statically present at 43a8; see byte comparison and fresh runtime evidence.','blob_comparison_artifact':'fleet45-fleet50-relevant-blob-comparison.json'},'static_pass_fail_matrix':static_matrix}
(OUT/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'oracle_pass':checks['oracle_catalog_exactly_six'],'route_static_pass':checks['desktop_registers_dispatcher_inventory'],'registry_split_static_defect':checks['exactly_two_production_command_runtime_instances'] and checks['only_command_runtime_accessor_use_is_endpoint_read'] and checks['profile_commands_mirror_registers_into_factory_runtime'],'regression_test_exact':checks['desktop_regression_test_pins_exact_catalog'],'checks':checks},indent=2))
