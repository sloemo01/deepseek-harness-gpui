#!/usr/bin/env python3
"""Validation-only static evidence extractor for fleet54 plugin-invoke-registry-residual."""
import hashlib, json, pathlib, re, subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/plugin-invoke-registry-residual')
RUST = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args): return subprocess.run(args, text=True, capture_output=True, check=False)
def git_show(path):
    r=run(['git','-C',str(RUST),'show',f'{COMMIT}:{path}'])
    if r.returncode: raise RuntimeError(f'{path}: {r.stderr}')
    return r.stdout
def git_grep(pattern, paths):
    r=run(['git','-C',str(RUST),'grep','-n','-E',pattern,COMMIT,'--']+paths)
    return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
def oracle_text(path): return (ORACLE/path).read_text()
def oracle_commit(): return run(['git','-C',str(ORACLE),'rev-parse','HEAD']).stdout.strip()
def lines_around(text, needle, before=4, after=12):
    lines=text.splitlines(); hits=[]
    for i,l in enumerate(lines,1):
        if needle in l:
            a=max(1,i-before); b=min(len(lines),i+after); hits.append((a,b))
    return hits
def excerpt(name, text, ranges, origin):
    chunks=[]
    for a,b in ranges:
        chunks.append(f'--- {origin} lines {a}-{b}')
        ls=text.splitlines()
        for n in range(a,min(b,len(ls))+1): chunks.append(f'{n:5d}\t{ls[n-1]}')
    (OUT/'excerpts'/name).write_text('\n'.join(chunks)+'\n')
def one_range(text, needle, before=4, after=12):
    hits=lines_around(text,needle,before,after)
    if not hits: raise RuntimeError('missing '+needle)
    return hits[0]
def line_of(text, needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None

def sha256_bytes(b): return hashlib.sha256(b).hexdigest()
def sha256_text(s): return sha256_bytes(s.encode())

def binary_verification():
    manifest=json.loads(MANIFEST.read_text())
    rec={'manifest_path':str(MANIFEST),'manifest':manifest,'verified_at':utc(),'binaries':{}}
    ok=manifest.get('candidate_commit')==COMMIT
    for name in ('dsh','dsh-gpui'):
        p=pathlib.Path("/tmp/dshcentralrel-target/release")/name
        if not p.exists():
            rec['binaries'][name]={'path':str(p),'exists':False,'sha256_match':False,'size_match':False}; ok=False; continue
        data=p.read_bytes(); st=p.stat(); exp=manifest.get('files',manifest.get('binaries',{})).get(name,{})
        sha=sha256_bytes(data)
        row={'path':str(p),'exists':True,'sha256':sha,'expected_sha256':exp.get('sha256'),'sha256_match':sha==exp.get('sha256'),'size':st.st_size,'expected_size':exp.get('size'),'size_match':st.st_size==exp.get('size'),'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'manifest_mtime':exp.get('mtime')}
        ok = ok and row['sha256_match'] and row['size_match']
        rec['binaries'][name]=row
    rec['candidate_commit_match']=manifest.get('candidate_commit')==COMMIT
    rec['fresh_exact_candidate']=bool(ok)
    (OUT/'logs'/'binary-verification.json').write_text(json.dumps(rec,indent=2,sort_keys=True)+'\n')
    return rec

def methods_from_rust(manager):
    m=re.search(r'pub const METHODS: \[&\'static str; 15\] = \[(.*?)\];',manager,re.S)
    return re.findall(r'"([^"]+)"',m.group(1)) if m else []
def methods_from_oracle(index):
    out=[]; ls=index.splitlines()
    for i,line in enumerate(ls):
        if line.strip()=='@Remote' and i+1<len(ls):
            m=re.search(r'(?:async\s+)?([A-Za-z0-9_]+)\s*\(',ls[i+1].strip())
            if m: out.append(m.group(1))
    return out

def main():
    generated=utc(); binrec=binary_verification()
    paths={
      'backend':'rust/apps/web/src/backend.rs','desktop':'rust/apps/dsh/src/desktop.rs','desktop_remote':'rust/apps/dsh/src/desktop_remote.rs','runtime_boot':'rust/apps/dsh/src/runtime_boot.rs','web_bin':'rust/apps/web/src/bin/dsh-web.rs','factories':'rust/crates/boot/app-boot/src/units/u093a/factories.rs','inventory':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','js_bridge':'rust/crates/cordis/src/js_bridge/mod.rs','command_mirror':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','command_runtime':'rust/crates/interaction/commands/src/units/u007c/runtime.rs','tool_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs','pm_tools':'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs','pm_manager':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs','transcript':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs','commands_view':'rust/crates/client/ui-chat/src/units/u126a/commands.rs','gpui_main':'rust/apps/dsh-gpui/src/main.rs','gpui_remote':'rust/apps/dsh-gpui/src/remote.rs','contract':'rust/migration/validation/gpui-desktop-backend-contract.md','standard_patch':'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml'
    }
    src={k:git_show(p) for k,p in paths.items()}
    # Exact-candidate excerpts, centered on current lines rather than copied fleet45 ranges.
    excerpt('rust_command_mirror_capture.txt',src['js_bridge'],[one_range(src['js_bridge'],'pub trait JsCommandMirror',0,24),one_range(src['js_bridge'],'pub struct JsCommandCapture',4,25),one_range(src['js_bridge'],'async fn invoke_command',3,23),one_range(src['js_bridge'],'if !activation.command_captures.is_empty()',0,14)],'candidate rust/crates/cordis/src/js_bridge/mod.rs')
    excerpt('rust_command_mirror_impl.txt',src['command_mirror'],[(1,16),one_range(src['command_mirror'],'impl JsCommandMirror for CommandRuntimeMirror',0,34)],'candidate rust/crates/interaction/commands/src/units/u007c/js_mirror.rs')
    excerpt('rust_profile_mirror_mounts.txt',src['factories'],[one_range(src['factories'],'struct ToolsPlugin',0,32),one_range(src['factories'],'struct CommandsPlugin',0,38)],'candidate rust/crates/boot/app-boot/src/units/u093a/factories.rs')
    excerpt('rust_command_runtime_constructor_empty.txt',src['command_runtime'],[(562,584)],'candidate rust/crates/interaction/commands/src/units/u007c/runtime.rs')
    excerpt('rust_backend_command_runtime_isolation.txt',src['backend'],[one_range(src['backend'],'command_runtime: Arc<CommandRuntime>,',4,8),one_range(src['backend'],'command_runtime: Arc::new(CommandRuntime::new()),',5,5),one_range(src['backend'],'pub fn command_runtime(&self)',0,5),one_range(src['backend'],'register_unary(&mut dispatcher, "commands", "list"',5,15),one_range(src['backend'],'let standalone_tooling = profile.as_ref().map',0,26),one_range(src['backend'],'let preset_dispatcher = if let Some((profile, dispatcher)) = profile',0,17)],'candidate rust/apps/web/src/backend.rs')
    excerpt('rust_desktop_profile_tooling.txt',src['desktop'],[one_range(src['desktop'],'let tools = runtime',0,22)],'candidate rust/apps/dsh/src/desktop.rs')
    excerpt('rust_plugin_manager_tool_registration.txt',src['runtime_boot'],[one_range(src['runtime_boot'],'@deepseek-ai/dsh-plugin-manager/tools',5,8)],'candidate rust/apps/dsh/src/runtime_boot.rs')
    with (OUT/'excerpts'/'rust_plugin_manager_tool_registration.txt').open('a') as f:
        a,b=one_range(src['web_bin'],'@deepseek-ai/dsh-plugin-manager/tools',5,8); ls=src['web_bin'].splitlines(); f.write(f'--- candidate rust/apps/web/src/bin/dsh-web.rs lines {a}-{b}\n');
        for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
    excerpt('rust_plugin_manager_authorization.txt',src['pm_tools'],[one_range(src['pm_tools'],'pub trait PluginManagerAuthorization',0,22),one_range(src['pm_tools'],'let Some(authorization) = authorization else',3,8),one_range(src['pm_tools'],'let authorization = ctx',0,12),one_range(src['pm_tools'],'impl dsh_vendor_loader::units::u101b::NativeFactory for PluginManagerToolNativeFactory',0,12)],'candidate rust/crates/boot/plugin-manager/src/units/u094c/tools.rs')
    excerpt('rust_chat_command_live.txt',src['transcript'],[one_range(src['transcript'],'let body = outcome',0,18),one_range(src['transcript'],'fn render_command_status_row',0,53),one_range(src['transcript'],'pub fn render_row_with_interactions',0,14)],'candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
    excerpt('rust_chat_command_correct_unused.txt',src['commands_view'],[one_range(src['commands_view'],'pub fn render_command_status_row',0,78),one_range(src['commands_view'],'pub fn generic_command_card_model',0,39),one_range(src['commands_view'],'pub fn render_command_node_view',0,20)],'candidate rust/crates/client/ui-chat/src/units/u126a/commands.rs')
    excerpt('rust_gpui_command_client_and_live_wiring.txt',src['gpui_remote'],[one_range(src['gpui_remote'],'impl CommandsNamespace for NativeCommandsNamespace',0,32)],'candidate rust/apps/dsh-gpui/src/remote.rs')
    with (OUT/'excerpts'/'rust_gpui_command_client_and_live_wiring.txt').open('a') as f:
        ls=src['gpui_main'].splitlines()
        for needle, before, after in [('fn execute_command_line',0,22),('render_row_with_interactions(',8,10)]:
            a,b=one_range(src['gpui_main'],needle,before,after); f.write(f'--- candidate rust/apps/dsh-gpui/src/main.rs lines {a}-{b}\n')
            for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
    excerpt('rust_contract_command_gap.txt',src['contract'],[(32,37),(56,66)],'candidate rust/migration/validation/gpui-desktop-backend-contract.md')
    excerpt('rust_command_inventory_admission.txt',src['inventory'],[(342,357)],'candidate rust/crates/boot/app-boot/src/units/u093a/inventory.rs')
    excerpt('rust_command_list_test_hollow_assertion.txt',src['desktop_remote'],[one_range(src['desktop_remote'],'desktop_remote_commands_list_serves_the_session_command_catalog',2,57)],'candidate rust/apps/dsh/src/desktop_remote.rs')

    oracle_paths={'commands':'packages/interaction/commands/src/index.ts','pm_tools':'packages/boot/plugin-manager/src/tools.ts','pm_index':'packages/boot/plugin-manager/src/index.ts','patch':'packages/bundle/web-app/presets/standard.patch.yml','generic':'packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx','status':'packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx','disclosure':'packages/client/ui-primitives/src/DisclosureRow.tsx'}
    osrc={k:oracle_text(p) for k,p in oracle_paths.items()}
    excerpt('oracle_commands.txt',osrc['commands'],[(280,320),(332,430)],'oracle packages/interaction/commands/src/index.ts')
    excerpt('oracle_plugin_manager_tool.txt',osrc['pm_tools'],[(80,113),(123,163)],'oracle packages/boot/plugin-manager/src/tools.ts')
    excerpt('oracle_standard_patch.txt',osrc['patch'],[(38,86),(128,139)],'oracle packages/bundle/web-app/presets/standard.patch.yml')
    excerpt('oracle_chat_command.txt',osrc['generic'],[(17,28)],'oracle packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx')
    with (OUT/'excerpts'/'oracle_chat_command.txt').open('a') as f:
        for path,key,ranges in [(oracle_paths['status'],'status',[(23,58)]),(oracle_paths['disclosure'],'disclosure',[(43,122)])]:
            ls=osrc[key].splitlines()
            for a,b in ranges:
                f.write(f'--- oracle {path} lines {a}-{b}\n')
                for n in range(a,b+1): f.write(f'{n:5d}\t{ls[n-1]}\n')

    greps={
      'command_mirror_all_rust':git_grep('JsCommandMirror|JS_COMMAND_MIRROR|mirror_command|invoke_command',['rust/**/*.rs']),
      'tool_mirror_all_rust':git_grep('JsToolMirror|JS_TOOL_MIRROR|mirror_tool|invoke_tool',['rust/crates/boot/app-boot/src','rust/crates/core/tools/src','rust/crates/cordis/src']),
      'plugin_manager_authorization_all_rust':git_grep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization',['rust/**/*.rs']),
      'commands_execute_production_backend':git_grep('commands/execute|"commands", "execute"|"commands",\\s*"execute"',['rust/apps/web/src','rust/apps/dsh/src']),
      'profile_command_service_extraction':git_grep('get::<[^>]*CommandRuntime|get\\("commands"',['rust/apps/web/src','rust/apps/dsh/src']),
      'render_command_node_view_references':git_grep('render_command_node_view',['rust/crates/client/ui-chat/src','rust/apps/dsh-gpui/src']),
    }
    mech=[]
    for name,g in greps.items(): mech.append(f'## {name}\ncommand: git grep -n -E {g["pattern"]!r} {COMMIT} -- {" ".join(g["paths"])}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}')
    (OUT/'mechanical-grep.txt').write_text('\n\n'.join(mech)+'\n')

    rust_methods=methods_from_rust(src['pm_manager']); oracle_methods=methods_from_oracle(osrc['pm_index'])
    patch_equal=sha256_text(src['standard_patch'])==sha256_text(osrc['patch'])
    backend=src['backend']
    cmd_execute_in_backend=bool(re.search(r'register_unary\([^;]*"commands"[^;]*"execute"',backend,re.S)) or 'commands/execute' in backend
    extraction_matches=greps['profile_command_service_extraction']['stdout'].splitlines()
    auth_files=sorted({line.split(':',2)[1] if line.startswith(COMMIT+':') else line.split(':',1)[0] for line in greps['plugin_manager_authorization_all_rust']['stdout'].splitlines()})
    static={
      'generated_at':generated,'candidate_commit':COMMIT,'oracle_commit':oracle_commit(),'binary_verification':binrec,
      'oracle_standard_patch_exact_hash_equal':patch_equal,
      'oracle_standard_patch_sha256':sha256_text(osrc['patch']),'candidate_standard_patch_sha256':sha256_text(src['standard_patch']),
      'plugin_manager_remote_method_comparison':{'rust_methods':rust_methods,'oracle_methods':oracle_methods,'exact_order_equal':rust_methods==oracle_methods,'rust_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2397-2413','oracle_ref':'packages/boot/plugin-manager/src/index.ts @Remote declarations'},
      'command_mirror':{'capture_trait_present':'pub trait JsCommandMirror' in src['js_bridge'],'activation_mirror_present':'mirror_command(capture, facade.bridge().clone())' in src['js_bridge'],'implementation_present':'impl JsCommandMirror for CommandRuntimeMirror' in src['command_mirror'],'mounted_by_profile_commands_plugin':'JS_COMMAND_MIRROR_SERVICE_KEY' in src['factories'],'oracle_semantics_ref':'packages/interaction/commands/src/index.ts:285-291 register commits into the live commands service'},
      'tool_mirror':{'mounted_by_profile_tools_plugin':'JS_TOOL_MIRROR_SERVICE_KEY' in src['factories'],'desktop_extracts_booted_tools':'get::<ToolRegistry>("tools")' in src['desktop'],'backend_uses_profile_tool_registry':'tools: profile.get::<ToolRegistry>("tools")' in backend,'production_model_turn_composition_receives_that_registry':'TurnCompositionServices::nvidia_nim_with_api_key_resolver(\n            tool_registry' in backend},
      'production_command_plane':{'commands_execute_backend_registration_present':cmd_execute_in_backend,'commands_execute_exact_production_grep_lines':len(greps['commands_execute_production_backend']['stdout'].splitlines()),'gpui_client_posts_commands_execute':'let endpoint = "commands/execute";' in src['gpui_remote'],'contract_declares_execute_not_composed':'commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**' in src['contract'],'backend_command_runtime_fresh':'command_runtime: Arc::new(CommandRuntime::new()),' in backend,'profile_command_service_extraction_match_count':len(extraction_matches),'commands_list_reads_backend_command_runtime':'encode(backend.command_runtime().list(Some(&scope)))' in backend,'command_list_test_asserts_only_array':'listed["result"]["value"].is_array()' in src['desktop_remote']},
      'plugin_manager_model_tool':{'factory_registered_in_desktop_boot':'@deepseek-ai/dsh-plugin-manager/tools' in src['runtime_boot'],'factory_registered_in_web_boot':'@deepseek-ai/dsh-plugin-manager/tools' in src['web_bin'],'authorization_trait_present':'pub trait PluginManagerAuthorization' in src['pm_tools'],'authorization_grep_files':auth_files,'authorization_provider_implementation_found':any(f!='rust/crates/boot/plugin-manager/src/units/u094c/tools.rs' for f in auth_files),'missing_authorization_returns_approval_unavailable':'let Some(authorization) = authorization else' in src['pm_tools'] and 'return Err(authorization_unavailable());' in src['pm_tools'],'oracle_authorization_ref':'packages/boot/plugin-manager/src/tools.ts:105-112'},
      'chat_command_visibility':{'correct_u126a_renderer_exists':'render_command_node_view' in src['commands_view'] and 'expanded && model.body.is_some()' in src['commands_view'],'render_command_node_view_reference_count':len(greps['render_command_node_view_references']['stdout'].splitlines()),'gpui_live_uses_u115a_render_row_with_interactions':'render_row_with_interactions(' in src['gpui_main'],'u115a_body_always_rendered_without_disclosure':'if let Some(body) = body {' in src['transcript'],'state_mapping_present':all(s in src['transcript'] for s in ['"running".into()','"ok".into()','"error".into()','text.contains(\'\\n\')'])},
      'line_refs':{
        'backend_fresh_command_runtime':line_of(backend,'command_runtime: Arc::new(CommandRuntime::new()),'),'backend_commands_list':line_of(backend,'register_unary(&mut dispatcher, "commands", "list"'),'backend_profile_tools':line_of(backend,'tools: profile.get::<ToolRegistry>("tools")'),'desktop_tools_extraction':line_of(src['desktop'],'get::<ToolRegistry>("tools")'),'runtime_boot_plugin_tool':line_of(src['runtime_boot'],'@deepseek-ai/dsh-plugin-manager/tools'),'pm_auth_absent_error':line_of(src['pm_tools'],'let Some(authorization) = authorization else'),'u115a_render_command':line_of(src['transcript'],'fn render_command_status_row'),'u115a_renderer_body':line_of(src['transcript'][src['transcript'].find('fn render_command_status_row'):],'if let Some(body) = body {') + line_of(src['transcript'],'fn render_command_status_row') - 1,'u126a_render_node':line_of(src['commands_view'],'pub fn render_command_node_view'),'gpui_live_row':line_of(src['gpui_main'],'render_row_with_interactions('),'gpui_execute_endpoint':line_of(src['gpui_remote'],'let endpoint = "commands/execute";')
      }
    }
    (OUT/'static-analysis.json').write_text(json.dumps(static,indent=2,sort_keys=True)+'\n')
    matrix=[
      {'surface':'booted-profile JS ctx.tools.register mirroring into model registry','candidate_static':'pass','classification':'fixed fleet45 PIR-D2','evidence':'ToolsPlugin mounts JS_TOOL_MIRROR; desktop extracts booted tools and backend TurnCompositionServices consumes that registry','runtime':'not-run-statically-decisive'},
      {'surface':'booted-profile JS ctx.commands.register capture/mirror machinery','candidate_static':'pass-internal','classification':'fixed-in-profile fleet45 PIR-D1 but masked by production integration defects','evidence':'JsCommandCapture/JsCommandMirror/invoke_command exist and CommandsPlugin mounts mirror','runtime':'not-run-statically-decisive'},
      {'surface':'commands/list production catalog reflects booted command registry','candidate_static':'fail','classification':'residual at 4e9cc501 (introduced in the 6839679c wave)','evidence':'BrowserBackend creates fresh empty CommandRuntime at backend.rs:2672; no production extraction of profile commands service; commands/list reads that detached runtime at backend.rs:5415','runtime':'not-run-statically-decisive'},
      {'surface':'commands/execute production endpoint','candidate_static':'fail','classification':'new regression versus fleet45 passing surface; in-candidate contract GPUI-BC-004','evidence':'GPUI posts commands/execute but no production backend registration exists; candidate contract explicitly says not composed','runtime':'not-run-statically-decisive'},
      {'surface':'plugin_manager model tool in active profile registry','candidate_static':'pass-registration','classification':'fixed fleet45 PIR-D3','evidence':'desktop runtime_boot.rs:449-452 and web dsh-web.rs:365-368 register PluginManagerToolNativeFactory','runtime':'not-run-statically-decisive'},
      {'surface':'plugin_manager authorization/approval behavior','candidate_static':'fail','classification':'residual fleet45 PIR-D4, now unmasked','evidence':'PluginManagerAuthorization exists only as trait/wrapper/consumption in u094c/tools.rs; absent service returns APPROVAL_UNAVAILABLE before even list actions','runtime':'not-run-statically-decisive'},
      {'surface':'pluginManager/* UI remote namespace','candidate_static':'pass','classification':'still-pass','evidence':'15 Rust METHODS exactly match oracle @Remote order','runtime':'not-run-statically-decisive'},
      {'surface':'chat-visible command lifecycle state mapping','candidate_static':'partial-pass','classification':'still-pass-for-state-mapping','evidence':'u115a fold maps missing outcome/success/failure to running/ok/error and extracts multiline body','runtime':'not-run-statically-decisive'},
      {'surface':'chat command multiline body disclosure/visual parity','candidate_static':'fail','classification':'residual fleet45 PIR-D5','evidence':'oracle body is collapsed DisclosureRow; correct u126a renderer is unreferenced; live GPUI uses u115a renderer that always prints body without icon/disclosure/shimmer semantics','runtime':'not-run-statically-decisive'},
    ]
    (OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
    (OUT/'COMMANDS_AND_TIMESTAMPS.txt').write_text('\n'.join([
      f'{generated} mkdir artifact directories',
      f'{utc()} python3 driver/generate_static_evidence.py',
      f'{utc()} git show/git grep exact candidate {COMMIT} inside extractor; oracle read at {static["oracle_commit"]}',
      f'{utc()} sha256/stat verification of /tmp/dshcentralrel-target/release/dsh and dsh-gpui inside extractor; no app process launched because command-plane defects are statically decisive',
    ])+'\n')
    print(json.dumps({'generated_at':generated,'static_analysis':str(OUT/'static-analysis.json')}))

if __name__=='__main__': main()
