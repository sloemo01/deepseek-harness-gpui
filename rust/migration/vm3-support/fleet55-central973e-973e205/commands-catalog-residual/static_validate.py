#!/usr/bin/env python3
"""Exact-commit static oracle/candidate comparison for fleet55 commands-catalog-residual."""
import json, subprocess, hashlib
from datetime import datetime, timezone
from pathlib import Path

CANDIDATE = "973e20525b92dc7cd03d9f693c4dac30531dc9eb"
RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
TS_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-catalog-residual')

def git(repo, *args):
    return subprocess.check_output(['git','-C',str(repo),*args], text=True)

def candidate_file(path):
    return git(RUST_REPO, 'show', f'{CANDIDATE}:{path}')

def candidate_rust(path):
    return candidate_file('rust/'+path)

def read_ts(path):
    return (TS_REPO / path).read_text()

def line_of(text, needle, occurrence=1):
    seen=0
    for n, line in enumerate(text.splitlines(), 1):
        if needle in line:
            seen += 1
            if seen == occurrence:
                return n
    raise AssertionError(f'missing {needle!r}')

def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()

def sha_text(text):
    return sha_bytes(text.encode())

expected_catalog = [
  {"definitionId":"@deepseek-ai/dsh-command-compact","name":"compact","description":"Compact older conversation history"},
  {"definitionId":"@deepseek-ai/dsh-session-log-export","name":"export","description":"Download this Session log as a ZIP archive"},
  {"definitionId":"@deepseek-ai/dsh-command-feedback","name":"feedback","description":"Record feedback about this session","input":{"hint":"<text>"}},
  {"definitionId":"@deepseek-ai/dsh-command-goal","name":"goal","description":"Set or view the goal for a long-running task","input":{"hint":"[<objective>|clear|edit <objective>|pause|resume]","attachments":True}},
  {"definitionId":"@deepseek-ai/dsh-permission-presets","name":"permission","description":"Switch the permission preset (sandbox mode + approval policy)","input":{"hint":"<preset>"}},
  {"definitionId":"@deepseek-ai/dsh-plan-mode","name":"plan","description":"Enter or leave plan mode","input":{"hint":"[off|message]","attachments":True}},
]
registration_files = {
  'compact': 'packages/compaction/command-compact/src/index.ts',
  'export': 'packages/session-query/session-log-export/src/index.ts',
  'feedback': 'packages/feedback/command-feedback/src/index.ts',
  'goal': 'packages/goal/command-goal/src/index.ts',
  'permission': 'packages/interaction/permission-presets/src/index.ts',
  'plan': 'packages/plan/plan-mode/src/index.ts',
}
oracle_refs={}; oracle_checks=[]
for row in expected_catalog:
    name=row['name']; path=registration_files[name]; text=read_ts(path)
    checks={
      'definitionId': row['definitionId'] in text,
      'name': f"name: '{name}'" in text,
      'description': f"description: '{row['description']}'" in text,
    }
    reg_start=text.find(f"name: '{name}'")
    reg_end=text.find('handler',reg_start)
    segment=text[reg_start:reg_end if reg_end>=0 else len(text)]
    if 'input' in row:
        checks['input_hint']=f"hint: '{row['input']['hint']}'" in segment
        if row['input'].get('attachments') is True:
            checks['attachments_true']='attachments: true' in segment
    else:
        checks['no_input_in_registration']='input:' not in segment
    oracle_refs[name]={'file':path,'lines':{
      'definitionId':line_of(text,row['definitionId']),
      'name':line_of(text,f"name: '{name}'"),
      'description':line_of(text,f"description: '{row['description']}'"),
    },'checks':checks}
    oracle_checks.append({'command':name,'pass':all(checks.values()),'checks':checks})
commands_index=read_ts('packages/interaction/commands/src/index.ts')
oracle_refs['list_sort']={'file':'packages/interaction/commands/src/index.ts','lines':{
  'remote_list':line_of(commands_index,'list(agent: Agent)'),
  'sort':line_of(commands_index,'.sort((left, right) =>'),
}}
oracle_refs['descriptor_projection']={'file':'packages/interaction/commands/src/index.ts','lines':{
  'input_true_only_projection':line_of(commands_index,'rawInput.attachments === true'),
  'descriptor':line_of(commands_index,'const descriptor = Object.freeze'),
}}

# Exact candidate embedded TypeScript payload comparison. These paths are the
# payload sources vendored in the candidate commit, not the mutable checkout.
embedded_paths=list(registration_files.values())+[
  'packages/interaction/commands/src/index.ts',
  'packages/bundle/base/cordis.patch.yml',
  'packages/bundle/web-app/cordis.patch.yml',
]
comparisons=[]
for path in embedded_paths:
    try:
        cb=subprocess.check_output(['git','-C',str(RUST_REPO),'show',f'{CANDIDATE}:{path}'])
        cp=True
    except subprocess.CalledProcessError:
        cb=b''; cp=False
    opath=TS_REPO/path
    ob=opath.read_bytes() if opath.exists() else b''
    comparisons.append({'path':path,'candidate_present':cp,'oracle_present':opath.exists(),'candidate_sha256':sha_bytes(cb) if cp else None,'oracle_sha256':sha_bytes(ob) if opath.exists() else None,'byte_identical':cp and opath.exists() and cb==ob})
(OUT/'candidate-oracle-file-comparison.json').write_text(json.dumps(comparisons,indent=2,ensure_ascii=False)+'\n')

backend=candidate_rust('apps/web/src/backend.rs')
desktop_remote=candidate_rust('apps/dsh/src/desktop_remote.rs')
desktop=candidate_rust('apps/dsh/src/desktop.rs')
runtime_rs=candidate_rust('crates/interaction/commands/src/units/u007c/runtime.rs')
types_rs=candidate_rust('crates/interaction/commands/src/units/u007c/types.rs')
js_mirror=candidate_rust('crates/interaction/commands/src/units/u007c/js_mirror.rs')
factories=candidate_rust('crates/boot/app-boot/src/units/u093a/factories.rs')
inventory=candidate_rust('crates/boot/app-boot/src/units/u093a/inventory.rs')
base_patch=candidate_rust('crates/bundle/base/oracle/cordis.patch.yml')
web_patch=candidate_rust('crates/bundle/web-app/oracle/cordis.patch.yml')
gpui_main=candidate_rust('apps/dsh-gpui/src/main.rs')
host_rpc=candidate_rust('crates/host/src/rpc.rs')

def grep_commit(pattern):
    try:
        return subprocess.check_output(['git','-C',str(RUST_REPO),'grep','-n',pattern,CANDIDATE,'--','rust'],text=True,stderr=subprocess.DEVNULL).splitlines()
    except subprocess.CalledProcessError:
        return []

rust_refs={
 'backend_command_injection':{'file':'rust/apps/web/src/backend.rs','lines':{
   'options_command_runtime_field':line_of(backend,'pub command_runtime: Option<Arc<CommandRuntime>>,'),
   'backend_registry_field':line_of(backend,'command_runtime: Arc<CommandRuntime>,'),
   'selects_injected_or_profile_registry':line_of(backend,'.command_runtime'),
   'fallback_only_after_injection_and_profile':line_of(backend,'.unwrap_or_default(),'),
   'profile_commands_lookup':line_of(backend,'profile.get("commands")'),
 }},
 'backend_endpoint':{'file':'rust/apps/web/src/backend.rs','lines':{
   'oracle_anchor':line_of(backend,'Oracle anchor: `packages/interaction/commands/src/index.ts` `list`'),
   'register_unary':line_of(backend,'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]'),
   'live_registry_read':line_of(backend,'encode(backend.command_runtime().list_with_preset(Some(&scope), preset.as_ref()))'),
 }},
 'desktop_commands_injection':{'file':'rust/apps/dsh/src/desktop.rs','lines':{
   'gets_commands_service':line_of(desktop,'.get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")'),
   'missing_commands_fails_loud':line_of(desktop,'booted desktop profile does not provide commands'),
   'install_call':line_of(desktop,'install_desktop_remote('),
 }},
 'desktop_remote_profile':{'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{
   'profile_commands_field':line_of(desktop_remote,'pub commands: Arc<CommandRuntime>,'),
   'injects_profile_commands':line_of(desktop_remote,'command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),'),
   'inventory_loop':line_of(desktop_remote,'for endpoint in dispatcher_unary_endpoints'),
   'route_register':line_of(desktop_remote,'register(router, &endpoint, target)?;'),
   'missing_route_defect_comment':line_of(desktop_remote,'durable fix for the missing-route defect class'),
   'weak_array_only_test':line_of(desktop_remote,'desktop_remote_commands_list_serves_the_session_command_catalog'),
 }},
 'profile_commands_service':{'file':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','lines':{
   'provides_commands_service':line_of(factories,'ctx.provide("commands", self.runtime.clone())?;'),
   'mirror_bound_to_same_profile_registry':line_of(factories,'CommandRuntimeMirror::new(self.runtime.clone())'),
   'creates_profile_registry':line_of(factories,'runtime: Arc::new(CommandRuntime::new()),'),
 }},
 'js_mirror':{'file':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','lines':{
   'mirror_command':line_of(js_mirror,'fn mirror_command('),
   'registers_into_bound_runtime':line_of(js_mirror,'.register(definition, capture.routing_key.map(ScopeKey::preset))'),
 }},
 'runtime_sort':{'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{
   'constructor_empty':line_of(runtime_rs,'pub fn new() -> Self'),
   'list_with_preset':line_of(runtime_rs,'pub fn list_with_preset('),
   'sort_by_name':line_of(runtime_rs,'descriptors.sort_by(|left, right| left.name.cmp(&right.name));'),
   'effective_view':line_of(runtime_rs,'fn view('),
 }},
 'wire_shape':{'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{
   'input_attachments_skip_none':line_of(types_rs,'pub attachments: Option<bool>,')-1,
   'descriptor_struct':line_of(types_rs,'pub struct CommandDescriptor'),
   'descriptor_rename_camel_case':line_of(types_rs,'pub struct CommandDescriptor')-1,
 }},
 'router_404':{'file':'rust/crates/host/src/rpc.rs','lines':{
   'lookup':line_of(host_rpc,'.get(endpoint)'),
   'not_found':line_of(host_rpc,'return (StatusCode::NOT_FOUND, "not found").into_response();'),
 }},
 'gpui_caller':{'file':'rust/apps/dsh-gpui/src/main.rs','lines':{'commands_list_literal':line_of(gpui_main,'"commands/list"')}},
 'bundle_activation':{'file':'rust/crates/bundle/base/oracle/cordis.patch.yml and rust/crates/bundle/web-app/oracle/cordis.patch.yml','lines':{
   'base_command_feedback':line_of(base_patch,"name: '@deepseek-ai/dsh-command-feedback'"),
   'base_command_goal':line_of(base_patch,"name: '@deepseek-ai/dsh-command-goal'"),
   'base_plan_mode':line_of(base_patch,"name: '@deepseek-ai/dsh-plan-mode'"),
   'base_command_compact':line_of(base_patch,"name: '@deepseek-ai/dsh-command-compact'"),
   'base_permission_presets':line_of(base_patch,"name: '@deepseek-ai/dsh-permission-presets'"),
   'web_session_log_export':line_of(web_patch,"name: '@deepseek-ai/dsh-session-log-export'"),
 }},
 'legacy_admission':{'file':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','lines':{
   'compact':line_of(inventory,'name: "@deepseek-ai/dsh-command-compact"'),
   'feedback':line_of(inventory,'name: "@deepseek-ai/dsh-command-feedback"'),
   'goal':line_of(inventory,'name: "@deepseek-ai/dsh-command-goal"'),
   'permission':line_of(inventory,'name: "@deepseek-ai/dsh-permission-presets"'),
   'plan':line_of(inventory,'name: "@deepseek-ai/dsh-plan-mode"'),
   'export':line_of(inventory,'name: "@deepseek-ai/dsh-session-log-export"'),
 }},
}

checks={
 'oracle_catalog_exactly_six':all(x['pass'] for x in oracle_checks) and len(expected_catalog)==6,
 'oracle_order_is_name_sorted':[r['name'] for r in expected_catalog]==sorted(r['name'] for r in expected_catalog),
 'embedded_oracle_payloads_byte_identical':all(x['byte_identical'] for x in comparisons),
 'candidate_runtime_sorts_by_name':'descriptors.sort_by(|left, right| left.name.cmp(&right.name));' in runtime_rs,
 'candidate_wire_omits_absent_optional_fields':'#[serde(skip_serializing_if = "Option::is_none", default)]' in types_rs,
 'candidate_endpoint_implemented':'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]' in backend,
 'desktop_registers_dispatcher_inventory':'for endpoint in dispatcher_unary_endpoints' in desktop_remote and 'register(router, &endpoint, target)?;' in desktop_remote,
 'host_returns_404_only_for_unregistered_endpoint':'StatusCode::NOT_FOUND' in host_rpc and '.get(endpoint)' in host_rpc,
 'gpui_calls_commands_list':'"commands/list"' in gpui_main and 'NativeCommandDescriptor' in gpui_main,
 'profile_legacy_command_plugins_are_composed':all(x in inventory for x in ['@deepseek-ai/dsh-command-compact','@deepseek-ai/dsh-command-feedback','@deepseek-ai/dsh-command-goal','@deepseek-ai/dsh-permission-presets','@deepseek-ai/dsh-plan-mode','@deepseek-ai/dsh-session-log-export']),
 'js_mirror_registers_into_profile_commands_runtime':'CommandRuntimeMirror::new(self.runtime.clone())' in factories and '.register(definition, capture.routing_key.map(ScopeKey::preset))' in js_mirror,
 'desktop_extracts_commands_service':'.get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")' in desktop,
 'desktop_remote_accepts_commands_input':'pub commands: Arc<CommandRuntime>,' in desktop_remote,
 'desktop_remote_injects_commands_into_backend':'command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),' in desktop_remote,
 'backend_prefers_injected_or_profile_commands':'.command_runtime' in backend and '.or(profile_commands)' in backend and '.unwrap_or_default()' in backend,
 'endpoint_reads_live_injected_registry':'encode(backend.command_runtime().list_with_preset(Some(&scope), preset.as_ref()))' in backend,
}
checks['static_no_404_control_flow']=checks['candidate_endpoint_implemented'] and checks['desktop_registers_dispatcher_inventory'] and checks['host_returns_404_only_for_unregistered_endpoint']
checks['profile_registry_statically_reachable_from_endpoint']=all(checks[k] for k in ['desktop_extracts_commands_service','desktop_remote_accepts_commands_input','desktop_remote_injects_commands_into_backend','backend_prefers_injected_or_profile_commands','endpoint_reads_live_injected_registry','js_mirror_registers_into_profile_commands_runtime'])
checks['fleet54_disconnected_empty_registry_defect_statically_fixed']=checks['profile_registry_statically_reachable_from_endpoint']
# Static reachability does not prove exact runtime membership; runtime comparison owns that.

pass_fail_matrix=[
 {'surface':'oracle catalog metadata','expected':'exact six registrations with oracle input normalization','actual':'all six oracle literals present and ordered compact/export/feedback/goal/permission/plan','status':'pass' if checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'] else 'fail'},
 {'surface':'embedded oracle payloads','expected':'candidate embedded TS payload sources byte-identical to oracle for six plugins, registry, and bundle patches','actual':f"{sum(1 for x in comparisons if x['byte_identical'])}/{len(comparisons)} byte-identical",'status':'pass' if checks['embedded_oracle_payloads_byte_identical'] else 'fail'},
 {'surface':'candidate descriptor sort/wire shape','expected':'name-sorting and camelCase optional-field omission mirror oracle','actual':'CommandRuntime.list_with_preset sorts by name; descriptor/input optional fields skip absent values','status':'pass' if checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'] else 'fail'},
 {'surface':'commands/list no-404 control flow','expected':'dispatcher implements commands/list and desktop router derives routes from dispatcher inventory','actual':'endpoint implemented and inventory-derived route registration present; 404 remains only for unregistered endpoint','status':'pass' if checks['static_no_404_control_flow'] else 'fail'},
 {'surface':'profile command registration seam','expected':'legacy command plugin captures register into the profile commands service runtime','actual':'CommandsPlugin provides one runtime and CommandRuntimeMirror registers captures into that same runtime','status':'pass' if checks['profile_legacy_command_plugins_are_composed'] and checks['js_mirror_registers_into_profile_commands_runtime'] else 'fail'},
 {'surface':'fleet54 disconnected registry seam','expected':'desktop extracts the booted profile commands service and injects it into BrowserBackend; endpoint reads that live registry','actual':'exact candidate has extraction, DesktopProfileRuntime.commands, BrowserBackendOptions.command_runtime injection, and endpoint live read','status':'pass' if checks['fleet54_disconnected_empty_registry_defect_statically_fixed'] else 'fail'},
 {'surface':'commands/list exact six-command catalog','expected':'fresh runtime result.value exactly equals oracle-catalog.expected.json','actual':'deferred to runtime comparison; static reachability alone cannot prove membership/scoping','status':'runtime-owned'},
]

result={
 'lane':'commands-catalog-residual','generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,'central_commit':CANDIDATE,
 'rust_checkout_head_when_inspected':git(RUST_REPO,'rev-parse','HEAD').strip(),
 'oracle_repo_head':git(TS_REPO,'rev-parse','HEAD').strip(),
 'oracle_expected_catalog':expected_catalog,
 'oracle_expected_order':[r['name'] for r in expected_catalog],
 'oracle_order_rule':'name-sorted descriptors after scoped shadowing',
 'oracle_registration_checks':oracle_checks,
 'oracle_references':oracle_refs,
 'rust_references':rust_refs,
 'rust_checks':checks,
 'embedded_file_comparison_path':'candidate-oracle-file-comparison.json',
 'source_blob_sha256':{
  'rust/apps/web/src/backend.rs':sha_text(backend),'rust/apps/dsh/src/desktop.rs':sha_text(desktop),'rust/apps/dsh/src/desktop_remote.rs':sha_text(desktop_remote),'rust/crates/interaction/commands/src/units/u007c/runtime.rs':sha_text(runtime_rs),'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs':sha_text(js_mirror),'rust/crates/boot/app-boot/src/units/u093a/factories.rs':sha_text(factories)},
 'pass_fail_matrix':pass_fail_matrix,
}
OUT.mkdir(parents=True,exist_ok=True)
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected_catalog,indent=2,ensure_ascii=False)+'\n')
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
(OUT/'pass-fail-matrix.static.json').write_text(json.dumps(pass_fail_matrix,indent=2,ensure_ascii=False)+'\n')

def excerpt(path,text,centers,radius=5):
    lines=text.splitlines(); chunks=[]
    for label,line_no in centers:
        a=max(1,line_no-radius); b=min(len(lines),line_no+radius)
        chunks.append(f'--- {path}:{label} around line {line_no} ---')
        chunks.extend(f'{i}: {lines[i-1]}' for i in range(a,b+1))
    return '\n'.join(chunks)
oracle_ex=[]
for row in expected_catalog:
    ref=oracle_refs[row['name']]; oracle_ex.append(excerpt(ref['file'],read_ts(ref['file']),[('registration',ref['lines']['name'])],5))
oracle_ex.append(excerpt('packages/interaction/commands/src/index.ts',commands_index,[('input normalization',oracle_refs['descriptor_projection']['lines']['input_true_only_projection']),('list sorting',oracle_refs['list_sort']['lines']['sort'])],6))
(OUT/'oracle-source-excerpts.txt').write_text('\n\n'.join(oracle_ex)+'\n')
candidate_ex=[
 excerpt('rust/apps/web/src/backend.rs',backend,[('injected/profile command runtime selection',rust_refs['backend_command_injection']['lines']['selects_injected_or_profile_registry']),('endpoint live registry read',rust_refs['backend_endpoint']['lines']['live_registry_read'])],8),
 excerpt('rust/apps/dsh/src/desktop.rs',desktop,[('production composition extracts commands service',rust_refs['desktop_commands_injection']['lines']['gets_commands_service'])],10),
 excerpt('rust/apps/dsh/src/desktop_remote.rs',desktop_remote,[('DesktopProfileRuntime carries commands',rust_refs['desktop_remote_profile']['lines']['profile_commands_field']),('backend injection',rust_refs['desktop_remote_profile']['lines']['injects_profile_commands'])],8),
 excerpt('rust/crates/boot/app-boot/src/units/u093a/factories.rs',factories,[('profile commands service and mirror share runtime',rust_refs['profile_commands_service']['lines']['provides_commands_service'])],10),
 excerpt('rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',js_mirror,[('legacy captures register into bound runtime',rust_refs['js_mirror']['lines']['registers_into_bound_runtime'])],10),
 excerpt('rust/apps/dsh/src/desktop_remote.rs',desktop_remote,[('inventory-derived no-404 route coverage',rust_refs['desktop_remote_profile']['lines']['inventory_loop'])],10),
 excerpt('rust/crates/interaction/commands/src/units/u007c/runtime.rs',runtime_rs,[('name sorting',rust_refs['runtime_sort']['lines']['sort_by_name'])],8),
 excerpt('rust/crates/interaction/commands/src/units/u007c/types.rs',types_rs,[('wire omission',rust_refs['wire_shape']['lines']['input_attachments_skip_none']),('descriptor',rust_refs['wire_shape']['lines']['descriptor_struct'])],8),
]
(OUT/'candidate-source-excerpts.txt').write_text('\n\n'.join(candidate_ex)+'\n')
print(json.dumps({'oracle_pass':checks['oracle_catalog_exactly_six'],'embedded_payloads_pass':checks['embedded_oracle_payloads_byte_identical'],'no404_static_pass':checks['static_no_404_control_flow'],'registry_reachable_static_pass':checks['profile_registry_statically_reachable_from_endpoint'],'checks':checks},indent=2))
