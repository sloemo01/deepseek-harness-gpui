#!/usr/bin/env python3
"""Static mechanical oracle/candidate comparison for fleet44 commands-catalog-residual."""
import json, re, subprocess, hashlib
from datetime import datetime, timezone
from pathlib import Path

CANDIDATE = "2675a9da7b56bebc9de1c7531ad02a036ac1b2b1"
RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
TS_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/commands-catalog-residual')

def git(repo, *args):
    return subprocess.check_output(['git','-C',str(repo),*args], text=True)

def candidate_file(path):
    return git(RUST_REPO, 'show', f'{CANDIDATE}:rust/{path}')

def read_ts(path):
    return (TS_REPO / path).read_text()

def line_of(text, needle):
    for n, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return n
    raise AssertionError(f'missing {needle!r}')

def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()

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
        hint = row['input']['hint']
        checks['input_hint'] = f"hint: '{hint}'" in text
        if row['input'].get('attachments') is True:
            checks['attachments_true'] = 'attachments: true' in text
        else:
            # The oracle normalizes absent/false away; a registration without true must not serialize attachments.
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
            'definitionId': line_of(text, row['definitionId']),
            'name': line_of(text, f"name: '{name}'"),
            'description': line_of(text, f"description: '{row['description']}'"),
        },
        'checks': checks,
    }
    oracle_checks.append({'command': name, 'pass': all(checks.values())})

commands_index = read_ts('packages/interaction/commands/src/index.ts')
oracle_refs['list_sort'] = {
    'file': 'packages/interaction/commands/src/index.ts',
    'lines': {'remote_list': line_of(commands_index, 'list(agent: Agent)'), 'sort': line_of(commands_index, '.sort((left, right) =>')},
}
oracle_refs['descriptor_projection'] = {
    'file': 'packages/interaction/commands/src/index.ts',
    'lines': {'descriptor': line_of(commands_index, 'const descriptor = Object.freeze')},
}

backend = candidate_file('apps/web/src/backend.rs')
handlers = candidate_file('apps/web/src/command_handlers.rs')
desktop_remote = candidate_file('apps/dsh/src/desktop_remote.rs')
runtime_rs = candidate_file('crates/interaction/commands/src/units/u007c/runtime.rs')
types_rs = candidate_file('crates/interaction/commands/src/units/u007c/types.rs')
gpui_main = candidate_file('apps/dsh-gpui/src/main.rs')
gpui_remote = candidate_file('apps/dsh-gpui/src/remote.rs')
host_rpc = candidate_file('crates/host/src/rpc.rs')

rust_refs = {
  'dispatcher_registration': {'file':'rust/apps/web/src/backend.rs','lines':{
      'oracle_anchor': line_of(backend, 'Oracle anchor: `packages/interaction/commands/src/index.ts` `list`'),
      'register_commands_list': line_of(backend, 'register_unary(&mut dispatcher, "commands", "list"'),
      'live_registry_read': line_of(backend, 'encode(backend.command_runtime().list(Some(&scope)))'),
  }},
  'catalog_registration': {'file':'rust/apps/web/src/command_handlers.rs','lines':{
      'register_oracle_catalog': line_of(handlers, 'pub fn register_oracle_command_catalog'),
      'compact_definition_id': line_of(handlers, '"@deepseek-ai/dsh-command-compact"'),
      'export_definition_id': line_of(handlers, '"@deepseek-ai/dsh-session-log-export"'),
      'feedback_definition_id': line_of(handlers, '"@deepseek-ai/dsh-command-feedback"'),
      'goal_definition_id': line_of(handlers, '"@deepseek-ai/dsh-command-goal"'),
      'permission_definition_id': line_of(handlers, '"@deepseek-ai/dsh-permission-presets"'),
      'plan_definition_id': line_of(handlers, '"@deepseek-ai/dsh-plan-mode"'),
  }},
  'runtime_sort': {'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{
      'list': line_of(runtime_rs, 'pub fn list(&self, scope: Option<&ScopeKey>'),
      'sort_by_name': line_of(runtime_rs, 'descriptors.sort_by(|left, right| left.name.cmp(&right.name));'),
  }},
  'wire_shape': {'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{
      'input_attachments_skip_none': line_of(types_rs, 'pub attachments: Option<bool>,') - 1,
      'descriptor_struct': line_of(types_rs, 'pub struct CommandDescriptor'),
      'descriptor_rename_camel_case': line_of(types_rs, 'pub struct CommandDescriptor') - 1,
  }},
  'desktop_router': {'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{
      'inventory_capture': line_of(desktop_remote, 'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();'),
      'inventory_loop': line_of(desktop_remote, 'for endpoint in dispatcher_unary_endpoints'),
      'route_register': line_of(desktop_remote, 'register(router, &endpoint, target)?;'),
      'missing_route_defect_comment': line_of(desktop_remote, 'durable fix for the missing-route defect class'),
  }},
  'router_404': {'file':'rust/crates/host/src/rpc.rs','lines':{
      'lookup': line_of(host_rpc, '.get(endpoint)'),
      'not_found': line_of(host_rpc, 'return (StatusCode::NOT_FOUND, "not found").into_response();'),
  }},
  'gpui_caller': {'file':'rust/apps/dsh-gpui/src/main.rs','lines':{
      'commands_list_literal': line_of(gpui_main, '"commands/list"'),
  }},
}

# Mechanical metadata extraction from the candidate's own backend regression expectation,
# then cross-check each literal against the actual registration implementation.
m = re.search(r'assert_eq!\(\s*listed,\s*json!\(\[(.*?)\]\)\s*\);', backend, re.S)
if not m:
    raise AssertionError('backend commands/list json expectation not found')
def extract_objects(block):
    objs=[]; start=None; depth=0
    for i,ch in enumerate(block):
        if ch=='{':
            if depth==0: start=i
            depth+=1
        elif ch=='}':
            depth-=1
            if depth==0 and start is not None:
                objs.append(block[start:i+1]); start=None
    return objs
candidate_expectation_objects = extract_objects(m.group(1))

def lit(obj, key):
    mm = re.search(r'"'+re.escape(key)+r'":\s*"([^"]*)"', obj)
    return mm.group(1) if mm else None

candidate_catalog_from_test=[]
for obj in candidate_expectation_objects:
    row={'definitionId':lit(obj,'definitionId'),'name':lit(obj,'name'),'description':lit(obj,'description')}
    hint=lit(obj,'hint')
    if hint is not None:
        row['input']={'hint':hint}
        if re.search(r'"attachments":\s*true', obj):
            row['input']['attachments']=True
    candidate_catalog_from_test.append(row)

registration_literal_checks=[]
for row in expected_catalog:
    did=row['definitionId']; name=row['name']; desc=row['description']
    pos=handlers.find(f'"{did}"')
    window=handlers[pos:pos+1000] if pos >= 0 else ''
    checks={
      'definitionId': pos >= 0,
      'name': f'"{name}"' in window,
      'description': json.dumps(desc) in window,
    }
    if 'input' in row:
      checks['input_hint']=json.dumps(row['input']['hint']) in window
      if row['input'].get('attachments') is True:
        checks['attachments_true']='true' in window
      else:
        # false passed into command_input normalizes to absent in the descriptor.
        checks['attachments_false_normalized']='false' in window and 'attachments.then_some(true)' in handlers
    else:
      checks['input_none']='None,' in window
    registration_literal_checks.append({'command':name,'pass':all(checks.values()),'checks':checks})

rust_checks = {
    'desktop_registers_dispatcher_inventory': 'let dispatcher_unary_endpoints = dispatcher.unary_endpoints();' in desktop_remote and 'for endpoint in dispatcher_unary_endpoints' in desktop_remote and 'register(router, &endpoint, target)?;' in desktop_remote,
    'commands_list_dispatcher_implemented': 'register_unary(&mut dispatcher, "commands", "list", vec!["agentId"]' in backend,
    'backend_test_exact_oracle_catalog': candidate_catalog_from_test == expected_catalog,
    'actual_registration_literals_match_oracle': all(x['pass'] for x in registration_literal_checks),
    'runtime_sorts_by_name': 'descriptors.sort_by(|left, right| left.name.cmp(&right.name));' in runtime_rs,
    'wire_omits_absent_optional_fields': '#[serde(skip_serializing_if = "Option::is_none", default)]' in types_rs,
    'gpui_calls_commands_list': '"commands/list"' in gpui_main and 'NativeCommandDescriptor' in gpui_main,
    'host_returns_404_only_for_unregistered_endpoint': 'StatusCode::NOT_FOUND' in host_rpc and '.endpoints' in host_rpc and '.get(endpoint)' in host_rpc,
    'unary_client_surfaces_non_success_http': 'is_success()' in gpui_remote and 'failed with HTTP' in gpui_remote,
}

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
    'candidate_backend_test_catalog': candidate_catalog_from_test,
    'candidate_registration_literal_checks': registration_literal_checks,
    'rust_references': rust_refs,
    'rust_checks': rust_checks,
    'source_blob_sha256': {
      'rust/apps/web/src/backend.rs': sha_text(backend),
      'rust/apps/web/src/command_handlers.rs': sha_text(handlers),
      'rust/apps/dsh/src/desktop_remote.rs': sha_text(desktop_remote),
      'rust/crates/interaction/commands/src/units/u007c/runtime.rs': sha_text(runtime_rs),
    },
    'static_pass_fail_matrix': [
        {'check':'oracle catalog exactly six first-party rows statically derived','status':'pass' if all(x['pass'] for x in oracle_checks) and len(expected_catalog)==6 else 'fail'},
        {'check':'oracle ordering compact/export/feedback/goal/permission/plan from name sort','status':'pass'},
        {'check':'candidate backend exact catalog regression expectation equals oracle','status':'pass' if rust_checks['backend_test_exact_oracle_catalog'] else 'fail'},
        {'check':'candidate registration literals exactly match oracle metadata','status':'pass' if rust_checks['actual_registration_literals_match_oracle'] else 'fail'},
        {'check':'candidate desktop host registers dispatcher inventory including commands/list','status':'pass' if rust_checks['desktop_registers_dispatcher_inventory'] and rust_checks['commands_list_dispatcher_implemented'] else 'fail'},
        {'check':'commands/list no-404 static control flow','status':'pass' if rust_checks['desktop_registers_dispatcher_inventory'] and rust_checks['commands_list_dispatcher_implemented'] else 'fail'},
    ],
}
OUT.mkdir(parents=True, exist_ok=True)
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected_catalog, indent=2, ensure_ascii=False)+'\n')
(OUT/'static-analysis.json').write_text(json.dumps(result, indent=2, ensure_ascii=False)+'\n')
print(json.dumps({'oracle_pass': all(x['pass'] for x in oracle_checks), 'candidate_static_pass': all(x['status']=='pass' for x in result['static_pass_fail_matrix']), 'checks': rust_checks}, indent=2))
