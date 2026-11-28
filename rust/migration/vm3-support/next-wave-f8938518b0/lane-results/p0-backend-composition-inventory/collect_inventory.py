#!/usr/bin/env python3
import json, re, subprocess
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-f8938518b0/lane-results/p0-backend-composition-inventory')
RUST = Path('/Users/devin/dsh-main-f893')
WORK = Path('/Users/devin/dsh5-lane-p0-backend-composition-inventory')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
BASELINE = 'f8938518b0aef7fad1ef40e23f1ceb00ab0d680c'

def lines(path):
    return (path).read_text(errors='replace').splitlines()

def find(path, needle, occurrence=1):
    try: rows = lines(path)
    except FileNotFoundError: return None
    seen = 0
    for i,line in enumerate(rows,1):
        if needle in line:
            seen += 1
            if seen == occurrence:
                return {'path': str(path), 'line': i, 'text': line.strip()}
    return None

def findre(path, pattern, occurrence=1):
    rx = re.compile(pattern)
    try: rows = lines(path)
    except FileNotFoundError: return None
    seen = 0
    for i,line in enumerate(rows,1):
        if rx.search(line):
            seen += 1
            if seen == occurrence:
                return {'path': str(path), 'line': i, 'text': line.strip()}
    return None

def allfind(path, needle, limit=20):
    try: rows = lines(path)
    except FileNotFoundError: return []
    out=[]
    for i,line in enumerate(rows,1):
        if needle in line:
            out.append({'path': str(path), 'line': i, 'text': line.strip()})
            if len(out)>=limit: break
    return out

def grep_count(path, needle):
    try: return sum(needle in line for line in lines(path))
    except FileNotFoundError: return 0

def gitrev(path):
    return subprocess.check_output(['git','-C',str(path),'rev-parse','HEAD'], text=True).strip()

f = RUST/'rust/crates/boot/app-boot/src/units/u093a/factories.rs'
fw = WORK/'rust/crates/boot/app-boot/src/units/u093a/factories.rs'
loader = RUST/'rust/crates/vendor/loader/src/units/u101b/activation.rs'
desktop = RUST/'rust/apps/dsh/src/desktop.rs'
remote = RUST/'rust/apps/dsh/src/desktop_remote.rs'
backend = RUST/'rust/apps/web/src/backend.rs'
webhost = RUST/'rust/apps/web/src/webhost/mod.rs'
webserver = RUST/'rust/crates/host/webserver/src/units/u007c/server.rs'
comp = RUST/'rust/crates/api/session-controller/src/units/u002/composition.rs'
project = RUST/'rust/crates/host/src/desktop_runtime.rs'
plugin_inventory = RUST/'rust/crates/host/plugin-inventory/src/units/u008c/mod.rs'
gpui_plugin = RUST/'rust/apps/dsh-gpui/src/plugin_manager.rs'
base_patch = RUST/'rust/crates/bundle/base/oracle/cordis.patch.yml'
web_patch = RUST/'rust/crates/bundle/web-app/oracle/cordis.patch.yml'
oracle_base = ORACLE/'packages/bundle/base/cordis.patch.yml'
oracle_web = ORACLE/'packages/bundle/web-app/cordis.patch.yml'
oracle_session_controller = ORACLE/'packages/api/session-controller/src/index.ts'
oracle_commands = ORACLE/'packages/api/session-controller/src/commands.ts'
oracle_connection = ORACLE/'packages/client/connection/src/index.ts'
oracle_rpc_host = ORACLE/'packages/client/connection/src/rpc-host.ts'
oracle_desktop_host = ORACLE/'apps/desktop-host/src/index.ts'
oracle_plugin_inventory = ORACLE/'packages/host/plugin-inventory/src/index.ts'

def ev(path, needle, occurrence=1):
    x=find(path,needle,occurrence)
    if x is None: return {'path':str(path),'missing':needle}
    return x

rows={
 'base.session': ev(base_patch,'- id: session'),
 'base.agent': ev(base_patch,'- id: agent'),
 'base.sessionProjection': ev(base_patch,'- id: session-projection'),
 'base.tools': ev(base_patch,'- id: tools'),
 'base.systemPrompt': ev(base_patch,'- id: system-prompt'),
 'base.agentLoop': ev(base_patch,'- id: agent-loop'),
 'web.webserver': ev(web_patch,'- id: webserver'),
 'factory.session': ev(f,'registry.register_default("@deepseek-ai/dsh-session"'),
 'factory.sessionProjection': ev(f,'"@deepseek-ai/dsh-session-projection"'),
 'factory.agent': ev(f,'"@deepseek-ai/dsh-agent"'),
 'factory.systemPrompt': ev(f,'"@deepseek-ai/dsh-system-prompt"'),
 'factory.tools': ev(f,'"@deepseek-ai/dsh-tools"'),
 'factory.agentLoop': ev(f,'"@deepseek-ai/dsh-agent-loop"'),
 'factory.webserver': ev(f,'"@deepseek-ai/dsh-host-webserver"'),
 'provide.sessions': ev(f,'ctx.provide("sessions"'),
 'provide.agents': ev(f,'ctx.provide("agents"'),
 'provide.sessionProjections': ev(f,'ctx.provide("sessionProjections"'),
 'provide.systemPrompt': ev(f,'ctx.provide("systemPrompt"'),
 'provide.tools': ev(f,'ctx.provide("tools"'),
 'provide.webServer': ev(f,'ctx.provide("webServer"'),
 'loader.service_type': ev(loader,'pub struct LoaderService'),
 'loader.provide': ev(loader,'ctx.provide("loader"'),
 'loader.install_before_entries': ev(loader,'let loader_service = LoaderService::install'),
 'desktop.project_bundles_base': ev(project,'"@deepseek-ai/dsh-base"'),
 'desktop.project_bundles_web': ev(project,'"@deepseek-ai/dsh-web-app"'),
 'desktop.boots_profile': ev(desktop,'let boot = tokio::spawn(boot_profile(options));'),
 'desktop.installs_separate_remote': ev(desktop,'install_desktop_remote(&mut router, &backend_state_root).await'),
 'desktop.copies_port_into_facade': ev(desktop,'webserver.set_listened_port(address.port());'),
 'remote.signature_no_runtime': ev(remote,'pub async fn install_desktop_remote('),
 'remote.browser_backend_open': ev(remote,'dsh_app_web::backend::BrowserBackend::open(state_root)'),
 'remote.endpoint_array': ev(remote,'const ENDPOINTS: &[&str]'),
 'backend.independent_persistence': ev(backend,'persistence: JsonlSessionPersistence'),
 'backend.independent_projection_runtime': ev(backend,'projections: Arc<SessionProjectionRuntime>'),
 'backend.construct_projection_runtime': ev(backend,'let projections = SessionProjectionRuntime::new();'),
 'backend.no_agent_comment': ev(backend,'no agent runtime activates'),
 'backend.session_prompt': ev(backend,'async fn session_prompt'),
 'backend.agent_unavailable': ev(backend,'"session/agent-unavailable"'),
 'backend.no_agent_cancel_comment': ev(backend,'No agent runtime is composed yet.'),
 'webserver.constructor': ev(webserver,'pub fn new(config: WebServerConfig)'),
 'webserver.port_hook': ev(webserver,'pub fn set_listened_port'),
 'webhost.integrated_webserver': ev(webhost,'let webserver = WebServer::new(config.webserver_config())?;'),
 'webhost.axum_routes': ev(webhost,'.route("/api/remote.mux"'),
 'session_composition.exists': ev(comp,'pub struct NativeSessionComposition'),
 'session_composition.compose': ev(comp,'pub fn compose(services: NativeSessionServices)'),
 'plugin_inventory.projection_exists': ev(plugin_inventory,'pub fn project_plugin_inventory'),
 'gpui.calls_plugin_inventory': ev(gpui_plugin,'"pluginInventory/list"'),
 'oracle.session_controller_inject_agents': ev(oracle_session_controller,"'agents'"),
 'oracle.session_controller_inject_sessions': ev(oracle_session_controller,"'sessions'"),
 'oracle.session_controller_inject_projections': ev(oracle_session_controller,"'sessionProjections'"),
 'oracle.prompt_resolves_agent': ev(oracle_commands,'const agent = await this.resolveAgent(request.sessionId)'),
 'oracle.prompt_uses_live_agents': ev(oracle_commands,'if (this.ctx.agents.get(agent.id) !== agent)'),
 'oracle.connection_registers_api': ev(oracle_connection,'webCtx.effect(() => webCtx.webServer.register(route)'),
 'oracle.rpc_requires_webserver': ev(oracle_rpc_host,"throw new Error('connection: RPC channels require a WebServer')"),
 'oracle.desktop_run_profile': ev(oracle_desktop_host,'const application = runProfile({'),
 'oracle.desktop_url_from_webserver': ev(oracle_desktop_host,'const url = `${ctx.webServer.protocol}//127.0.0.1:${String(ctx.webServer.port)}/`'),
 'oracle.plugin_inventory_inject_loader': ev(oracle_plugin_inventory,"static inject = ['loader']"),
}

# Endpoint facts.
remote_text=remote.read_text()
endpoint_block=re.search(r'const ENDPOINTS:.*?= &\[(.*?)\];', remote_text, re.S)
registered=[]
if endpoint_block:
    registered=re.findall(r'"([a-zA-Z]+/[a-zA-Z0-9]+)"', endpoint_block.group(1))
required_probe=['pluginInventory/list','session/fork','session/search','session/modelCatalog','session/events','workspace/follow','session/follow','session/control']
remote_missing=[x for x in required_probe if x not in registered]

# Usage scan for NativeSessionComposition outside its defining crate.
uses=[]
for p in (RUST/'rust').rglob('*.rs'):
    if 'target' in p.parts or p == comp: continue
    try: txt=p.read_text(errors='replace')
    except Exception: continue
    if 'NativeSessionComposition' in txt:
        uses.append(str(p))

prelog=(OUT/'rustc-pre-duplicate-probe.log').read_text(errors='replace') if (OUT/'rustc-pre-duplicate-probe.log').exists() else ''
postlog=(OUT/'rustc-post-duplicate-probe.log').read_text(errors='replace') if (OUT/'rustc-post-duplicate-probe.log').exists() else ''

static_facts={
 'registered_desktop_remote_endpoints': registered,
 'probed_endpoints_missing_from_desktop_remote': remote_missing,
 'native_session_composition_use_outside_owning_crate': uses,
 'baseline_duplicate_test_modules': grep_count(f,'mod tests {'),
 'worktree_duplicate_test_modules': grep_count(fw,'mod tests {'),
 'rustc_pre_E0428_count': prelog.count('E0428'),
 'rustc_post_E0428_count': postlog.count('E0428'),
}

def claim(id, service, verdict, evidence_keys, owning_crates, order, remediation, notes):
    return {
      'id': id,
      'service_or_surface': service,
      'verdict': verdict,
      'evidence': [rows[k] for k in evidence_keys],
      'owning_crates_or_packages': owning_crates,
      'oracle_integration_order': order,
      'lane_sized_remediation_scope': remediation,
      'notes': notes,
    }

order_core=[
 '0. Loader installs the `loader` service before profile entries; launcher supplies cmdlineArgs/profileContext.',
 '1. Persistence/projection substrate activates first (`sessionPersistence`, then `sessionProjections` as injected).',
 '2. `sessions` and `agents` activate; `systemPrompt` and `tools` activate in injection order; LLM/tool executors/providers complete the agent-turn seam.',
 '3. `agent-loop` activates last among core rows and consumes agents/sessions/llm/tools/systemPrompt/sessionProjections.',
 '4. Web startup parses flags, then `webServer` is constructed; Connection/API controllers register routes on that same webServer; the HTTP listener serves the same route table.',
 '5. Session/workspace controllers expose Typert Remote endpoints backed by the same live ctx services; the desktop/GPUI shell consumes those endpoints.',
]
claims=[
 claim('agents','agents / live AgentRegistry','CONFIRMED: service exists in the Cordis tree, but desktop Remote execution is disconnected and prompt execution is unavailable',
  ['base.agent','factory.agent','provide.agents','remote.browser_backend_open','backend.agent_unavailable','oracle.session_controller_inject_agents','oracle.prompt_resolves_agent'],
  ['dsh-core-agent (registry/live agent owner)','dsh-core-agent-loop (turn driver owner)','dsh-api-session-controller (Remote command owner)','dsh-boot-app-boot (profile factory owner)','dsh-app-web backend / apps/dsh desktop_remote (current disconnected composition)'],order_core,
  'Do not invent a second agent registry in the Remote bridge. A small next slice can pass a backend composition context into install_desktop_remote and fail loudly when agents/session command ports are absent; actual production agent-loop wiring is vm4 backend architecture.',
  'NativeSessionComposition exists but has no production use outside its defining crate. The current BrowserBackend never receives ctx.agents.'),
 claim('sessions','sessions / live SessionStore','CONFIRMED: service exists in Cordis, but desktop endpoints use an independent JsonlSessionPersistence/MemorySessionCatalog plane',
  ['base.session','factory.session','provide.sessions','backend.independent_persistence','remote.browser_backend_open','oracle.session_controller_inject_sessions'],
  ['dsh-core-session','dsh-session-session-persistence-jsonl','dsh-api-session-controller','dsh-app-web backend','apps/dsh desktop_remote'],order_core,
  'Inventory/contract tests can assert one authoritative session store/persistence adapter per Host generation. Replacing BrowserBackend persistence with the composed session/persistence seam is backend architecture and must stay vm4-owned.',
  'The file-backed BrowserBackend may list durable sessions, so absence is architectural identity/sharing rather than a total endpoint absence.'),
 claim('tools','tools / ToolRegistry','CONFIRMED: service exists in Cordis but no BrowserBackend prompt path consumes it',
  ['base.tools','factory.tools','provide.tools','backend.session_prompt','backend.agent_unavailable'],
  ['dsh-core-tools','dsh-core-tool-executor-native','dsh-core-tool-executor-ptc','dsh-core-agent-loop','dsh-api-session-controller'],order_core,
  'No lane-local tool implementation. The correct small validation is a composition contract test proving the command-plane TurnCompositionServices receives the profile ToolRegistry; production wiring is vm4.',
  'The registry factory is real, but because there is no production agent execution in BrowserBackend, tools are user-visibly inert for desktop prompts.'),
 claim('systemPrompt','systemPrompt / SystemPrompt','CONFIRMED: service exists in Cordis but desktop backend never assembles or submits prompts through it',
  ['base.systemPrompt','factory.systemPrompt','provide.systemPrompt','backend.session_prompt','backend.agent_unavailable'],
  ['dsh-core-system-prompt','dsh-core-agent-loop','dsh-api-session-controller','dsh-boot-app-boot'],order_core,
  'Keep scope to proving the future composition consumes the existing systemPrompt service rather than constructing prompt text in the API/backend layer. Do not hand-write prompt assembly in the bridge.',
  'Oracle prompt admission resolves a live Agent; the Rust BrowserBackend returns before any model request exists.'),
 claim('sessionProjections','sessionProjections / projection registry','CONFIRMED: service exists in Cordis, but desktop backend creates a second independent SessionProjectionRuntime',
  ['base.sessionProjection','factory.sessionProjection','provide.sessionProjections','backend.independent_projection_runtime','backend.construct_projection_runtime','oracle.session_controller_inject_projections'],
  ['dsh-session-session-projection','dsh-session-session-turn-outline','dsh-session-session-stats','dsh-api-session-controller','dsh-app-web backend'],order_core,
  'Small next validation: one-process identity test that cold and live projection reads come from the profile registry or an explicitly owned adapter. Unifying runtime ownership is vm4 architecture.',
  'Because both runtimes use the same projection units, some cold values may match; that does not make them the same composition.'),
 claim('loader','loader / plugin inventory','CONFIRMED: loader is internally composed, but its trusted read-only inventory is not exposed on desktop Remote',
  ['loader.service_type','loader.provide','loader.install_before_entries','plugin_inventory.projection_exists','gpui.calls_plugin_inventory','remote.endpoint_array','oracle.plugin_inventory_inject_loader'],
  ['dsh-vendor-loader','dsh-host-plugin-inventory','dsh-api-gateway or owning Remote controller','apps/dsh desktop_remote','dsh-app-desktop GPUI client'],order_core,
  'This is lane-sized after the service seam exists: adapt LoaderService/loader entry snapshots to project_plugin_inventory and register pluginInventory/list. It must read the live loader, not a copied composition manifest.',
  'GPUI already calls pluginInventory/list; desktop_remote registers no such endpoint.'),
 claim('webServer','webServer / HTTP route carrier','CONFIRMED: webServer service exists, but the desktop HTTP listener is a separate dsh_host server and only copies its bound port back into the facade',
  ['web.webserver','factory.webserver','provide.webServer','webserver.constructor','webserver.port_hook','desktop.copies_port_into_facade','webhost.integrated_webserver','webhost.axum_routes','oracle.connection_registers_api','oracle.rpc_requires_webserver','oracle.desktop_url_from_webserver'],
  ['dsh-host-webserver','dsh-client-connection host half','dsh-app-web webhost','dsh-host generic supervised server','apps/dsh desktop host','dsh-boot-app-boot'],order_core,
  'Do not patch endpoints one by one around the facade. vm4 must choose one carrier integration: either serve the composed WebServer route table or make dsh_host delegate to it. A P0 lane can only add fail-fast evidence/tests.',
  'apps/web/webhost shows the integrated shape, but apps/dsh desktop-host does not use it; WebServer itself has route/resource logic and no listener owner in the desktop path.'),
 claim('agentLoopExecution','agent-loop/model execution through session/prompt','CONFIRMED P0 launch-blocking behavioral gap: session/prompt deterministically fails before execution',
  ['backend.session_prompt','backend.agent_unavailable','backend.no_agent_cancel_comment','oracle.prompt_resolves_agent','oracle.prompt_uses_live_agents'],
  ['dsh-core-agent-loop','dsh-api-session-controller','dsh-llm-llm and provider crates','dsh-core-tools','dsh-core-system-prompt','dsh-app-web backend'],order_core,
  'Out of scope for this inventory lane by directive. The minimum correct implementation is NativeSessionComposition backed by production facades, not a BrowserBackend-local mock or hand-written loop.',
  'This is the clearest runtime/static proof that “composed internally” does not mean connected to the desktop product backend.'),
]

inventory={
 'schema': 'dsh.vm3.wave5.p0-backend-composition-inventory.v1',
 'baseline': {'commit': BASELINE, 'rust_checkout': str(RUST), 'oracle_checkout': str(ORACLE)},
 'worktree': {'path': str(WORK), 'branch': 'vm3rem5/p0-backend-composition-inventory', 'commit_before_fix': gitrev(WORK)},
 'method': 'Static oracle-to-Rust composition tracing plus focused rustc/rustfmt/cargo-metadata probes. No broad cargo build because shared VM disk is constrained.',
 'oracle_baseline_evidence': {
   'base_patch_rows': {k:rows[k] for k in ['base.session','base.agent','base.sessionProjection','base.tools','base.systemPrompt','base.agentLoop']},
   'web_patch_webserver': rows['web.webserver'],
   'oracle_base_patch': str(oracle_base),
   'oracle_web_patch': str(oracle_web),
 },
 'static_facts': static_facts,
 'claims': claims,
 'integration_order_summary': order_core,
 'owning_crate_map': {
   'composition_root': ['rust/crates/boot/app-boot/src/units/u093a/factories.rs','rust/apps/dsh/src/runtime_boot.rs','rust/apps/dsh/src/desktop.rs'],
   'remote_bridge_current': ['rust/apps/dsh/src/desktop_remote.rs','rust/apps/web/src/backend.rs'],
   'core_services': ['rust/crates/core/session','rust/crates/core/agent','rust/crates/core/tools','rust/crates/core/system-prompt','rust/crates/core/agent-loop'],
   'projection_services': ['rust/crates/session/session-projection','rust/crates/session/session-turn-outline','rust/crates/session/session-stats'],
   'api_surface': ['rust/crates/api/session-controller','rust/crates/api/workspace-controller','rust/crates/api/gateway'],
   'transport': ['rust/crates/host/webserver','rust/crates/client/connection','rust/apps/web/src/webhost','rust/crates/host'],
   'loader_inventory': ['rust/crates/vendor/loader','rust/crates/host/plugin-inventory'],
 },
 'p0_remediation_boundary': {
   'in_scope_for_this_lane': ['machine-readable evidence','minimal compile/test-harness repair that blocks composition validation','recommendations and ownership matrix'],
   'explicitly_out_of_scope': ['production backend architecture','mock/hand-written agent loop','rewriting BrowserBackend into a parallel implementation','pushing or opening a PR'],
   'recommended_first_vm4_slice': 'Make install_desktop_remote consume an explicit backend composition context and wire NativeSessionComposition plus canonical webServer/connection carriers; then delete duplicated BrowserBackend state rather than wrapping it.'
 }
}
(OUT/'backend-composition-inventory.json').write_text(json.dumps(inventory, indent=2, sort_keys=True)+'\n')
print(json.dumps({'wrote':str(OUT/'backend-composition-inventory.json'),'claims':len(claims),'missing_endpoints':remote_missing,'native_session_composition_external_uses':uses},indent=2))
