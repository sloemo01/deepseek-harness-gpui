#!/usr/bin/env python3
"""Static exact-candidate commands/catalog comparison for fleet52 lane."""
import json, subprocess, hashlib, re
from pathlib import Path
from datetime import datetime, timezone

CANDIDATE='c9ff5b7565c004d124b2c523119c712b01256938'
RUST_REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/commands-catalog-residual')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args,cwd=None): return subprocess.check_output(args,cwd=cwd,text=True)
def blob(path): return run(['git','show',f'{CANDIDATE}:{path}'],cwd=RUST_REPO)
def oracle(path): return (Path(ORACLE_REPO)/path).read_text()
def lines_containing(text, needle):
    return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def excerpt(text, center, before=8, after=14):
    ls=text.splitlines(); a=max(1,center-before); b=min(len(ls),center+after)
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(a,b+1))

expected_file=json.loads((ART/'oracle-catalog.expected.json').read_text())

def derive_oracle_registration(path):
    text=oracle(path)
    m=re.search(r"definitionId:\s*brandString<CommandDefinitionId>\('([^']+)'\)", text)
    if not m:
        m=re.search(r"definitionId:\s*'([^']+)'", text)
    if not m: raise ValueError(f'no definitionId in {path}')
    start=m.start()
    end=text.find('handler', start)
    if end < 0: end=start+700
    block=text[start:end+80]
    def one(pattern):
        mm=re.search(pattern, block)
        return mm.group(1) if mm else None
    row={}
    row['definitionId']=m.group(1)
    row['name']=one(r"name:\s*'([^']+)'")
    row['description']=one(r"description:\s*'([^']+)'")
    hint=one(r"hint:\s*'([^']+)'")
    if hint is not None:
        row['input']={'hint':hint}
        if re.search(r"attachments:\s*true", block): row['input']['attachments']=True
    if not row['name'] or not row['description']:
        raise ValueError(f'incomplete registration in {path}: {row}')
    return row

# Mechanically derive the oracle rows from registration literals, then use the
# oracle list implementation's lexical name sort. The checked-in expected file
# is only a readability copy; equality with the derivation is enforced below.
oracle_files_order={
 'compact':'packages/compaction/command-compact/src/index.ts',
 'export':'packages/session-query/session-log-export/src/index.ts',
 'feedback':'packages/feedback/command-feedback/src/index.ts',
 'goal':'packages/goal/command-goal/src/index.ts',
 'permission':'packages/interaction/permission-presets/src/index.ts',
 'plan':'packages/plan/plan-mode/src/index.ts',
}
derived=[derive_oracle_registration(path) for path in oracle_files_order.values()]
derived.sort(key=lambda row: row['name'])
expected=derived
oracle_file_matches_derived=(expected_file==expected)
oracle_files={
 'compact':'packages/compaction/command-compact/src/index.ts',
 'export':'packages/session-query/session-log-export/src/index.ts',
 'feedback':'packages/feedback/command-feedback/src/index.ts',
 'goal':'packages/goal/command-goal/src/index.ts',
 'permission':'packages/interaction/permission-presets/src/index.ts',
 'plan':'packages/plan/plan-mode/src/index.ts',
}
oracle_checks={}
oracle_excerpts=[]
for row in expected:
    name=row['name']; path=oracle_files[name]; text=oracle(path)
    checks={
      'definitionId_literal': row['definitionId'] in text,
      'name_literal': f"name: '{name}'" in text,
      'description_literal': f"description: '{row['description']}'" in text,
    }
    if 'input' in row:
      checks['input_hint_literal']=f"hint: '{row['input']['hint']}'" in text
      if row['input'].get('attachments') is True:
        checks['attachments_true']='attachments: true' in text
      else:
        checks['attachments_true_absent']='attachments: true' not in text
    else:
      # First-party rows without input have no input metadata in their registration block.
      regpos=text.find(f"name: '{name}'")
      block=text[max(0,regpos-250):regpos+500] if regpos>=0 else ''
      checks['no_input_in_registration_neighborhood']='input:' not in block
    defline=lines_containing(text,row['definitionId'])
    nameline=lines_containing(text,f"name: '{name}'")
    descline=lines_containing(text,row['description'])
    oracle_checks[name]={'file':path,'checks':checks,'pass':all(checks.values()),'lines':{
      'definitionId':defline[-1] if defline else None,
      'name':nameline[-1] if nameline else None,
      'description':descline[-1] if descline else None,
      'input_hint':(lines_containing(text,row.get('input',{}).get('hint','')) or [None])[-1] if 'input' in row else None,
      'attachments':(lines_containing(text,'attachments: true') or [None])[-1] if row.get('input',{}).get('attachments') is True else None,
    }}
    if nameline:
      oracle_excerpts.append(f'--- {path} around line {nameline[-1]} ---\n'+excerpt(text,nameline[-1],6,10))

commands_index=oracle('packages/interaction/commands/src/index.ts')
list_lines=lines_containing(commands_index,'List the effective immutable command descriptors')
sort_lines=lines_containing(commands_index,'.sort(')
oracle_excerpts.append('--- packages/interaction/commands/src/index.ts list implementation ---\n'+excerpt(commands_index,list_lines[0] if list_lines else 310,4,18))
oracle_order=[r['name'] for r in expected]
oracle_order_pass=oracle_order==sorted(oracle_order) and oracle_order==['compact','export','feedback','goal','permission','plan']

candidate_files=[
 'rust/apps/web/src/backend.rs',
 'rust/apps/dsh/src/desktop_remote.rs',
 'rust/apps/dsh/src/desktop.rs',
 'rust/crates/interaction/commands/src/units/u007c/runtime.rs',
 'rust/crates/interaction/commands/src/units/u007c/types.rs',
 'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/crates/host/src/rpc.rs',
]
cand={p:blob(p) for p in candidate_files}
backend=cand['rust/apps/web/src/backend.rs']
desktop=cand['rust/apps/dsh/src/desktop_remote.rs']
desktop_main=cand['rust/apps/dsh/src/desktop.rs']
runtime=cand['rust/crates/interaction/commands/src/units/u007c/runtime.rs']
types=cand['rust/crates/interaction/commands/src/units/u007c/types.rs']
factories=cand['rust/crates/boot/app-boot/src/units/u093a/factories.rs']
gpui=cand['rust/apps/dsh-gpui/src/main.rs']
rpc=cand['rust/crates/host/src/rpc.rs']

# Determine whether any production path can populate the exact backend-owned registry.
backend_new_lines=lines_containing(backend,'command_runtime: Arc::new(CommandRuntime::new())')
commands_factory_lines=lines_containing(factories,'runtime: Arc::new(CommandRuntime::new())')
# Search all production-ish Rust source at the exact commit for command_runtime references.
grep_proc=subprocess.run(['git','grep','-n','command_runtime',CANDIDATE,'--','rust/apps','rust/crates'],cwd=RUST_REPO,text=True,capture_output=True)
command_runtime_refs=grep_proc.stdout
registration_refs=''
for pattern in ['install_command_runtime','set_command_runtime','command_runtime().register','command_runtime.register']:
    hit=subprocess.run(['git','grep','-n','-F',pattern,CANDIDATE,'--','rust/apps','rust/crates'],cwd=RUST_REPO,text=True,capture_output=True).stdout
    registration_refs += hit

rust_checks={
 'backend_commands_list_registered': 'register_unary(&mut dispatcher, "commands", "list"' in backend,
 'backend_reads_live_registry': 'backend.command_runtime().list(Some(&scope))' in backend,
 'backend_registry_constructed_empty_private': bool(backend_new_lines),
 'commands_factory_constructs_separate_registry': bool(commands_factory_lines),
 'no_backend_command_runtime_registration_or_injection_found': registration_refs.strip()=='',
 'desktop_registers_dispatcher_inventory': 'for endpoint in dispatcher_unary_endpoints' in desktop and 'register(router, &endpoint, target)?' in desktop,
 'desktop_commands_list_route_regression_test_exists': 'desktop_remote_commands_list_serves_the_session_command_catalog' in desktop,
 'desktop_main_never_extracts_commands_service': 'get::<CommandRuntime>' not in desktop_main and '.get::<CommandRuntime' not in desktop_main,
 'runtime_sorts_by_name': 'descriptors.sort_by(|left, right| left.name.cmp(&right.name))' in runtime,
 'wire_camelcase_descriptor': '#[serde(rename_all = "camelCase")]' in types and 'pub struct CommandDescriptor' in types,
 'wire_omits_absent_optional_fields': types.count('skip_serializing_if = "Option::is_none"') >= 3,
 'gpui_calls_commands_list': '"commands/list"' in gpui,
 'router_404_for_missing_endpoint': 'StatusCode::NOT_FOUND' in rpc or 'NOT_FOUND' in rpc,
}
# Critical semantic implication: exact six cannot be present in the registry backend reads.
rust_checks['exact_six_can_reach_backend_registry_statically']=not (
 rust_checks['backend_registry_constructed_empty_private'] and rust_checks['no_backend_command_runtime_registration_or_injection_found']
)

refs={
 'oracle_list_sort':{'file':'packages/interaction/commands/src/index.ts','lines':{'list_doc':list_lines[0] if list_lines else None,'sort':sort_lines[-1] if sort_lines else None}},
 'backend_dispatcher':{'file':'rust/apps/web/src/backend.rs','lines':{'register_commands_list':(lines_containing(backend,'register_unary(&mut dispatcher, "commands", "list"') or [None])[0],'live_registry_read':(lines_containing(backend,'backend.command_runtime().list(Some(&scope))') or [None])[0],'empty_registry_construction':backend_new_lines[0] if backend_new_lines else None}},
 'commands_factory':{'file':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','lines':{'separate_registry_construction':commands_factory_lines[0] if commands_factory_lines else None}},
 'runtime_sort':{'file':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','lines':{'sort_by_name':(lines_containing(runtime,'descriptors.sort_by') or [None])[0]}},
 'wire_shape':{'file':'rust/crates/interaction/commands/src/units/u007c/types.rs','lines':{'descriptor_struct':(lines_containing(types,'pub struct CommandDescriptor') or [None])[0]}},
 'desktop_router':{'file':'rust/apps/dsh/src/desktop_remote.rs','lines':{'inventory_loop':(lines_containing(desktop,'for endpoint in dispatcher_unary_endpoints') or [None])[0],'route_register':(lines_containing(desktop,'register(router, &endpoint, target)?') or [None])[0]}},
 'gpui_caller':{'file':'rust/apps/dsh-gpui/src/main.rs','lines':{'commands_list_literal':(lines_containing(gpui,'"commands/list"') or [None])[0]}},
 'desktop_main':{'file':'rust/apps/dsh/src/desktop.rs','lines':{'service_extraction_start':(lines_containing(desktop_main,'let llm_runtime =') or [None])[0],'install_call':(lines_containing(desktop_main,'install_desktop_remote(') or [None])[0]}},
 'router_404':{'file':'rust/crates/host/src/rpc.rs','lines':{'not_found':(lines_containing(rpc,'NOT_FOUND') or [None])[0]}},
}

excerpts=[]
for label,text,needle in [
 ('backend commands/list registration',backend,'register_unary(&mut dispatcher, "commands", "list"'),
 ('backend empty registry construction',backend,'command_runtime: Arc::new(CommandRuntime::new())'),
 ('commands factory separate registry',factories,'runtime: Arc::new(CommandRuntime::new())'),
 ('desktop dispatcher inventory router',desktop,'for endpoint in dispatcher_unary_endpoints'),
 ('runtime name sorting',runtime,'descriptors.sort_by'),
 ('wire descriptor shape',types,'pub struct CommandDescriptor'),
]:
    ls=lines_containing(text,needle)
    if ls:
      excerpts.append(f'--- candidate {label} ---\n'+excerpt(text,ls[0],8,16))
(ART/'oracle-source-excerpts.txt').write_text('\n\n'.join(oracle_excerpts)+'\n')
(ART/'candidate-source-excerpts.txt').write_text('\n\n'.join(excerpts)+'\n')

matrix=[]
def add(check,status): matrix.append({'check':check,'status':'pass' if status else 'fail'})
add('oracle catalog exactly six first-party rows mechanically derived',len(expected)==6 and oracle_file_matches_derived and all(v['pass'] for v in oracle_checks.values()))
add('oracle ordering compact/export/feedback/goal/permission/plan from name sort',oracle_order_pass)
add('candidate runtime sorting implementation name-sorts descriptors',rust_checks['runtime_sorts_by_name'])
add('candidate wire shape omits absent optional metadata and camelCases definitionId',rust_checks['wire_camelcase_descriptor'] and rust_checks['wire_omits_absent_optional_fields'])
add('candidate commands/list endpoint implemented and desktop router registers dispatcher inventory',rust_checks['backend_commands_list_registered'] and rust_checks['desktop_registers_dispatcher_inventory'])
add('candidate commands/list backend registry can receive exact six registrations',rust_checks['exact_six_can_reach_backend_registry_statically'])
add('static catalog prediction matches oracle exact six',rust_checks['exact_six_can_reach_backend_registry_statically'])

result={
 'generated_at':utc(),
 'candidate_commit':CANDIDATE,
 'oracle_repo_head':run(['git','rev-parse','HEAD'],cwd=ORACLE_REPO).strip(),
 'mutable_parent_checkout_head_context_only':run(['git','rev-parse','HEAD'],cwd=RUST_REPO).strip(),
 'oracle_expected_catalog':expected,
 'oracle_file_matches_derived':oracle_file_matches_derived,
 'oracle_expected_order':oracle_order,
 'oracle_order_rule':'name-sorted descriptors after scoped shadowing',
 'oracle_checks':oracle_checks,
 'rust_references':refs,
 'rust_checks':rust_checks,
 'command_runtime_grep_exact_candidate':command_runtime_refs,
 'registration_or_injection_grep_exact_candidate':registration_refs,
 'source_blob_sha256':{p:sha(s) for p,s in cand.items()},
 'static_pass_fail_matrix':matrix,
 'static_status':'pass' if all(row['status']=='pass' for row in matrix) else 'fail',
 'static_defects':[] if rust_checks['exact_six_can_reach_backend_registry_statically'] else [{
   'id':'commands-catalog-empty-backend-registry',
   'severity':'blocker',
   'summary':'commands/list reads a BrowserBackend-private CommandRuntime constructed empty; the Cordis CommandsFactory owns a separate CommandRuntime and exact-candidate grep finds no injection or registration path into the backend registry.',
   'predicted_runtime_value':[],
   'classification':'residual-or-new-at-c9ff5b75; fleet45/fleet48 exact-catalog wiring evidence is stale because rust/apps/web/src/command_handlers.rs no longer exists at c9ff5b75'
 }]
}
(ART/'static-analysis.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
print(json.dumps({'status':result['static_status'],'defects':len(result['static_defects']),'matrix':matrix},indent=2))
