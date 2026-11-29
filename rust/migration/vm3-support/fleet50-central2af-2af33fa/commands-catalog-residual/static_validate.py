#!/usr/bin/env python3
"""Exact-commit static oracle/candidate comparison for fleet50 commands-catalog-residual."""
import json, subprocess, hashlib, re, os
from datetime import datetime, timezone
from pathlib import Path

CANDIDATE = "2af33fae601a4cfcadca2582fa313f4737286564"
FLEET45 = "94dca89161d346718661593dcac0d0b06be36273"
RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
TS_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/commands-catalog-residual')
OUT.mkdir(parents=True, exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git(repo,*args,check=True):
    p=subprocess.run(['git','-C',str(repo),*args],text=True,capture_output=True)
    if check and p.returncode: raise RuntimeError(p.stderr)
    return p.stdout

def candidate_file(path, commit=CANDIDATE):
    p=subprocess.run(['git','-C',str(RUST_REPO),'show',f'{commit}:rust/{path}'],text=True,capture_output=True)
    if p.returncode: return None
    return p.stdout

def read_ts(path): return (TS_REPO/path).read_text()
def line_of(text, needle, start=0):
    for n,line in enumerate(text.splitlines(),1):
        if n>start and needle in line: return n
    raise AssertionError(f'missing {needle!r}')
def sha(text): return hashlib.sha256(text.encode()).hexdigest()
def numbered(path,text,centers,radius=4):
    lines=text.splitlines(); out=[]
    for center in centers:
        lo=max(1,center-radius); hi=min(len(lines),center+radius)
        out.append(f'--- {path} lines {lo}-{hi} (center {center}) ---')
        out += [f'{n}: {lines[n-1]}' for n in range(lo,hi+1)]
    return '\n'.join(out)+'\n'

expected_catalog=[
 {"definitionId":"@deepseek-ai/dsh-command-compact","name":"compact","description":"Compact older conversation history"},
 {"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},
 {"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},
 {"definitionId":"@deepseek-ai/dsh-command-goal","name":"goal","description":"Set or view the goal for a long-running task","input":{"hint":"[<objective>|clear|edit <objective>|pause|resume]","attachments":True}},
 {"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}},
 {"definitionId":"@deepseek-ai/dsh-plan-mode","name":"plan","description":"Enter or leave plan mode","input":{"hint":"[off|message]","attachments":True}},
]
registration_files={
 'compact':'packages/compaction/command-compact/src/index.ts',
 'export':'packages/session-query/session-log-export/src/index.ts',
 'feedback':'packages/feedback/command-feedback/src/index.ts',
 'goal':'packages/goal/command-goal/src/index.ts',
 'permission':'packages/interaction/permission-presets/src/index.ts',
 'plan':'packages/plan/plan-mode/src/index.ts',
}
oracle_refs={}; oracle_checks=[]; oracle_excerpts=[]
for row in expected_catalog:
    name=row['name']; path=registration_files[name]; text=read_ts(path)
    checks={
      'definitionId': row['definitionId'] in text,
      'name': f"name: '{name}'" in text,
      'description': f"description: '{row['description']}'" in text,
    }
    reg_start=text.find(f"name: '{name}'"); reg_end=text.find('handler',reg_start)
    reg_window=text[reg_start:reg_end if reg_end>=0 else len(text)]
    if 'input' in row:
      checks['input_hint']=f"hint: '{row['input']['hint']}'" in text
      if row['input'].get('attachments') is True: checks['attachments_true']='attachments: true' in reg_window
      else: checks['attachments_not_true_in_registration']='attachments: true' not in reg_window
    else: checks['no_input_in_registration']='input:' not in reg_window
    lines={'definitionId':line_of(text,row['definitionId']),'name':line_of(text,f"name: '{name}'"),'description':line_of(text,f"description: '{row['description']}'")}
    if 'input' in row: lines['input_hint']=line_of(text,f"hint: '{row['input']['hint']}'")
    oracle_refs[name]={'file':path,'lines':lines,'checks':checks}
    oracle_checks.append({'command':name,'pass':all(checks.values()),'checks':checks})
    oracle_excerpts.append(numbered(path,text,list(lines.values()),3))
commands_index=read_ts('packages/interaction/commands/src/index.ts')
oracle_refs['list_sort']={'file':'packages/interaction/commands/src/index.ts','lines':{'remote_list':line_of(commands_index,'list(agent: Agent)'),'sort':line_of(commands_index,'.sort((left, right) =>')}}
oracle_refs['descriptor_projection']={'file':'packages/interaction/commands/src/index.ts','lines':{'descriptor':line_of(commands_index,'const descriptor = Object.freeze')}}
oracle_excerpts.append(numbered('packages/interaction/commands/src/index.ts',commands_index,[oracle_refs['list_sort']['lines']['remote_list'],oracle_refs['list_sort']['lines']['sort'],oracle_refs['descriptor_projection']['lines']['descriptor']],7))

# Exact candidate blobs, never the mutable parent checkout.
paths={
 'backend':'apps/web/src/backend.rs',
 'runtime':'crates/interaction/commands/src/units/u007c/runtime.rs',
 'types':'crates/interaction/commands/src/units/u007c/types.rs',
 'desktop_remote':'apps/dsh/src/desktop_remote.rs',
 'host_rpc':'crates/host/src/rpc.rs',
 'gpui_main':'apps/dsh-gpui/src/main.rs',
 'gpui_remote':'apps/dsh-gpui/src/remote.rs',
 'factories':'crates/boot/app-boot/src/units/u093a/factories.rs',
 'js_mirror':'crates/interaction/commands/src/units/u007c/js_mirror.rs',
 'compact':'crates/compaction/command-compact/src/units/u037a/mod.rs',
 'goal':'crates/goal/command-goal/src/units/u035b/mod.rs',
 'permission':'crates/interaction/permission-presets/src/units/u006b/types.rs',
 'plan':'crates/plan/plan-mode/src/units/u032b/controller.rs',
}
blobs={k:candidate_file(v) for k,v in paths.items()}
missing=[k for k,v in blobs.items() if v is None]
if missing: raise AssertionError(f'missing candidate blobs {missing}')
backend=blobs['backend']; runtime_rs=blobs['runtime']; types_rs=blobs['types']; desktop=blobs['desktop_remote']; host_rpc=blobs['host_rpc']; gpui_main=blobs['gpui_main']; gpui_remote=blobs['gpui_remote']; factories=blobs['factories']; js_mirror=blobs['js_mirror']

def find_all_source(pattern):
    p=subprocess.run(['git','-C',str(RUST_REPO),'grep','-n',pattern,CANDIDATE,'--','rust'],text=True,capture_output=True)
    return p.stdout.splitlines() if p.returncode==0 else []

runtime_new_lines=find_all_source('CommandRuntime::new()')
production_runtime_new=[x for x in runtime_new_lines if '/tests.rs:' not in x and 'js_mirror.rs:180' not in x and 'js_mirror.rs:314' not in x]
backend_command_runtime_uses=find_all_source('command_runtime()')

refs={
 'backend_registry_field':{'file':'rust/apps/web/src/backend.rs','lines':{
   'canonical_comment':line_of(backend,'Canonical slash-command registry owning the `commands/list` Remote'),
   'construct_empty_runtime':line_of(backend,'command_runtime: Arc::new(CommandRuntime::new()),'),
   'accessor':line_of(backend,'pub fn command_runtime(&self) -> Arc<CommandRuntime>'),
   'endpoint_registration':line_of(backend,'register_unary(&mut dispatcher, "commands", "list"'),
   'endpoint_live_read':line_of(backend,'encode(backend.command_runtime().list(Some(&scope)))'),
 }},
 'command_runtime':{'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{
   'constructor':line_of(runtime_rs,'pub fn new() -> Self'),
   'empty_global_layer':line_of(runtime_rs,'commands: HashMap::new(),'),
   'register':line_of(runtime_rs,'pub fn register('),
   'list':line_of(runtime_rs,'pub fn list(&self, scope: Option<&ScopeKey>'),
   'sort_by_name':line_of(runtime_rs,'descriptors.sort_by(|left, right| left.name.cmp(&right.name));'),
 }},
 'profile_commands_factory':{'file':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','lines':{
   'provide_commands_service':line_of(factories,'ctx.provide("commands", self.runtime.clone())?;'),
   'provide_js_mirror':line_of(factories,'JS_COMMAND_MIRROR_SERVICE_KEY'),
   'factory_construct_second_runtime':line_of(factories,'runtime: Arc::new(CommandRuntime::new()),'),
   'default_factory_registration':line_of(factories,'registry.register_default("@deepseek-ai/dsh-commands", Arc::new(CommandsFactory));'),
 }},
 'js_mirror':{'file':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','lines':{
   'canonical_claim':line_of(js_mirror,'native [`CommandRuntime`]'),
   'runtime_field':line_of(js_mirror,'runtime: Arc<CommandRuntime>,'),
   'mirror_command':line_of(js_mirror,'fn mirror_command('),
   'register_into_mirror_runtime':line_of(js_mirror,'.register(definition, None)'),
 }},
 'desktop_router':{'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{
   'install_signature':line_of(desktop,'pub async fn install_desktop_remote('),
   'plugin_manager_parameter':line_of(desktop,'plugin_manager: Option<Arc<PluginManager>>,'),
   'backend_open':line_of(desktop,'BrowserBackend::open_with_options('),
   'inventory_capture':line_of(desktop,'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();'),
   'inventory_loop':line_of(desktop,'for endpoint in dispatcher_unary_endpoints'),
   'route_register':line_of(desktop,'register(router, &endpoint, target)?;'),
   'missing_route_defect_comment':line_of(desktop,'durable fix for the missing-route defect class'),
   'runtime_regression_test':line_of(desktop,'desktop_remote_commands_list_serves_the_session_command_catalog'),
   'test_only_requires_array':line_of(desktop,'listed["result"]["value"].is_array(),'),
 }},
 'router_404':{'file':'rust/crates/host/src/rpc.rs','lines':{
   'lookup':line_of(host_rpc,'.get(endpoint)'),
   'not_found':line_of(host_rpc,'return (StatusCode::NOT_FOUND, "not found").into_response();'),
 }},
 'wire_shape':{'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{
   'input_attachments_skip_none':line_of(types_rs,'pub attachments: Option<bool>,')-1,
   'descriptor_struct':line_of(types_rs,'pub struct CommandDescriptor'),
   'descriptor_rename_camel_case':line_of(types_rs,'pub struct CommandDescriptor')-1,
 }},
 'gpui_caller':{'file':'rust/apps/dsh-gpui/src/main.rs','lines':{'commands_list_literal':line_of(gpui_main,'"commands/list"')}},
}
# Optional exact metadata constants in partially migrated native units.
native_metadata={}
for key,path,needles in [
 ('compact','rust/crates/compaction/command-compact/src/units/u037a/mod.rs',['"@deepseek-ai/dsh-command-compact"','"compact".to_string()','"Compact older conversation history".to_string()']),
 ('goal','rust/crates/goal/command-goal/src/units/u035b/mod.rs',['@deepseek-ai/dsh-command-goal','COMMAND_NAME: &str = "goal"','COMMAND_DESCRIPTION: &str = "Set or view the goal for a long-running task"','COMMAND_INPUT_HINT: &str = "[<objective>|clear|edit <objective>|pause|resume]"','attachments: true']),
 ('permission','rust/crates/interaction/permission-presets/src/units/u006b/types.rs',['@deepseek-ai/dsh-permission-presets','PERMISSION_COMMAND_NAME: &str = "permission"','Switch the permission preset (sandbox mode + approval policy)','PERMISSION_COMMAND_INPUT_HINT: &str = "<preset>"']),
 ('plan','rust/crates/plan/plan-mode/src/units/u032b/controller.rs',['@deepseek-ai/dsh-plan-mode','PLAN_COMMAND_NAME: &str = "plan"','PLAN_COMMAND_DESCRIPTION: &str = "Enter or leave plan mode"','PLAN_COMMAND_INPUT_HINT: &str = "[off|message]"','attachments: true']),
]:
    text=blobs[ {'compact':'compact','goal':'goal','permission':'permission','plan':'plan'}[key] ]
    native_metadata[key]={'file':path,'present':{needle:(needle in text) for needle in needles}}
# feedback/export units do not carry complete registration metadata at this commit.
feedback_blob=candidate_file('crates/feedback/command-feedback/src/units/u004c/mod.rs') or ''
export_blob=candidate_file('crates/session-query/session-log-export/src/units/u030b/mod.rs') or ''
native_metadata['feedback']={'file':'rust/crates/feedback/command-feedback/src/units/u004c/mod.rs','complete_registration_metadata_present': all(x in feedback_blob for x in ['@deepseek-ai/dsh-command-feedback','Record feedback about this session','<text>'])}
native_metadata['export']={'file':'rust/crates/session-query/session-log-export/src/units/u030b/mod.rs','complete_registration_metadata_present': all(x in export_blob for x in ['@deepseek-ai/dsh-session-log-export','Download this Session log as a ZIP archive'])}

# Control-flow facts. The critical defect is a registry-instance split: exactly two production
# CommandRuntime::new instances exist; the profile mirror registers into the factory instance,
# while commands/list reads the independently constructed BrowserBackend instance. There is no
# production call path registering into backend.command_runtime().
checks={
 'oracle_catalog_exactly_six':len(expected_catalog)==6 and all(x['pass'] for x in oracle_checks),
 'oracle_order_name_sorted':[r['name'] for r in expected_catalog]==sorted(r['name'] for r in expected_catalog),
 'backend_commands_list_registered':'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]' in backend,
 'backend_reads_backend_owned_registry':'encode(backend.command_runtime().list(Some(&scope)))' in backend,
 'backend_constructs_own_empty_registry':'command_runtime: Arc::new(CommandRuntime::new()),' in backend,
 'runtime_constructor_initializes_empty_global_layer':'global: Layer {' in runtime_rs and 'commands: HashMap::new(),' in runtime_rs,
 'runtime_sorts_by_name':'descriptors.sort_by(|left, right| left.name.cmp(&right.name));' in runtime_rs,
 'profile_factory_constructs_separate_registry':'runtime: Arc::new(CommandRuntime::new()),' in factories,
 'profile_commands_mirror_registers_into_factory_runtime':'.register(definition, None)' in js_mirror and 'CommandRuntimeMirror::new(self.runtime.clone())' in factories,
 'exactly_two_production_command_runtime_instances':len(production_runtime_new)==2 and any('apps/web/src/backend.rs:2544' in x for x in production_runtime_new) and any('factories.rs:1013' in x for x in production_runtime_new),
 'no_backend_registry_registration_use':backend_command_runtime_uses==[x for x in backend_command_runtime_uses if 'encode(backend.command_runtime().list' in x],
 'desktop_registers_dispatcher_inventory':'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();' in desktop and 'for endpoint in dispatcher_unary_endpoints' in desktop and 'register(router, &endpoint, target)?;' in desktop,
 'host_404_only_unregistered':'.get(endpoint)' in host_rpc and 'StatusCode::NOT_FOUND' in host_rpc,
 'wire_omits_absent_optional_fields':'#[serde(skip_serializing_if = "Option::is_none", default)]' in types_rs,
 'gpui_calls_commands_list':'"commands/list"' in gpui_main,
 'unary_client_surfaces_non_success_http':'is_success()' in gpui_remote and 'failed with HTTP' in gpui_remote,
 'desktop_regression_test_pins_exact_catalog': 'compact' in desktop[desktop.find('desktop_remote_commands_list_serves_the_session_command_catalog'):] and 'dsh-command-feedback' in desktop[desktop.find('desktop_remote_commands_list_serves_the_session_command_catalog'):],
}
# Expected wire consequence when no registration enters the backend instance.
static_predicted_actual=[]

# Candidate excerpts.
excerpt_specs=[
 ('backend','rust/apps/web/src/backend.rs',[refs['backend_registry_field']['lines'][k] for k in ['canonical_comment','construct_empty_runtime','accessor','endpoint_registration','endpoint_live_read']]),
 ('runtime','rust/crates/interaction/commands/src/units/u007c/runtime.rs',[refs['command_runtime']['lines'][k] for k in ['constructor','empty_global_layer','register','list','sort_by_name']]),
 ('factories','rust/crates/boot/app-boot/src/units/u093a/factories.rs',[refs['profile_commands_factory']['lines'][k] for k in ['provide_commands_service','provide_js_mirror','factory_construct_second_runtime','default_factory_registration']]),
 ('js_mirror','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',[refs['js_mirror']['lines'][k] for k in ['canonical_claim','runtime_field','mirror_command','register_into_mirror_runtime']]),
 ('desktop_remote','rust/apps/dsh/src/desktop_remote.rs',[refs['desktop_router']['lines'][k] for k in ['install_signature','plugin_manager_parameter','backend_open','inventory_capture','inventory_loop','route_register','runtime_regression_test','test_only_requires_array']]),
 ('host_rpc','rust/crates/host/src/rpc.rs',[refs['router_404']['lines']['lookup'],refs['router_404']['lines']['not_found']]),
 ('types','rust/crates/interaction/commands/src/units/u007c/types.rs',[refs['wire_shape']['lines']['input_attachments_skip_none'],refs['wire_shape']['lines']['descriptor_struct']]),
 ('gpui_main','rust/apps/dsh-gpui/src/main.rs',[refs['gpui_caller']['lines']['commands_list_literal']]),
]
candidate_excerpts=[]
for key,path,centers in excerpt_specs: candidate_excerpts.append(numbered(path,blobs[key],centers,5))

# Fleet45 overlap comparison by blob identity and deleted handwritten catalog file.
compare_files=['apps/web/src/backend.rs','apps/web/src/command_handlers.rs','apps/dsh/src/desktop_remote.rs','crates/interaction/commands/src/units/u007c/runtime.rs','crates/interaction/commands/src/units/u007c/types.rs','crates/host/src/rpc.rs','apps/dsh-gpui/src/main.rs','apps/dsh-gpui/src/remote.rs','crates/boot/app-boot/src/units/u093a/factories.rs','crates/interaction/commands/src/units/u007c/js_mirror.rs']
blobcmp={'candidate':CANDIDATE,'fleet45_candidate':FLEET45,'files':{}}
for f in compare_files:
    cur=candidate_file(f,CANDIDATE); old=candidate_file(f,FLEET45)
    blobcmp['files']['rust/'+f]={
      'current_sha256':sha(cur) if cur is not None else None,
      'fleet45_sha256':sha(old) if old is not None else None,
      'current_exists':cur is not None,'fleet45_exists':old is not None,
      'byte_identical_to_fleet45':cur is not None and old is not None and cur==old,
      'current_lines':len(cur.splitlines()) if cur is not None else 0,
    }

# Write artifacts.
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected_catalog,indent=2,ensure_ascii=False)+'\n')
(OUT/'oracle-source-excerpts.txt').write_text('\n'.join(oracle_excerpts))
(OUT/'candidate-source-excerpts.txt').write_text('\n'.join(candidate_excerpts))
(OUT/'fleet45-relevant-blob-comparison.json').write_text(json.dumps(blobcmp,indent=2,ensure_ascii=False)+'\n')
(OUT/'production-command-runtime-instances.txt').write_text('\n'.join(runtime_new_lines)+'\n')
(OUT/'backend-command-runtime-uses.txt').write_text('\n'.join(backend_command_runtime_uses)+'\n')

matrix=[
 {'surface':'oracle catalog metadata','expected':'six exact first-party rows','actual':'all oracle registration literals found in TypeScript oracle','status':'pass' if checks['oracle_catalog_exactly_six'] else 'fail'},
 {'surface':'oracle ordering','expected':'compact, export, feedback, goal, permission, plan from name sort','actual':'expected array is exactly name-sorted and candidate runtime sorts by name','status':'pass' if checks['oracle_order_name_sorted'] and checks['runtime_sorts_by_name'] else 'fail'},
 {'surface':'commands/list route registration','expected':'desktop Host exposes implemented dispatcher unary endpoints, preventing 404','actual':'dispatcher inventory is captured and every endpoint is registered on router','status':'pass' if checks['desktop_registers_dispatcher_inventory'] and checks['backend_commands_list_registered'] else 'fail'},
 {'surface':'commands/list catalog population','expected':'endpoint reads the same canonical registry receiving first-party command registrations','actual':'endpoint reads BrowserBackend-owned empty CommandRuntime; profile mirror registers into a distinct CommandsFactory-owned CommandRuntime','status':'fail'},
 {'surface':'exact six-command runtime result','expected':'six oracle rows','actual':'statically predicted empty array [] because no production path registers into backend.command_runtime(); fresh runtime confirmation blocked by missing fleet50 manifest','status':'fail'},
 {'surface':'regression coverage','expected':'commands/list regression test pins exact oracle catalog, not merely array type','actual':'desktop_remote test only asserts result.value.is_array(), so the empty-array defect passes coverage','status':'fail'},
 {'surface':'wire optional metadata shape','expected':'absent input/definition/attachments omitted; camelCase descriptor','actual':'types.rs retains skip_serializing_if and camelCase shape','status':'pass' if checks['wire_omits_absent_optional_fields'] else 'fail'},
]

defects=[]
if not (checks['exactly_two_production_command_runtime_instances'] and checks['profile_commands_mirror_registers_into_factory_runtime'] and checks['backend_reads_backend_owned_registry']):
    pass
else:
    defects.append({
      'id':'commands-catalog-registry-split-empty-catalog',
      'classification':'new at candidate relative to fleet45 pass; fleet45 404 defect itself remains fixed statically',
      'severity':'high',
      'summary':'commands/list is routed, but it reads a BrowserBackend-owned CommandRuntime that starts empty and is never the registry receiving mirrored/native command registrations; the production profile CommandsFactory creates a second CommandRuntime for registrations.',
      'expected':'HTTP 200 result.value exactly oracle-catalog.expected.json in order compact/export/feedback/goal/permission/plan',
      'actual_static_prediction':'HTTP 200 result.value == [] (no 404) because the endpoint-read registry has no registrations',
      'reproduction_steps':[
        'Launch the exact-candidate desktop host and create a session.',
        'POST the GPUI unary envelope to /api/commands/list with {"agentId":<sessionId>}.',
        'Observe a successful non-404 response whose value is an empty array rather than the six oracle rows.'
      ],
      'static_proof':{
        'backend_empty_construction':'rust/apps/web/src/backend.rs line '+str(refs['backend_registry_field']['lines']['construct_empty_runtime']),
        'backend_endpoint_read':'rust/apps/web/src/backend.rs line '+str(refs['backend_registry_field']['lines']['endpoint_live_read']),
        'profile_separate_construction':'rust/crates/boot/app-boot/src/units/u093a/factories.rs line '+str(refs['profile_commands_factory']['lines']['factory_construct_second_runtime']),
        'mirror_registration_target':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs line '+str(refs['js_mirror']['lines']['register_into_mirror_runtime']),
        'only_production_instances':'rust/apps/web/src/backend.rs:2544 and rust/crates/boot/app-boot/src/units/u093a/factories.rs:1013',
      },
      'runtime_confirmation':'blocked: /Users/devin/dsh-fleet50-runtime/build-manifest.json absent; no stale binary used',
    })
if not checks['desktop_regression_test_pins_exact_catalog']:
    defects.append({
      'id':'commands-list-regression-test-underpins-empty-array',
      'classification':'new/changed coverage defect accompanying registry split',
      'severity':'medium',
      'summary':'desktop_remote_commands_list_serves_the_session_command_catalog only asserts is_array(), so it passes for the empty catalog and does not pin the exact six-command oracle contract.',
      'expected':'assert decoded value equals the exact oracle catalog array including ordering/metadata/input attachments',
      'actual':'rust/apps/dsh/src/desktop_remote.rs line '+str(refs['desktop_router']['lines']['test_only_requires_array'])+' only requires an array',
      'reproduction_steps':['Inspect the exact candidate test body; no compact/export/feedback/goal/permission/plan rows or equality assertion appear after the test name.'],
    })

analysis={
 'lane':'commands-catalog-residual','generated_at':utc(),'candidate_commit':CANDIDATE,'central_commit':CANDIDATE,
 'rust_checkout_head_when_inspected':git(RUST_REPO,'rev-parse','HEAD').strip(),
 'oracle_repo_head':git(TS_REPO,'rev-parse','HEAD').strip(),
 'oracle_repo_status_porcelain_empty':git(TS_REPO,'status','--porcelain').strip()=='',
 'oracle_expected_catalog':expected_catalog,
 'oracle_expected_order':[r['name'] for r in expected_catalog],
 'oracle_order_rule':'name-sorted descriptors after scoped shadowing',
 'oracle_registration_checks':oracle_checks,'oracle_references':oracle_refs,
 'candidate_references':refs,'candidate_checks':checks,
 'production_command_runtime_new_occurrences':runtime_new_lines,
 'production_command_runtime_new_filtered':production_runtime_new,
 'backend_command_runtime_use_occurrences':backend_command_runtime_uses,
 'native_metadata_observations':native_metadata,
 'static_predicted_commands_list_value':static_predicted_actual,
 'source_blob_sha256':{'rust/'+paths[k]:sha(blobs[k]) for k in paths},
 'fleet45_overlap':{
   'fleet45_lane_result':'pass at 94dca89161d346718661593dcac0d0b06be36273',
   'not_copied':'candidate blobs and control flow mechanically re-read at exact 2af33fae',
   'missing_route_404':'fixed statically: dispatcher inventory route registration remains present',
   'exact_catalog':'regressed/changed: fleet45 handwritten exact catalog file rust/apps/web/src/command_handlers.rs is absent and replacement live-registry composition is split',
   'blob_comparison_artifact':'fleet45-relevant-blob-comparison.json',
 },
 'static_pass_fail_matrix':matrix,
 'defects':defects,
}
(OUT/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False)+'\n')
(OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,ensure_ascii=False)+'\n')
(OUT/'defects.json').write_text(json.dumps(defects,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'oracle_pass':checks['oracle_catalog_exactly_six'],'route_static_pass':checks['desktop_registers_dispatcher_inventory'],'catalog_static_pass':False,'defect_count':len(defects),'checks':checks},indent=2))
