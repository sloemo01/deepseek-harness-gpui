#!/usr/bin/env python3
"""Validation-only exact-candidate static evidence extractor for fleet51 lane plugin-invoke-registry-residual."""
import json, pathlib, re, subprocess
from datetime import datetime, timezone

OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/plugin-invoke-registry-residual')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
FLEET48='95f4830e7a686e3877023d3e25579d64674e42f2'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(args,cwd=None): return subprocess.run(args,cwd=cwd,text=True,capture_output=True)
def git_show(path):
    r=run(['git','-C',str(RUST),'show',f'{COMMIT}:{path}'])
    if r.returncode: raise RuntimeError(f'{path}: {r.stderr}')
    return r.stdout
def git_grep(pattern,paths):
    r=run(['git','-C',str(RUST),'grep','-n','-E',pattern,COMMIT,'--']+paths)
    return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
def oracle_text(path): return (ORACLE/path).read_text()
def oracle_commit(): return run(['git','-C',str(ORACLE),'rev-parse','HEAD']).stdout.strip()
def find_line(text,needle,default=None):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return default
def find_line_after(text,needle,after,default=None):
    for i,l in enumerate(text.splitlines(),1):
        if i >= after and needle in l: return i
    return default
def excerpt(name,source,ranges,origin):
    ls=source.splitlines(); out=[]
    for a,b in ranges:
        a=max(1,a); b=min(len(ls),b); out.append(f'--- {origin} lines {a}-{b}')
        out.extend(f'{n:5d}\t{ls[n-1]}' for n in range(a,b+1))
    (OUT/'excerpts'/name).write_text('\n'.join(out)+'\n')
def oracle_excerpt(name,path,ranges): excerpt(name,oracle_text(path),ranges,'oracle '+path)
def count(haystack,needle): return haystack.count(needle)
def boolstr(x): return bool(x)

def parse_oracle_catalog():
    specs=[
      ('packages/compaction/command-compact/src/index.ts','@deepseek-ai/dsh-command-compact'),
      ('packages/session-query/session-log-export/src/index.ts','@deepseek-ai/dsh-session-log-export'),
      ('packages/feedback/command-feedback/src/index.ts','@deepseek-ai/dsh-command-feedback'),
      ('packages/goal/command-goal/src/index.ts','@deepseek-ai/dsh-command-goal'),
      ('packages/interaction/permission-presets/src/index.ts','@deepseek-ai/dsh-permission-presets'),
      ('packages/plan/plan-mode/src/index.ts','@deepseek-ai/dsh-plan-mode'),
    ]
    rows=[]
    for path,definition_id in specs:
        text=oracle_text(path)
        # Locate the registration call containing the exact definition id, not
        # the type-only import occurrence near the top of the module.
        pos=-1
        for reg in re.finditer(r'commands\.register\s*\(', text):
            probe=text.find(definition_id, reg.end(), reg.end()+1200)
            if probe >= 0:
                pos=probe
                break
        if pos < 0: raise RuntimeError(f'missing registration for {definition_id} in {path}')
        window=text[pos:pos+1200]
        def mstr(key):
            m=re.search(rf'\b{key}:\s*[\'"]([^\'"]+)[\'"]',window)
            return m.group(1) if m else None
        name=mstr('name'); description=mstr('description')
        input_obj=None
        im=re.search(r'input:\s*\{([^}]*)\}',window,re.S)
        if im:
            hint=re.search(r'hint:\s*[\'"]([^\'"]+)[\'"]',im.group(1))
            att=re.search(r'attachments:\s*(true|false)',im.group(1))
            input_obj={'hint':hint.group(1) if hint else None,'attachments':(att.group(1)=='true') if att else False}
        rec=re.search(r'recordInput:\s*(true|false)',window)
        rows.append({'definition_id':definition_id,'name':name,'description':description,'input':input_obj,'record_input':(rec.group(1)=='true') if rec else None,'oracle_ref':path,'oracle_line':text[:pos].count('\n')+1})
    return rows

def main():
    (OUT/'excerpts').mkdir(parents=True,exist_ok=True); (OUT/'logs').mkdir(parents=True,exist_ok=True)
    files={
      'backend':'rust/apps/web/src/backend.rs',
      'command_plane':'rust/apps/web/src/command_plane.rs',
      'desktop':'rust/apps/dsh/src/desktop.rs',
      'desktop_remote':'rust/apps/dsh/src/desktop_remote.rs',
      'runtime_boot':'rust/apps/dsh/src/runtime_boot.rs',
      'factories':'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
      'inventory':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
      'js_bridge':'rust/crates/cordis/src/js_bridge/mod.rs',
      'command_mirror':'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',
      'command_runtime':'rust/crates/interaction/commands/src/units/u007c/runtime.rs',
      'tool_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs',
      'plugin_tools':'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs',
      'plugin_manager':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',
      'composer':'rust/crates/api/session-controller/src/units/u002/composer.rs',
      'transcript':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
      'commands_view':'rust/crates/client/ui-chat/src/units/u126a/commands.rs',
      'gpui_main':'rust/apps/dsh-gpui/src/main.rs',
      'gpui_remote':'rust/apps/dsh-gpui/src/remote.rs',
      'validation_doc':'rust/migration/validation/gpui-desktop-backend-contract.md',
    }
    src={k:git_show(p) for k,p in files.items()}

    # Exact candidate excerpts: source of truth is `git show <candidate>:path`.
    excerpt('candidate_backend_composition.txt',src['backend'],[(1774,1812),(1969,1990),(2129,2178),(2464,2562),(2574,2582),(2632,2636),(5060,5073)],'candidate '+files['backend'])
    excerpt('candidate_desktop_composition.txt',src['desktop'],[(166,193),(210,232)],'candidate '+files['desktop'])
    excerpt('candidate_desktop_remote.txt',src['desktop_remote'],[(748,823),(2306,2374),(2376,2433)],'candidate '+files['desktop_remote'])
    excerpt('candidate_profile_boot.txt',src['runtime_boot'],[(1047,1057),(1089,1162)],'candidate '+files['runtime_boot'])
    excerpt('candidate_profile_registries.txt',src['factories'],[(955,1000),(1413,1435)],'candidate '+files['factories'])
    excerpt('candidate_legacy_command_admission.txt',src['inventory'],[(342,357),(478,485)],'candidate '+files['inventory'])
    excerpt('candidate_js_capture_and_mirror.txt',src['js_bridge'],[(50,91),(433,468),(1455,1495)],'candidate '+files['js_bridge'])
    excerpt('candidate_command_mirror.txt',src['command_mirror'],[(31,52),(133,168)],'candidate '+files['command_mirror'])
    excerpt('candidate_command_runtime_execute.txt',src['command_runtime'],[(605,641),(663,680),(727,750)],'candidate '+files['command_runtime'])
    excerpt('candidate_tool_mirror.txt',src['tool_mirror'],[(1,13),(34,76),(122,150)],'candidate '+files['tool_mirror'])
    excerpt('candidate_plugin_manager_tool.txt',src['plugin_tools'],[(377,407),(445,486),(488,556)],'candidate '+files['plugin_tools'])
    excerpt('candidate_plugin_manager_remote_methods.txt',src['plugin_manager'],[(2397,2413)],'candidate '+files['plugin_manager'])
    excerpt('candidate_turn_composer_tools.txt',src['composer'],[(2176,2198),(2265,2285)],'candidate '+files['composer'])
    live=find_line(src['transcript'],'fn render_command_status_row') or 1147
    row=find_line_after(src['transcript'],'Row::Command {',1800) or 2000
    excerpt('candidate_chat_command_live.txt',src['transcript'],[(337,390),(live,live+52),(row,row+12)],'candidate '+files['transcript'])
    excerpt('candidate_chat_command_correct_unused.txt',src['commands_view'],[(59,178),(180,230),(371,390)],'candidate '+files['commands_view'])
    excerpt('candidate_gpui_command_client.txt',src['gpui_remote'],[(330,392)],'candidate '+files['gpui_remote'])
    ensure_catalog=find_line(src['gpui_main'],'fn ensure_command_catalog') or 12200
    execute_line=find_line(src['gpui_main'],'fn execute_command_line') or 12295
    menu_commands=find_line(src['gpui_main'],'if !loading && commands.is_empty()') or 19140
    excerpt('candidate_gpui_command_invocation.txt',src['gpui_main'],[(ensure_catalog,ensure_catalog+39),(execute_line,execute_line+22),(menu_commands-28,menu_commands+6)],'candidate '+files['gpui_main'])
    rr=find_line_after(src['gpui_main'],'render_row_with_interactions(',1000) or 19978
    excerpt('candidate_gpui_live_row_wiring.txt',src['gpui_main'],[(109,113),(rr-8,rr+12)],'candidate '+files['gpui_main'])
    excerpt('candidate_backend_contract_note.txt',src['validation_doc'],[(30,36),(60,66)],'candidate '+files['validation_doc'])

    # Oracle excerpts.
    oracle_excerpt('oracle_commands_runtime.txt','packages/interaction/commands/src/index.ts',[(258,320),(332,430)])
    oracle_excerpt('oracle_plugin_manager_tool.txt','packages/boot/plugin-manager/src/tools.ts',[(90,164)])
    oracle_excerpt('oracle_core_tools_registry.txt','packages/core/tools/src/index.ts',[(111,153)])
    oracle_excerpt('oracle_standard_preset_plugins.txt','packages/bundle/web-app/presets/standard.patch.yml',[(21,29),(47,59),(72,83),(128,136)])
    oracle_excerpt('oracle_chat_command.txt','packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx',[(12,28)])
    with (OUT/'excerpts'/'oracle_chat_command.txt').open('a') as f:
        for path,ranges in [('packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx',[(19,58)]),('packages/client/ui-primitives/src/DisclosureRow.tsx',[(43,122)])]:
            ls=oracle_text(path).splitlines()
            for a,b in ranges:
                f.write(f'--- oracle {path} lines {a}-{b}\n')
                for n in range(a,min(b,len(ls))+1): f.write(f'{n:5d}\t{ls[n-1]}\n')
    with (OUT/'excerpts'/'oracle_first_party_command_registrations.txt').open('w') as f:
        for path,ranges in [
          ('packages/compaction/command-compact/src/index.ts',[(98,108)]),
          ('packages/session-query/session-log-export/src/index.ts',[(80,88)]),
          ('packages/feedback/command-feedback/src/index.ts',[(118,127)]),
          ('packages/goal/command-goal/src/index.ts',[(191,199)]),
          ('packages/interaction/permission-presets/src/index.ts',[(259,275)]),
          ('packages/plan/plan-mode/src/index.ts',[(248,255)])]:
            ls=oracle_text(path).splitlines()
            for a,b in ranges:
                f.write(f'--- oracle {path} lines {a}-{b}\n')
                for n in range(a,min(b,len(ls))+1): f.write(f'{n:5d}\t{ls[n-1]}\n')

    greps={
      'commands_execute_exact_in_backend':git_grep('commands/execute',['rust/apps/web/src/backend.rs']),
      'commands_execute_register_shape':git_grep('register_unary.*commands.*execute|commands.*execute',['rust/apps/web/src','rust/apps/dsh/src']),
      'command_runtime_creation_and_registration_in_host':git_grep('CommandRuntime::new\\(\\)|command_runtime.*register|command_runtime\\(\\)\\.register',['rust/apps/web/src','rust/apps/dsh/src']),
      'plugin_manager_model_tool_in_active_backend':git_grep('PluginManagerTool|tool-plugin-manager|plugin_manager_tool_definition',['rust/apps/web','rust/crates/api/session-controller','rust/crates/core/tools']),
      'plugin_manager_tool_factory_in_profile_boot':git_grep('PluginManagerToolNativeFactory|tool-plugin-manager',['rust/apps/dsh/src','rust/crates/boot/plugin-manager']),
      'plugin_manager_authorization':git_grep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization',['rust/**/*.rs']),
      'render_command_node_view_references':git_grep('render_command_node_view',['rust/crates/client/ui-chat/src','rust/apps/dsh-gpui/src']),
      'mirror_service_wiring':git_grep('JS_COMMAND_MIRROR_SERVICE_KEY|JS_TOOL_MIRROR_SERVICE_KEY|CommandRuntimeMirror|ToolRegistryMirror',['rust/crates/boot/app-boot/src','rust/crates/cordis/src/js_bridge','rust/crates/interaction/commands/src','rust/crates/core/tools/src']),
    }
    (OUT/'mechanical-grep.txt').write_text('\n\n'.join(f'## {n}\ncommand: git grep -n -E {g["pattern"]!r} {COMMIT} -- {" ".join(g["paths"])}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}' for n,g in greps.items()))

    mm=re.search(r'pub const METHODS: \[&\'static str; 15\] = \[(.*?)\];',src['plugin_manager'],re.S)
    rust_methods=re.findall(r'"([^"]+)"',mm.group(1)) if mm else []
    oracle_methods=[]; oracle_method_lines={}; ol=oracle_text('packages/boot/plugin-manager/src/index.ts').splitlines()
    for i,l in enumerate(ol):
        if l.strip()=='@Remote' and i+1<len(ol):
            m=re.search(r'(?:async\s+)?([A-Za-z0-9_]+)\s*\(',ol[i+1].strip())
            if m: oracle_methods.append(m.group(1)); oracle_method_lines[m.group(1)]=i+2
    oracle_catalog=parse_oracle_catalog()
    candidate_catalog=[]
    diff48=run(['git','-C',str(RUST),'diff','--name-only',FLEET48,COMMIT,'--','rust/crates/cordis','rust/crates/interaction/commands','rust/crates/boot/plugin-manager','rust/crates/boot/app-boot','rust/apps/web/src','rust/apps/dsh/src','rust/crates/client/ui-chat','rust/apps/dsh-gpui/src'])
    (OUT/'fleet48-to-candidate-relevant-files.txt').write_text(diff48.stdout)

    backend_opts=src['backend'][src['backend'].find('pub struct BrowserBackendOptions'):src['backend'].find('impl Default for BrowserBackendOptions')]
    active_tool_grep=greps['plugin_manager_model_tool_in_active_backend']['stdout']
    authorization_lines=greps['plugin_manager_authorization']['stdout'].splitlines()
    live_fn=src['transcript'][src['transcript'].find('fn render_command_status_row'):src['transcript'].find('/// Render a projected automatic compaction row')]
    static={
      'generated_at':utc(),'candidate_commit':COMMIT,'fleet45_candidate_commit':FLEET45,'fleet48_candidate_commit':FLEET48,'oracle_commit':oracle_commit(),
      'runtime_manifest_path':'/Users/devin/dsh-fleet51-runtime/build-manifest.json','runtime_manifest_present_at_static_generation':pathlib.Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json').exists(),
      'relevant_files_changed_since_fleet48':diff48.stdout.splitlines(),
      'commands_endpoint_facts':{
        'commands_list_registered_in_backend': 'register_unary(&mut dispatcher, "commands", "list"' in src['backend'],
        'commands_list_line':find_line(src['backend'],'"commands", "list"'),
        'commands_execute_string_occurrences_in_backend':count(src['backend'],'commands/execute'),
        'commands_execute_registered_in_backend': bool(re.search(r'register_unary(?:_void)?\([^;]*"commands"[^;]*"execute"',src['backend'],re.S)),
        'native_command_runtime_execute_exists': 'pub async fn execute(' in src['command_runtime'],
        'native_command_runtime_execute_line':find_line(src['command_runtime'],'pub async fn execute('),
        'gpui_client_posts_commands_execute':'let endpoint = "commands/execute";' in src['gpui_remote'],
        'gpui_client_posts_commands_execute_line':find_line(src['gpui_remote'],'let endpoint = "commands/execute";'),
        'validation_doc_explicitly_says_execute_not_composed':'`commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**' in src['validation_doc'],
        'validation_doc_execute_line':find_line(src['validation_doc'],'is consumed by the shell but is **not composed**'),
      },
      'command_registry_facts':{
        'backend_creates_fresh_command_runtime':'command_runtime: Arc::new(CommandRuntime::new())' in src['backend'],
        'backend_command_runtime_line':find_line(src['backend'],'command_runtime: Arc::new(CommandRuntime::new())'),
        'backend_command_registration_call_count':len(re.findall(r'command_runtime(?:\(\))?\.register\(',src['backend'])),
        'browser_backend_options_has_external_command_runtime_field':'command_runtime' in backend_opts,
        'desktop_extracts_commands_service':'CommandRuntime' in src['desktop'] or '"commands"' in src['desktop'],
        'desktop_remote_passes_default_backend_options_except_manager':'..dsh_app_web::backend::BrowserBackendOptions::default()' in src['desktop_remote'],
        'profile_commands_plugin_installs_js_mirror':'JS_COMMAND_MIRROR_SERVICE_KEY' in src['factories'],
        'legacy_first_party_command_plugins_admitted':all(x in src['inventory'] for x in ['@deepseek-ai/dsh-command-compact','@deepseek-ai/dsh-command-feedback','@deepseek-ai/dsh-command-goal','@deepseek-ai/dsh-permission-presets','@deepseek-ai/dsh-plan-mode']),
        'oracle_catalog_rows':oracle_catalog,
        'candidate_production_host_catalog_rows_statically_reachable':candidate_catalog,
      },
      'tool_registry_facts':{
        'backend_creates_fresh_tool_registry':'let tool_registry = Arc::new(ToolRegistry::new());' in src['backend'],
        'backend_tool_registry_line':find_line(src['backend'],'let tool_registry = Arc::new(ToolRegistry::new());'),
        'backend_registers_native_bash_only_directly':'register_native_bash_tool(&tool_registry)' in src['backend'],
        'browser_backend_options_has_external_tool_registry_field':'tool_registry' in backend_opts,
        'browser_backend_default_legacy_tools_none':'legacy_tools: None' in src['backend'],
        'desktop_extracts_tools_service':'ToolRegistry' in src['desktop'] or '"tools"' in src['desktop'],
        'profile_tools_plugin_installs_js_mirror':'JS_TOOL_MIRROR_SERVICE_KEY' in src['factories'],
        'turn_composer_consumes_backend_registry':'CanonicalToolResolver::new' in src['composer'] and 'services.tool_registry' in src['composer'],
        'active_backend_plugin_manager_tool_mentions':len(active_tool_grep.splitlines()),
        'profile_boot_registers_plugin_manager_tool_factory':'PluginManagerToolNativeFactory' in src['runtime_boot'],
      },
      'plugin_manager_authorization_facts':{
        'grep_files':sorted({line.split(':',2)[1] if line.startswith(COMMIT+':') else line.split(':',1)[0] for line in authorization_lines}),
        'only_declared_in_plugin_tools_rs':all('rust/crates/boot/plugin-manager/src/units/u094c/tools.rs' in line for line in authorization_lines),
        'execution_fails_when_absent':'let Some(authorization) = authorization else' in src['plugin_tools'] and 'authorization_unavailable()' in src['plugin_tools'],
      },
      'plugin_manager_remote_method_comparison':{'rust_methods':rust_methods,'oracle_methods':oracle_methods,'oracle_method_lines':oracle_method_lines,'exact_order_equal':rust_methods==oracle_methods,'rust_ref':'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2397-2413','oracle_ref':'packages/boot/plugin-manager/src/index.ts @Remote methods'},
      'chat_command_visibility':{
        'candidate_fold_has_correct_state_mapping':all(s in src['transcript'] for s in ['"running".into()','"ok".into()','"error".into()','text.contains(\'\\n\')']),
        'correct_u126a_renderer_exists':'render_command_node_view' in src['commands_view'] and 'expanded && model.body.is_some()' in src['commands_view'],
        'render_command_node_view_reference_count':len(greps['render_command_node_view_references']['stdout'].splitlines()),
        'gpui_live_uses_u115a_render_row_with_interactions':'render_row_with_interactions(' in src['gpui_main'],
        'u115a_body_always_rendered_without_disclosure':'if let Some(body) = body {' in live_fn and 'expanded &&' not in live_fn,
        'u115a_has_chevron_or_command_icon_in_live_renderer':'chevron' in live_fn or 'api-outline' in live_fn,
      }
    }
    (OUT/'static-analysis.json').write_text(json.dumps(static,indent=2,sort_keys=True)+'\n')

    matrix=[
      {'id':'PIR-P1','surface':'commands/list desktop host endpoint existence','candidate_static':'pass','classification':'still-fixed endpoint registration','evidence':'backend.rs registers commands/list at exact candidate line %s; desktop_remote.rs:806-821 derives owner routes from dispatcher inventory and pins it in tests lines 2311-2313/2376-2433.'%find_line(src['backend'],'"commands", "list"'),'runtime':'runtime_pending_lock'},
      {'id':'PIR-D1','surface':'commands/list effective catalog contents','candidate_static':'fail','classification':'residual fleet45 PIR-D1 plus first-party catalog regression','evidence':'backend.rs:%s creates a fresh empty CommandRuntime; no backend registration call exists; BrowserBackendOptions has no command-runtime injection; desktop.rs extracts pluginManager but not commands. The booted profile mirror registers into a different profile-owned runtime.'%find_line(src['backend'],'command_runtime: Arc::new(CommandRuntime::new())'),'runtime':'not-needed-for-statically-empty-registry; runtime runtime_pending_lock'},
      {'id':'PIR-N2','surface':'commands/execute desktop host endpoint / slash invocation','candidate_static':'fail','classification':'new regression relative fleet48 pass; documented residual GPUI-BC-004 at candidate','evidence':'zero occurrences of commands/execute in backend.rs and no registration; GPUI remote.rs:350 posts commands/execute; validation doc line %s explicitly says it is not composed.'%find_line(src['validation_doc'],'is consumed by the shell but is **not composed**'),'runtime':'not-needed-for-absent-endpoint; runtime runtime_pending_lock'},
      {'id':'PIR-N1','surface':'first-party command registry/catalog composition','candidate_static':'fail','classification':'changed/regressed: fleet48 handwritten catalog exact pass removed with command_handlers.rs','evidence':'oracle registrations require compact/export/feedback/goal/permission/plan rows; candidate production backend statically has zero registrations because command_handlers.rs was deleted and no replacement registration path reaches backend command_runtime.','runtime':'runtime_pending_lock'},
      {'id':'PIR-D2','surface':'installed/legacy plugin ctx.tools.register reaching production model registry','candidate_static':'fail','classification':'residual fleet45 PIR-D2','evidence':'profile ToolsPlugin mirror exists, but backend.rs:%s creates a fresh ToolRegistry for model turns; BrowserBackendOptions cannot inject the booted registry; desktop_remote default legacy_tools None; desktop extracts no tools service; composer consumes services.tool_registry.'%find_line(src['backend'],'let tool_registry = Arc::new(ToolRegistry::new());'),'runtime':'not-viable-without-production-wiring'},
      {'id':'PIR-D3','surface':'plugin_manager model tool in active GPUI model registry','candidate_static':'fail','classification':'residual fleet45 PIR-D3, changed implementation','evidence':'runtime_boot.rs now registers PluginManagerToolNativeFactory into the booted profile, but zero PluginManagerTool/tool-plugin-manager references occur in the active web backend/session-controller/core-tools composition; backend model registry receives bash plus optional legacy_tools only.','runtime':'statically-decisive'},
      {'id':'PIR-D4','surface':'plugin_manager authorization adapter','candidate_static':'fail','classification':'residual fleet45 PIR-D4','evidence':'PluginManagerAuthorization occurs only in u094c/tools.rs as trait/wrapper/key/consumption; no implementation/provider exists in rust/, and execution returns APPROVAL_UNAVAILABLE when absent.','runtime':'masked-by-active-registry-absence'},
      {'id':'PIR-P2','surface':'pluginManager/* UI remote namespace','candidate_static':'pass' if rust_methods==oracle_methods else 'fail','classification':'still-pass' if rust_methods==oracle_methods else 'changed','evidence':'15 oracle @Remote method names exact-order comparison in static-analysis.json.','runtime':'runtime_pending_lock'},
      {'id':'PIR-P3','surface':'chat-visible command lifecycle state mapping','candidate_static':'partial-pass','classification':'still-pass-for-state-mapping','evidence':'u115a fold maps absent/success/failure outcome to running/ok/error and carries multiline body at candidate transcript.rs:337-390.','runtime':'runtime_pending_lock'},
      {'id':'PIR-D5','surface':'chat command multiline body disclosure/visual parity','candidate_static':'fail','classification':'residual fleet45 PIR-D5','evidence':'correct u126a renderer exists but render_command_node_view has only its definition reference; live GPUI path uses u115a render_command_status_row, which appends body unconditionally with no expanded state, chevron, command icon, or disclosure interaction.','runtime':'runtime_pending_lock'},
    ]
    (OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
    cmds=[
      f'git -C {RUST} show {COMMIT}:<path>  # exact candidate source for every candidate excerpt',
      f'git -C {RUST} grep -n -E <pattern> {COMMIT} -- <paths>  # mechanical-grep.txt',
      f'git -C {RUST} diff --name-only {FLEET48} {COMMIT} -- <relevant paths>',
      f'git -C {ORACLE} rev-parse HEAD',
    ]
    (OUT/'logs'/'exact-commands.txt').write_text('\n'.join(cmds)+'\n')
    print(json.dumps({'generated_at':static['generated_at'],'remote_exact':rust_methods==oracle_methods,'defect_rows':sum(1 for row in matrix if row['candidate_static']=='fail')}))
if __name__=='__main__': main()
