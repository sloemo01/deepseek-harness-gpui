#!/usr/bin/env python3
"""Collect static burn-down evidence for the wave-7 backend startup/executor lane."""
import json, re, subprocess
from pathlib import Path

CENTRAL = Path('/Users/devin/dsh-main-115664')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
ARTIFACT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-115664fe/lane-results/backend-startup-executor-burn-down')

def read(path):
    try: return path.read_text()
    except UnicodeDecodeError: return path.read_text(errors='replace')

def lines_containing(path, needle):
    if not path.exists(): return []
    return [{'line': i, 'text': line.strip()} for i, line in enumerate(read(path).splitlines(), 1) if needle in line]

def first_line(path, needle):
    rows = lines_containing(path, needle)
    return rows[0] if rows else None

def exists_evidence(path):
    return {'path': str(path), 'exists': path.exists()}

def grep_refs(root, pattern, glob='*.rs'):
    try:
        out = subprocess.check_output(['rg','-n',pattern,str(root),'--glob',glob], text=True, stderr=subprocess.DEVNULL)
    except subprocess.CalledProcessError as e:
        out = e.output or ''
    rows=[]
    for line in out.splitlines():
        parts=line.split(':',2)
        if len(parts)==3:
            rows.append({'path':parts[0],'line':int(parts[1]),'text':parts[2].strip()})
    return rows

def line(path, n):
    rows=read(path).splitlines()
    return {'path':str(path),'line':n,'text':rows[n-1].strip() if 0 < n <= len(rows) else '<missing>'}

central_commit = subprocess.check_output(['git','-C',str(CENTRAL),'rev-parse','HEAD'], text=True).strip()
oracle_commit = subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'], text=True).strip()

rust = CENTRAL/'rust'
paths = {
 'factories': rust/'crates/boot/app-boot/src/units/u093a/factories.rs',
 'inventory': rust/'crates/boot/app-boot/src/units/u093a/inventory.rs',
 'required': rust/'crates/boot/app-boot/src/units/u093a/boot.rs',
 'runtime_boot': rust/'apps/dsh/src/runtime_boot.rs',
 'desktop_remote': rust/'apps/dsh/src/desktop_remote.rs',
 'desktop': rust/'apps/dsh/src/desktop.rs',
 'dsh_main': rust/'apps/dsh/src/main.rs',
 'web_bin': rust/'apps/web/src/bin/dsh-web.rs',
 'backend': rust/'apps/web/src/backend.rs',
 'composition': rust/'crates/api/session-controller/src/units/u002/composition.rs',
 'composer': rust/'crates/api/session-controller/src/units/u002/composer.rs',
 'webhost': rust/'apps/web/src/webhost/mod.rs',
 'host_lib': rust/'crates/host/src/lib.rs',
 'oracle_session_index': ORACLE/'packages/api/session-controller/src/index.ts',
 'oracle_commands': ORACLE/'packages/api/session-controller/src/commands.ts',
 'oracle_connection': ORACLE/'packages/client/connection/src/index.ts',
 'oracle_rpc_host': ORACLE/'packages/client/connection/src/rpc-host.ts',
 'oracle_native_executor': ORACLE/'packages/core/tool-executor-native/src/index.ts',
 'oracle_ptc_executor': ORACLE/'packages/core/tool-executor-ptc/src/index.ts',
 'native_pkg': CENTRAL/'packages/core/tool-executor-native/package.json',
 'ptc_pkg': CENTRAL/'packages/core/tool-executor-ptc/package.json',
}

factory_text = read(paths['factories'])
register_body = factory_text[factory_text.find('pub fn register_core_factories'):]
executor_names = ['@deepseek-ai/dsh-tool-executor-native','@deepseek-ai/dsh-tool-executor-ptc']
executor_factory_registrations = {name: (name in register_body) for name in executor_names}

native_refs = grep_refs(rust, 'dsh-core-tool-executor-native|dsh_core_tool_executor_native|NativeToolExecutor', '*.rs')
ptc_refs = grep_refs(rust, 'dsh-core-tool-executor-ptc|dsh_core_tool_executor_ptc|PtcToolExecutor', '*.rs')
composition_refs = grep_refs(rust, 'NativeSessionComposition', '*.rs')
production_composition_refs=[r for r in composition_refs if '/tests/' not in r['path'] and r['path'] != str(paths['composition'])]

# GPUI endpoint usage vs desktop unary registrations. The GPUI client uses
# several small helpers (`.call`, `.rpc`, `.unary*`, constants), so endpoint
# identity is scanned by namespaced string literal and then filtered to product
# Remote namespaces. Error codes and media types are excluded explicitly.
gpui_text = '\n'.join(read(p) for p in (rust/'apps/dsh-gpui/src').glob('*.rs'))
endpoint_namespaces={'account','agentPresets','commands','credentials','llm','pluginInventory','pluginManager','pluginRegistryProbe','productAnalytics','remoteConnection','session','settings','shortcuts','subagents','terminal','workspace'}
all_literals=set(re.findall(r'"([A-Za-z][A-Za-z0-9]*/[A-Za-z][A-Za-z0-9]*)"', gpui_text))
used=sorted(x for x in all_literals if x.split('/',1)[0] in endpoint_namespaces and x not in {'settings/conflict'})
desktop_text = read(paths['desktop_remote'])
endpoint_block=re.search(r'const ENDPOINTS:.*?= &\[(.*?)\];', desktop_text, re.S)
registered=sorted(set(re.findall(r'"([A-Za-z]+/[A-Za-z0-9_]+)"', endpoint_block.group(1) if endpoint_block else '')) | set(re.findall(r'register\(\s*router,\s*"([A-Za-z]+/[A-Za-z0-9_]+)"', desktop_text)))
stream_endpoints={'session/follow','session/control','workspace/follow','account/watch','account/watchExpiry'}
missing=[x for x in used if x not in registered and x not in stream_endpoints]

artifact_expectations=[]
for name, pkg in [('native',paths['native_pkg']),('ptc',paths['ptc_pkg'])]:
    data=json.loads(read(pkg))
    export=data['exports']['.']['default']
    artifact=pkg.parent/export.removeprefix('./')
    artifact_expectations.append({
        'executor': name,
        'package': str(pkg),
        'export': export,
        'artifact': str(artifact),
        'artifact_exists': artifact.exists(),
        'package_export_lines': lines_containing(pkg, export),
    })

service_evidence={
 'agents_factory': first_line(paths['factories'],'ctx.provide("agents"'),
 'sessions_factory': first_line(paths['factories'],'ctx.provide("sessions"'),
 'tools_factory': first_line(paths['factories'],'ctx.provide("tools"'),
 'system_prompt_factory': first_line(paths['factories'],'ctx.provide("systemPrompt"'),
 'projections_factory': first_line(paths['factories'],'ctx.provide("sessionProjections"'),
 'backend_private_persistence': first_line(paths['backend'],'persistence: JsonlSessionPersistence'),
 'backend_private_projections': first_line(paths['backend'],'let projections = SessionProjectionRuntime::new()'),
 'desktop_bridge_opens_browser_backend': first_line(paths['desktop_remote'],'BrowserBackend::open'),
 'desktop_bridge_signature': first_line(paths['desktop_remote'],'pub async fn install_desktop_remote'),
 'web_bin_compose_dispatcher': first_line(paths['web_bin'],'compose_dispatcher().await'),
 'backend_prompt_rejection': first_line(paths['backend'],'session/agent-unavailable'),
 'turn_services_shape': first_line(paths['composer'],'pub struct TurnCompositionServices'),
 'turn_services_tool_registry': first_line(paths['composer'],'pub tool_registry: Arc<ToolRegistry>'),
}

oracle_evidence={
 'session_inject_agents': first_line(paths['oracle_session_index'],"'agents'"),
 'session_inject_sessions': first_line(paths['oracle_session_index'],"'sessions'"),
 'session_inject_projections': first_line(paths['oracle_session_index'],"'sessionProjections'"),
 'commands_resolve_agent': first_line(paths['oracle_commands'],'resolveAgent(request.sessionId)'),
 'connection_registers_api_on_webserver': first_line(paths['oracle_connection'],'webCtx.webServer.register(route)'),
 'rpc_requires_webserver': first_line(paths['oracle_rpc_host'],'RPC channels require a WebServer'),
 'native_executor_apply': first_line(paths['oracle_native_executor'],'ctx.tools.setExecutor'),
 'ptc_inject': first_line(paths['oracle_ptc_executor'],"export const inject = ['tools', 'systemPrompt', 'ptcRuntime']"),
 'ptc_apply': first_line(paths['oracle_ptc_executor'],'ctx.tools.setExecutor'),
}

def with_path(ev, pathkey):
    if ev is None: return None
    return {'path':str(paths[pathkey]), **ev}
service_evidence={k:with_path(v, 'factories' if k.endswith('_factory') else 'backend' if k.startswith('backend_') else 'desktop_remote' if k.startswith('desktop_bridge') else 'web_bin' if k.startswith('web_bin') else 'composer') for k,v in service_evidence.items()}
oracle_evidence={k:with_path(v, 'oracle_session_index' if k.startswith('session_inject') else 'oracle_commands' if k.startswith('commands') else 'oracle_connection' if k.startswith('connection') else 'oracle_rpc_host' if k.startswith('rpc') else 'oracle_native_executor' if k.startswith('native') else 'oracle_ptc_executor') for k,v in oracle_evidence.items()}

defects=[
 {
  'id':'tool-executor-typescript-artifact-fallback',
  'severity':'P0 launch blocker',
  'status':'confirmed',
  'finding':'Both executor rows are globally required startup ids and present in the copied base composition. Native is enabled by default; PTC is disabled in base but required when the PTC overlay enables it. register_core_factories has no native factory for either row, so resolution enters the explicit legacy TypeScript compatibility path, while the checkout/package export points at lib/index.js artifacts that are absent.',
  'evidence':{
   'required_rows': [first_line(paths['required'],'"tool-executor-native"'), first_line(paths['required'],'"tool-executor-ptc"')],
   'base_rows': [first_line(rust/'crates/bundle/base/oracle/cordis.patch.yml','id: tool-executor-native'), first_line(rust/'crates/bundle/base/oracle/cordis.patch.yml','id: tool-executor-ptc')],
   'ptc_disabled_default': first_line(rust/'crates/bundle/base/oracle/cordis.patch.yml','disabled: true'),
   'legacy_admissions': [first_line(paths['inventory'],'dsh-tool-executor-native'), first_line(paths['inventory'],'dsh-tool-executor-ptc')],
   'register_core_factories_has_executor': executor_factory_registrations,
   'artifact_expectations': artifact_expectations,
   'resolver_requires_entry_file': first_line(paths['runtime_boot'],'entry {} does not exist'),
   'native_conversion_units_exist_but_are_unreferenced': {'native_refs':native_refs,'ptc_refs':ptc_refs},
  }
 },
 {
  'id':'parallel-browser-backend-not-authoritative-composition',
  'severity':'P0 architecture blocker',
  'status':'confirmed',
  'finding':'NativeSessionComposition exists only in its defining crate/tests. Production desktop and standalone web paths construct BrowserBackend directly, which owns private Jsonl persistence and a private projection runtime and rejects prompts as session/agent-unavailable instead of consuming ctx.agents/sessions/tools/systemPrompt/sessionProjections.',
  'evidence':{
   'composition_refs':composition_refs,
   'production_composition_refs_outside_defining_crate':production_composition_refs,
   'service_evidence':service_evidence,
   'oracle_evidence':oracle_evidence,
  }
 },
 {
  'id':'webserver-carrier-not-connected-to-profile-or-listener',
  'severity':'P0 architecture blocker',
  'status':'confirmed',
  'finding':'The oracle mounts Connection/API routes onto ctx.webServer and the listener serves that route table. Rust boots a WebServer service in the profile but serve_web constructs HostState::default(); desktop uses a separate RpcRouter and only copies the bound port back into webServer. apps/web/webhost creates another private WebServer. No production listener serves the composed webServer route table.',
  'evidence':{
   'webserver_factory': first_line(paths['factories'],'ctx.provide("webServer"'),
   'serve_web_default_host_state': first_line(paths['dsh_main'],'HostState::default()'),
   'desktop_only_sets_port': first_line(paths['desktop'],'webserver.set_listened_port(address.port())'),
   'desktop_rpc_router': first_line(paths['desktop'],'RpcRouter::new'),
   'webhost_private_webserver': first_line(paths['webhost'],'let webserver = WebServer::new'),
   'host_router_is_rpc_router': first_line(paths['host_lib'],'.route("/api/{*endpoint}"'),
   'oracle_connection': oracle_evidence['connection_registers_api_on_webserver'],
   'oracle_rpc': oracle_evidence['rpc_requires_webserver'],
  }
 },
 {
  'id':'prompt-execution-plane-absent-from-production-backend',
  'severity':'P0 behavior blocker',
  'status':'confirmed',
  'finding':'The isolated command-plane unit test can drive a scripted turn, but the production BrowserBackend prompt path always fails after reading the session. TurnCompositionServices currently carries only model plus ToolRegistry; systemPrompt/sessionProjections/profile executor selection are not inputs, and the loop resolver invokes registry.execute_input directly rather than a native/PTC ToolExecutor selection.',
  'evidence':{
   'prompt_rejection': service_evidence['backend_prompt_rejection'],
   'cancel_comment': first_line(paths['backend'],'No agent runtime is composed yet'),
   'turn_services_shape': service_evidence['turn_services_shape'],
   'turn_services_tool_registry': service_evidence['turn_services_tool_registry'],
   'direct_execute_input': first_line(paths['composer'],'self.registry.execute_input(input).await'),
   'focused_test_log':'cargo-test-composition-central.log: host_port_prompt_drives_real_composed_turn ... ok',
  }
 },
 {
  'id':'remote-surface-incomplete-for-gpui',
  'severity':'P0 product launch surface blocker',
  'status':'confirmed',
  'finding':'Static endpoint scan of apps/dsh-gpui against desktop_remote unary registrations still shows required product endpoints absent; stream endpoints are not counted as unary missing.',
  'evidence':{'gpui_call_count':len(used),'registered_unary_count':len(registered),'missing_count':len(missing),'missing':missing},
 }
]

dependency_order=[
 {'order':0,'owner':'loader/bootstrap','requirement':'Install loader, cmdlineArgs/profileContext, launcher-owned plugin package resolution, then compose exact profile rows. Required startup rows must fail loudly; no silent skip.'},
 {'order':1,'owner':'persistence/projection substrate','requirement':'Activate durable session persistence/format migration and the profile-owned sessionProjections runtime before sessions or agents attach.'},
 {'order':2,'owner':'core service seam','requirement':'Activate one sessions store, one agents registry, one systemPrompt service, one tools registry, LLM/model catalog, ptcRuntime, and both ToolExecutor implementations as native factories. Native rows must not require TypeScript lib artifacts.'},
 {'order':3,'owner':'agent loop/turn composition','requirement':'Agent-loop consumes the exact profile service instances: agents, sessions, llm, tools, systemPrompt, sessionProjections. Turn composition must select native or PTC executor semantics rather than direct registry.execute_input as the final production shape.'},
 {'order':4,'owner':'authoritative session composition','requirement':'Construct NativeSessionComposition once from those profile services and shared persistence. Desktop and browser Remote controllers must adapt this root; delete BrowserBackend duplicate ownership rather than wrapping it.'},
 {'order':5,'owner':'webServer carrier','requirement':'Activate webServer before web-runtime/connection/API controllers; every controller registers routes/upgrades/fallbacks on that same service.'},
 {'order':6,'owner':'listener ownership','requirement':'The single HTTP listener serves the composed webServer route table and records the bound port on that service. Desktop/browser may differ in admission/static owners, not in command-plane composition.'},
 {'order':7,'owner':'remote surface completion','requirement':'Register all GPUI/client Typert endpoints through the same controllers, including account/llm/settings/terminal/workspace operations and session event/search/fork/updateQueue/attachment/modelCatalog.'},
]

acceptance_probes=[
 {'id':'A0-static-no-parallel-backend','command':'rg -n "BrowserBackend::open|compose_dispatcher_with_backend" rust/apps/dsh rust/apps/web/src/bin rust/apps/web/src/backend.rs','pass':'Only backend.rs definition/tests remain; no production caller in desktop_remote.rs or dsh-web.rs. rg NativeSessionComposition::compose has a non-test production caller.'},
 {'id':'A1-static-native-executors','command':'python3 collect_backend_startup_burndown.py --probe executor-factories','pass':'register_core_factories contains native factories for @deepseek-ai/dsh-tool-executor-native and @deepseek-ai/dsh-tool-executor-ptc; neither remains in EXPLICIT_LEGACY_ADMISSIONS.'},
 {'id':'A2-no-typescript-artifact','command':'DSH_HOME=$(mktemp -d) DSH_RUNTIME_DIR=<runtime without packages/core/*/lib> cargo run -p dsh -- web --no-open','pass':'startup reaches ready URL; activation diff reports both executor rows NativeFactory and zero unexpected legacy rows. Deleting packages/core/tool-executor-*/lib must not affect startup.'},
 {'id':'A3-web-carrier','command':'launch dsh web --no-open --port 0; curl /health, complete /connect auth, then POST /api/session/list and open /api/remote.mux','pass':'all are served by the composed webServer route table under one listener; no HostState::default or private webhost WebServer parallel carrier remains.'},
 {'id':'A4-service-identity','command':'composition contract test/boot diagnostic','pass':'the exact profile agents, sessions, tools, systemPrompt, and sessionProjections instances are passed to NativeSessionComposition; cold and live projection reads share one watermark/registry; no JsonlSessionPersistence or SessionProjectionRuntime is constructed inside the Remote backend adapter.'},
 {'id':'A5-prompt-turn','command':'through HTTP Remote: session/create then session/prompt with controlled model fixture; follow session/events/control','pass':'session/prompt is accepted; durable order includes user/message, request/header, assistant stream/message, turn/end; no session/agent-unavailable. cancel interrupts and preserves valid prefix.'},
 {'id':'A6-native-executor-batch','command':'controlled model emits parallel and exclusive tool calls','pass':'native executor bounds parallel calls, exclusive calls act as barriers, results commit in model order, and tools/result projections match oracle fixture exactly.'},
 {'id':'A7-ptc-executor','command':'enable PTC overlay; controlled run_code program invokes nested tools and one direct non-run_code call','pass':'only run_code is directly model-visible/callable; SDK declarations match oracle renderToolsSdk; nested dispatch emits exact tool/ptc-dispatch payloads; direct non-run_code rejection carries UNKNOWN_TOOL guidance.'},
 {'id':'A8-remote-surface','command':'python3 collect_backend_startup_burndown.py --probe remote-surface','pass':'missing_count is 0 for GPUI static unary call scan, and stream endpoints have mux coverage.'},
]

report={
 'schema':'dsh.vm3.wave7.backend-startup-executor-burndown.v1',
 'baseline':{'central':str(CENTRAL),'central_commit':central_commit,'oracle':str(ORACLE),'oracle_commit':oracle_commit},
 'validation_inputs':{
  'cargo_check':'cargo-check-dsh-app-web-central.log/.exit',
  'composition_test':'cargo-test-composition-central.log/.exit',
  'launch_attempts':['dsh-web-launch-central.log/.exit','dsh-web-launch-central-second.log/.exit'],
  'launch_attempt_note':'first run timed out during dependency compilation; second reached final dsh binary compile and failed with No space left on device, so launch evidence is static plus focused tests rather than runtime HTTP behavior'
 },
 'defects':defects,
 'dependency_order':dependency_order,
 'acceptance_probes':acceptance_probes,
 'remote_surface_scan':{'gpui_calls':used,'registered_unary':registered,'missing':missing},
}
(ARTIFACT/'backend-startup-executor-burndown.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({'defects':len(defects),'missing_remote_endpoints':len(missing),'output':str(ARTIFACT/'backend-startup-executor-burndown.json')},indent=2))
