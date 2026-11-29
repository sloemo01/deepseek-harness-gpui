#!/usr/bin/env python3
"""Exact-commit static oracle/candidate comparison for fleet54 commands-catalog-residual."""
import json, subprocess, hashlib
from datetime import datetime, timezone
from pathlib import Path

CANDIDATE = "4e9cc5011a648ce53bcf7f3de5bf58f6454b7057"
RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
TS_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/commands-catalog-residual')

def git(repo, *args):
    return subprocess.check_output(['git','-C',str(repo),*args], text=True)

def candidate_file(path):
    return git(RUST_REPO, 'show', f'{CANDIDATE}:rust/{path}')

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

def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()

def grep_paths(pattern):
    try:
        return subprocess.check_output(['git','-C',str(RUST_REPO),'grep','-n',pattern,CANDIDATE,'--','rust'], text=True, stderr=subprocess.DEVNULL).splitlines()
    except subprocess.CalledProcessError:
        return []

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
oracle_refs = {}
oracle_checks = []
for row in expected_catalog:
    name = row['name']
    path = registration_files[name]
    text = read_ts(path)
    checks = {
        'definitionId': row['definitionId'] in text,
        'name': f"name: '{name}'" in text,
        'description': f"description: '{row['description']}'" in text,
    }
    if 'input' in row:
        checks['input_hint'] = f"hint: '{row['input']['hint']}'" in text
        if row['input'].get('attachments') is True:
            checks['attachments_true'] = 'attachments: true' in text
        else:
            reg_start = text.find(f"name: '{name}'")
            reg_end = text.find('handler', reg_start)
            checks['attachments_not_true_in_registration'] = 'attachments: true' not in text[reg_start:reg_end]
    else:
        reg_start = text.find(f"name: '{name}'")
        reg_end = text.find('handler', reg_start)
        checks['no_input_in_registration'] = 'input:' not in text[reg_start:reg_end]
    oracle_refs[name] = {
        'file': path,
        'lines': {
            'definitionId': line_of(text, "brandString<CommandDefinitionId>(" + repr(row['definitionId']).replace(chr(34), chr(39)) + ")") if "brandString<CommandDefinitionId>(" + repr(row['definitionId']).replace(chr(34), chr(39)) + ")" in text else line_of(text, row['definitionId']),
            'name': line_of(text, f"name: '{name}'"),
            'description': line_of(text, f"description: '{row['description']}'"),
        },
        'checks': checks,
    }
    oracle_checks.append({'command': name, 'pass': all(checks.values()), 'checks': checks})

commands_index = read_ts('packages/interaction/commands/src/index.ts')
oracle_refs['list_sort'] = {
    'file': 'packages/interaction/commands/src/index.ts',
    'lines': {'remote_list': line_of(commands_index, 'list(agent: Agent)'), 'sort': line_of(commands_index, '.sort((left, right) =>')},
}
oracle_refs['descriptor_projection'] = {
    'file': 'packages/interaction/commands/src/index.ts',
    'lines': {
        'input_true_only_projection': line_of(commands_index, "rawInput.attachments === true"),
        'descriptor': line_of(commands_index, 'const descriptor = Object.freeze'),
    },
}

backend = candidate_file('apps/web/src/backend.rs')
desktop_remote = candidate_file('apps/dsh/src/desktop_remote.rs')
desktop = candidate_file('apps/dsh/src/desktop.rs')
runtime_rs = candidate_file('crates/interaction/commands/src/units/u007c/runtime.rs')
types_rs = candidate_file('crates/interaction/commands/src/units/u007c/types.rs')
js_mirror = candidate_file('crates/interaction/commands/src/units/u007c/js_mirror.rs')
factories = candidate_file('crates/boot/app-boot/src/units/u093a/factories.rs')
inventory = candidate_file('crates/boot/app-boot/src/units/u093a/inventory.rs')
base_patch = candidate_file('crates/bundle/base/oracle/cordis.patch.yml')
web_patch = candidate_file('crates/bundle/web-app/oracle/cordis.patch.yml')
gpui_main = candidate_file('apps/dsh-gpui/src/main.rs')
gpui_remote = candidate_file('apps/dsh-gpui/src/remote.rs')
host_rpc = candidate_file('crates/host/src/rpc.rs')
ui_surface = candidate_file('crates/client/ui-commands/src/units/u144b/surface.rs')

rust_refs = {
  'backend_endpoint': {'file':'rust/apps/web/src/backend.rs','lines':{
      'oracle_anchor': line_of(backend, 'Oracle anchor: `packages/interaction/commands/src/index.ts` `list`'),
      'register_commands_list': line_of(backend, 'register_unary(&mut dispatcher, "commands", "list"'),
      'live_registry_read': line_of(backend, 'encode(backend.command_runtime().list(Some(&scope)))'),
      'backend_private_empty_registry_constructed': line_of(backend, 'command_runtime: Arc::new(CommandRuntime::new()),'),
      'command_runtime_getter': line_of(backend, 'pub fn command_runtime(&self) -> Arc<CommandRuntime>'),
  }},
  'profile_commands_service': {'file':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','lines':{
      'provides_commands_service': line_of(factories, 'ctx.provide("commands", self.runtime.clone())?;'),
      'creates_profile_registry': line_of(factories, 'runtime: Arc::new(CommandRuntime::new()),'),
      'mirror_bound_to_same_profile_registry': line_of(factories, 'CommandRuntimeMirror::new(self.runtime.clone())'),
  }},
  'js_mirror': {'file':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','lines':{
      'purpose': 1,
      'mirror_command': line_of(js_mirror, 'fn mirror_command('),
      'registers_into_bound_runtime': line_of(js_mirror, '.register(definition, capture.routing_key.map(ScopeKey::preset))'),
  }},
  'desktop_missing_injection': {'file':'rust/apps/dsh/src/desktop.rs','lines':{
      'gets_tools': line_of(desktop, '.get::<ToolRegistry>("tools")'),
      'gets_agents': line_of(desktop, '.get::<dsh_core_agent::LiveAgentRegistry>("agents")'),
      'passes_profile_tools_only': line_of(desktop, 'Some((tools, (*agents).clone())),'),
      'install_call': line_of(desktop, 'install_desktop_remote('),
  }},
  'desktop_router': {'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{
      'inventory_loop': line_of(desktop_remote, 'for endpoint in dispatcher_unary_endpoints'),
      'route_register': line_of(desktop_remote, 'register(router, &endpoint, target)?;'),
      'missing_route_defect_comment': line_of(desktop_remote, 'durable fix for the missing-route defect class'),
      'runtime_test_only_checks_array': line_of(desktop_remote, 'desktop_remote_commands_list_serves_the_session_command_catalog'),
  }},
  'runtime_sort': {'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{
      'constructor_empty': line_of(runtime_rs, 'pub fn new() -> Self'),
      'list': line_of(runtime_rs, 'pub fn list(&self, scope: Option<&ScopeKey>'),
      'sort_by_name': line_of(runtime_rs, 'descriptors.sort_by(|left, right| left.name.cmp(&right.name));'),
  }},
  'wire_shape': {'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{
      'input_attachments_skip_none': line_of(types_rs, 'pub attachments: Option<bool>,') - 1,
      'descriptor_struct': line_of(types_rs, 'pub struct CommandDescriptor'),
      'descriptor_rename_camel_case': line_of(types_rs, 'pub struct CommandDescriptor') - 1,
  }},
  'router_404': {'file':'rust/crates/host/src/rpc.rs','lines':{
      'lookup': line_of(host_rpc, '.get(endpoint)'),
      'not_found': line_of(host_rpc, 'return (StatusCode::NOT_FOUND, "not found").into_response();'),
  }},
  'gpui_caller': {'file':'rust/apps/dsh-gpui/src/main.rs','lines':{
      'commands_list_literal': line_of(gpui_main, '"commands/list"'),
  }},
  'fallback_catalog': {'file':'rust/crates/client/ui-commands/src/units/u144b/surface.rs','lines':{
      'shipped_host_catalog': line_of(ui_surface, 'pub fn shipped_host_catalog()'),
      'compact_row': line_of(ui_surface, 'name: "compact".to_string()'),
      'plan_row': line_of(ui_surface, 'name: "plan".to_string()'),
  }},
  'bundle_activation': {'file':'rust/crates/bundle/base/oracle/cordis.patch.yml and rust/crates/bundle/web-app/oracle/cordis.patch.yml','lines':{
      'base_command_feedback': line_of(base_patch, "name: '@deepseek-ai/dsh-command-feedback'"),
      'base_command_goal': line_of(base_patch, "name: '@deepseek-ai/dsh-command-goal'"),
      'base_plan_mode': line_of(base_patch, "name: '@deepseek-ai/dsh-plan-mode'"),
      'base_command_compact': line_of(base_patch, "name: '@deepseek-ai/dsh-command-compact'"),
      'base_permission_presets': line_of(base_patch, "name: '@deepseek-ai/dsh-permission-presets'"),
      'web_session_log_export': line_of(web_patch, "name: '@deepseek-ai/dsh-session-log-export'"),
  }},
  'legacy_admission': {'file':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','lines':{
      'compact': line_of(inventory, 'name: "@deepseek-ai/dsh-command-compact"'),
      'feedback': line_of(inventory, 'name: "@deepseek-ai/dsh-command-feedback"'),
      'goal': line_of(inventory, 'name: "@deepseek-ai/dsh-command-goal"'),
      'permission': line_of(inventory, 'name: "@deepseek-ai/dsh-permission-presets"'),
      'plan': line_of(inventory, 'name: "@deepseek-ai/dsh-plan-mode"'),
      'export': line_of(inventory, 'name: "@deepseek-ai/dsh-session-log-export"'),
  }},
}

command_runtime_refs_in_backend = [line for line in backend.splitlines() if 'command_runtime' in line or 'CommandRuntime' in line]
command_runtime_getter_calls = grep_paths('command_runtime()')
commands_service_gets_in_desktop = [line for line in desktop.splitlines() if 'commands' in line and '.get<' in line]

checks = {
    'oracle_catalog_exactly_six': all(x['pass'] for x in oracle_checks) and len(expected_catalog)==6,
    'oracle_order_is_name_sorted': [r['name'] for r in expected_catalog] == sorted(r['name'] for r in expected_catalog),
    'candidate_runtime_sorts_by_name': 'descriptors.sort_by(|left, right| left.name.cmp(&right.name));' in runtime_rs,
    'candidate_wire_omits_absent_optional_fields': '#[serde(skip_serializing_if = "Option::is_none", default)]' in types_rs,
    'candidate_endpoint_implemented': 'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]' in backend,
    'desktop_registers_dispatcher_inventory': 'for endpoint in dispatcher_unary_endpoints' in desktop_remote and 'register(router, &endpoint, target)?;' in desktop_remote,
    'host_returns_404_only_for_unregistered_endpoint': 'StatusCode::NOT_FOUND' in host_rpc and '.get(endpoint)' in host_rpc,
    'gpui_calls_commands_list': '"commands/list"' in gpui_main and 'NativeCommandDescriptor' in gpui_main,
    'profile_legacy_command_plugins_are_composed': all(x in inventory for x in ['@deepseek-ai/dsh-command-compact','@deepseek-ai/dsh-command-feedback','@deepseek-ai/dsh-command-goal','@deepseek-ai/dsh-permission-presets','@deepseek-ai/dsh-plan-mode','@deepseek-ai/dsh-session-log-export']),
    'js_mirror_registers_into_profile_commands_runtime': 'CommandRuntimeMirror::new(self.runtime.clone())' in factories and '.register(definition, capture.routing_key.map(ScopeKey::preset))' in js_mirror,
    'backend_constructs_separate_empty_registry': 'command_runtime: Arc::new(CommandRuntime::new()),' in backend and 'commands: HashMap::new(),' in runtime_rs,
    'desktop_does_not_extract_commands_service': len(commands_service_gets_in_desktop) == 0,
    'install_desktop_remote_has_no_commands_input': 'CommandRuntime' not in desktop_remote,
    'profile_tooling_has_no_commands_field': 'pub struct ProfileTooling' in backend and 'commands' not in backend[backend.find('pub struct ProfileTooling'):backend.find('/// Oracle legacy-tooling composition')].lower(),
    'only_backend_command_runtime_call_is_endpoint_read': len(command_runtime_getter_calls) == 1 and 'rust/apps/web/src/backend.rs:' in command_runtime_getter_calls[0] and 'encode(backend.command_runtime().list(Some(&scope)))' in command_runtime_getter_calls[0],
}
checks['candidate_commands_list_reads_disconnected_empty_registry'] = all(checks[k] for k in [
    'backend_constructs_separate_empty_registry',
    'desktop_does_not_extract_commands_service',
    'install_desktop_remote_has_no_commands_input',
    'profile_tooling_has_no_commands_field',
    'only_backend_command_runtime_call_is_endpoint_read',
])
checks['static_no_404_control_flow'] = checks['candidate_endpoint_implemented'] and checks['desktop_registers_dispatcher_inventory'] and checks['host_returns_404_only_for_unregistered_endpoint']
checks['exact_catalog_statically_possible_through_endpoint'] = not checks['candidate_commands_list_reads_disconnected_empty_registry']

pass_fail_matrix = [
  {'surface':'oracle catalog metadata','expected':'exact six registrations with oracle input normalization','actual':'all six oracle literals present and ordered compact/export/feedback/goal/permission/plan','status':'pass' if checks['oracle_catalog_exactly_six'] and checks['oracle_order_is_name_sorted'] else 'fail'},
  {'surface':'candidate descriptor sort/wire shape','expected':'name-sorting and camelCase optional-field omission mirror oracle','actual':'CommandRuntime.list sorts by name; descriptor/input optional fields skip absent values','status':'pass' if checks['candidate_runtime_sorts_by_name'] and checks['candidate_wire_omits_absent_optional_fields'] else 'fail'},
  {'surface':'commands/list no-404 control flow','expected':'dispatcher implements commands/list and desktop router derives routes from dispatcher inventory','actual':'endpoint implemented and inventory-derived route registration present; 404 remains only for unregistered endpoint','status':'pass' if checks['static_no_404_control_flow'] else 'fail'},
  {'surface':'profile command registration seam','expected':'legacy command plugin captures register into the profile commands service runtime','actual':'CommandsPlugin provides one runtime and CommandRuntimeMirror registers captures into that same runtime','status':'pass' if checks['profile_legacy_command_plugins_are_composed'] and checks['js_mirror_registers_into_profile_commands_runtime'] else 'fail'},
  {'surface':'commands/list exact six-command catalog','expected':'endpoint reads the same commands service runtime populated by composed legacy command plugins','actual':'BrowserBackend constructs Arc<CommandRuntime::new()> privately; desktop.rs extracts tools/agents but never commands; install_desktop_remote/ProfileTooling have no commands input; the only command_runtime() call in the tree is the endpoint read, so the endpoint registry is disconnected and remains empty','status':'fail' if checks['candidate_commands_list_reads_disconnected_empty_registry'] else 'pass'},
]

result = {
    'lane': 'commands-catalog-residual',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
    'candidate_commit': CANDIDATE,
    'central_commit': CANDIDATE,
    'rust_checkout_head_when_inspected': git(RUST_REPO,'rev-parse','HEAD').strip(),
    'oracle_repo_head': git(TS_REPO,'rev-parse','HEAD').strip(),
    'oracle_expected_catalog': expected_catalog,
    'oracle_expected_order': [r['name'] for r in expected_catalog],
    'oracle_order_rule': 'name-sorted descriptors after scoped shadowing',
    'oracle_registration_checks': oracle_checks,
    'oracle_references': oracle_refs,
    'rust_references': rust_refs,
    'rust_checks': checks,
    'backend_command_runtime_reference_lines': command_runtime_refs_in_backend,
    'tree_command_runtime_getter_calls': command_runtime_getter_calls,
    'desktop_commands_service_get_lines': commands_service_gets_in_desktop,
    'source_blob_sha256': {
      'rust/apps/web/src/backend.rs': sha_text(backend),
      'rust/apps/dsh/src/desktop.rs': sha_text(desktop),
      'rust/apps/dsh/src/desktop_remote.rs': sha_text(desktop_remote),
      'rust/crates/interaction/commands/src/units/u007c/runtime.rs': sha_text(runtime_rs),
      'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs': sha_text(js_mirror),
      'rust/crates/boot/app-boot/src/units/u093a/factories.rs': sha_text(factories),
    },
    'pass_fail_matrix': pass_fail_matrix,
}
OUT.mkdir(parents=True, exist_ok=True)
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected_catalog, indent=2, ensure_ascii=False)+'\n')
(OUT/'static-analysis.json').write_text(json.dumps(result, indent=2, ensure_ascii=False)+'\n')
# Small exact excerpts for reviewable evidence.
def excerpt(path, text, centers, radius=5):
    lines=text.splitlines(); chunks=[]
    for label,line_no in centers:
        a=max(1,line_no-radius); b=min(len(lines),line_no+radius)
        chunks.append(f'--- {path}:{label} around line {line_no} ---')
        chunks.extend(f'{i}: {lines[i-1]}' for i in range(a,b+1))
    return '\n'.join(chunks)
oracle_ex=[]
for row in expected_catalog:
    ref=oracle_refs[row['name']]; path=ref['file']; text=read_ts(path)
    oracle_ex.append(excerpt(path,text,[('registration',ref['lines']['name'])],5))
oracle_ex.append(excerpt('packages/interaction/commands/src/index.ts',commands_index,[('input normalization',oracle_refs['descriptor_projection']['lines']['input_true_only_projection']),('list sorting',oracle_refs['list_sort']['lines']['sort'])],6))
(OUT/'oracle-source-excerpts.txt').write_text('\n\n'.join(oracle_ex)+'\n')
candidate_ex=[
 excerpt('rust/apps/web/src/backend.rs',backend,[('backend constructs disconnected registry',rust_refs['backend_endpoint']['lines']['backend_private_empty_registry_constructed']),('endpoint reads backend registry',rust_refs['backend_endpoint']['lines']['live_registry_read'])],7),
 excerpt('rust/apps/dsh/src/desktop.rs',desktop,[('production composition omits commands service',rust_refs['desktop_missing_injection']['lines']['passes_profile_tools_only'])],12),
 excerpt('rust/crates/boot/app-boot/src/units/u093a/factories.rs',factories,[('profile commands service and mirror share runtime',rust_refs['profile_commands_service']['lines']['provides_commands_service'])],12),
 excerpt('rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',js_mirror,[('legacy captures register into bound runtime',rust_refs['js_mirror']['lines']['registers_into_bound_runtime'])],10),
 excerpt('rust/apps/dsh/src/desktop_remote.rs',desktop_remote,[('inventory-derived no-404 route coverage',rust_refs['desktop_router']['lines']['inventory_loop'])],10),
 excerpt('rust/crates/interaction/commands/src/units/u007c/runtime.rs',runtime_rs,[('name sorting',rust_refs['runtime_sort']['lines']['sort_by_name'])],8),
 excerpt('rust/crates/interaction/commands/src/units/u007c/types.rs',types_rs,[('wire omission',rust_refs['wire_shape']['lines']['input_attachments_skip_none']),('descriptor',rust_refs['wire_shape']['lines']['descriptor_struct'])],8),
]
(OUT/'candidate-source-excerpts.txt').write_text('\n\n'.join(candidate_ex)+'\n')
print(json.dumps({'oracle_pass': checks['oracle_catalog_exactly_six'], 'no404_static_pass': checks['static_no_404_control_flow'], 'catalog_static_pass': not checks['candidate_commands_list_reads_disconnected_empty_registry'], 'checks': checks}, indent=2))
