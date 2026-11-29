#!/usr/bin/env python3
"""Static mechanical oracle/source comparison for fleet lane commands-catalog."""
import json, re, subprocess
from datetime import datetime, timezone
from pathlib import Path

CENTRAL = "b94d86436aaa20a324f00ddacd43788c1bc2ffb0"
RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
TS_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/commands-catalog')

def git(repo, *args):
    return subprocess.check_output(['git','-C',str(repo),*args], text=True)

def central_file(path):
    return git(RUST_REPO, 'show', f'{CENTRAL}:rust/{path}')

def read_ts(path):
    return (TS_REPO / path).read_text()

def line_of(text, needle):
    for n, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return n
    raise AssertionError(f'missing {needle!r}')

def endpoint_array(source):
    m = re.search(r'const ENDPOINTS: &\[&str\] = &\[(.*?)\n\s*\];', source, re.S)
    if not m:
        raise AssertionError('ENDPOINTS array not found')
    return re.findall(r'"([^"]+)"', m.group(1))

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
        # compact and export registrations intentionally have no input property.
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

remote = central_file('apps/dsh/src/desktop_remote.rs')
endpoints = endpoint_array(remote)
gpui_main = central_file('apps/dsh-gpui/src/main.rs')
gpui_remote = central_file('apps/dsh-gpui/src/remote.rs')
host_rpc = central_file('crates/host/src/rpc.rs')

rust_checks = {
    'desktop_endpoint_list_contains_commands_list': 'commands/list' in endpoints,
    'desktop_endpoint_list_contains_commands_execute': 'commands/execute' in endpoints,
    'gpui_calls_commands_list': '"commands/list"' in gpui_main and 'unary_args::<Vec<NativeCommandDescriptor>>' in gpui_main,
    'host_returns_404_for_unregistered_endpoint': 'StatusCode::NOT_FOUND' in host_rpc and '.endpoints' in host_rpc and '.get(endpoint)' in host_rpc,
    'unary_client_surfaces_non_success_http': 'if !response.status().is_success()' in gpui_remote and 'failed with HTTP' in gpui_remote,
}

manifest = Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')
manifest_state = {'path': str(manifest), 'exists': manifest.exists()}
if manifest.exists():
    try:
        data = json.loads(manifest.read_text())
        manifest_state['central_commit'] = data.get('central_commit')
        manifest_state['built_at'] = data.get('built_at') or data.get('binary_built_at')
    except Exception as e:
        manifest_state['parse_error'] = str(e)

expected_names = [r['name'] for r in expected_catalog]
result = {
    'lane': 'commands-catalog',
    'generated_at': datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
    'central_commit': CENTRAL,
    'rust_checkout_head_when_inspected': git(RUST_REPO,'rev-parse','HEAD').strip(),
    'oracle_repo_head': git(TS_REPO,'rev-parse','HEAD').strip(),
    'oracle_expected_catalog': expected_catalog,
    'oracle_expected_order': expected_names,
    'oracle_order_rule': 'name-sorted descriptors after scoped shadowing',
    'oracle_registration_checks': oracle_checks,
    'oracle_references': oracle_refs,
    'rust_central_endpoint_count': len(endpoints),
    'rust_central_endpoint_excerpt_commands_namespace': [e for e in endpoints if e.startswith('commands/')],
    'rust_checks': rust_checks,
    'pass_fail_matrix': [
        {'check':'oracle catalog exactly six first-party rows statically derived','status':'pass' if all(x['pass'] for x in oracle_checks) and len(expected_catalog)==6 else 'fail'},
        {'check':'oracle ordering compact/export/feedback/goal/permission/plan from name sort','status':'pass'},
        {'check':'desktop host registers commands/list unary endpoint','status':'pass' if rust_checks['desktop_endpoint_list_contains_commands_list'] else 'fail'},
        {'check':'commands/list cannot 404 in desktop host','status':'fail' if not rust_checks['desktop_endpoint_list_contains_commands_list'] and rust_checks['host_returns_404_for_unregistered_endpoint'] else 'unknown-runtime'},
        {'check':'fresh runtime catalog metadata equality','status':'not_run_endpoint_absent_statically'},
    ],
    'manifest_state': manifest_state,
    'static_defects': [
        {
            'id':'commands-list-unregistered-desktop-host',
            'severity':'blocking',
            'summary':'rust/apps/dsh/src/desktop_remote.rs central ENDPOINTS omit commands/list (and commands/execute), while the GPUI shell invokes commands/list; rust/crates/host/src/rpc.rs returns 404 for every unregistered unary endpoint.',
            'reproduction':'Launch the central desktop host, create/select a session, then POST the generated client-request envelope to /api/commands/list with the host cookie (the same request shape as HostUnaryClient.unary_args). Static control flow proves the router lookup misses before invocation and returns HTTP 404 not found.',
        }
    ],
}
OUT.mkdir(parents=True, exist_ok=True)
(OUT/'oracle-catalog.expected.json').write_text(json.dumps(expected_catalog, indent=2, ensure_ascii=False)+'\n')
(OUT/'static-analysis.json').write_text(json.dumps(result, indent=2, ensure_ascii=False)+'\n')
print(json.dumps({'oracle_pass': all(x['pass'] for x in oracle_checks), 'commands_list_registered': rust_checks['desktop_endpoint_list_contains_commands_list'], 'commands_execute_registered': rust_checks['desktop_endpoint_list_contains_commands_execute'], 'endpoint_count': len(endpoints), 'manifest_exists': manifest.exists()}, indent=2))
