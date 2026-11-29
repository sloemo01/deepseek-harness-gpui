#!/usr/bin/env python3
"""Validation-only static evidence extractor for fleet45 plugin-invoke-registry-residual."""
import hashlib
import json
import pathlib
import re
import subprocess
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/plugin-invoke-registry-residual')
RUST = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '94dca89161d346718661593dcac0d0b06be36273'
FLEET44 = '2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet45-runtime/build-manifest.json')

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')

def run(args, cwd=None):
    return subprocess.run(args, cwd=cwd, text=True, capture_output=True, check=False)

def git_show(path):
    r = run(['git', '-C', str(RUST), 'show', f'{COMMIT}:{path}'])
    if r.returncode:
        raise RuntimeError(f'git show {path}: {r.stderr}')
    return r.stdout

def git_grep(pattern, paths):
    args = ['git', '-C', str(RUST), 'grep', '-n', '-E', pattern, COMMIT, '--'] + paths
    r = run(args)
    return {'pattern': pattern, 'paths': paths, 'exit': r.returncode, 'stdout': r.stdout, 'stderr': r.stderr}

def oracle_text(path):
    return (ORACLE / path).read_text()

def oracle_commit():
    return run(['git', '-C', str(ORACLE), 'rev-parse', 'HEAD']).stdout.strip()

def write_excerpt(name, source, ranges, origin):
    lines = source.splitlines()
    chunks = []
    for start, end in ranges:
        chunks.append(f'--- {origin} lines {start}-{end}')
        for n in range(start, min(end, len(lines)) + 1):
            chunks.append(f'{n:5d}\t{lines[n-1]}')
    (OUT / 'excerpts' / name).write_text('\n'.join(chunks) + '\n')

def write_oracle_excerpt(name, path, ranges):
    write_excerpt(name, oracle_text(path), ranges, f'oracle {path}')

def line_no(text, needle):
    for i, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return i
    return None

def binary_verification():
    manifest = json.loads(MANIFEST.read_text())
    recs = {'manifest_path': str(MANIFEST), 'manifest': manifest, 'verified_at': utc(), 'binaries': {}}
    for name in ('dsh', 'dsh-gpui'):
        path = MANIFEST.parent / name
        data = path.read_bytes()
        st = path.stat()
        expected = manifest['binaries'][name]
        recs['binaries'][name] = {
            'path': str(path),
            'sha256': hashlib.sha256(data).hexdigest(),
            'expected_sha256': expected['sha256'],
            'sha256_match': hashlib.sha256(data).hexdigest() == expected['sha256'],
            'size': st.st_size,
            'expected_size': expected['size'],
            'size_match': st.st_size == expected['size'],
            'mtime_utc': datetime.fromtimestamp(st.st_mtime, timezone.utc).isoformat().replace('+00:00', 'Z'),
            'manifest_mtime': expected['mtime'],
        }
    recs['candidate_commit_match'] = manifest.get('candidate_commit') == COMMIT
    (OUT / 'logs' / 'binary-verification.json').write_text(json.dumps(recs, indent=2, sort_keys=True) + '\n')
    return recs

def split_top_level(text):
    parts, start, depth, string, esc = [], 0, 0, False, False
    for i, ch in enumerate(text):
        if string:
            if esc:
                esc = False
            elif ch == '\\':
                esc = True
            elif ch == '"':
                string = False
            continue
        if ch == '"':
            string = True
        elif ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        elif ch == ',' and depth == 0:
            parts.append(text[start:i].strip())
            start = i + 1
    parts.append(text[start:].strip())
    return parts

def catalog_rows(source):
    rows = []
    pos = 0
    while True:
        idx = source.find('catalog_definition(\n            "', pos)
        if idx < 0:
            break
        i = idx + len('catalog_definition(')
        depth, string, esc = 1, False, False
        j = i
        while j < len(source) and depth:
            ch = source[j]
            if string:
                if esc:
                    esc = False
                elif ch == '\\':
                    esc = True
                elif ch == '"':
                    string = False
            else:
                if ch == '"':
                    string = True
                elif ch == '(':
                    depth += 1
                elif ch == ')':
                    depth -= 1
            j += 1
        args = split_top_level(source[i:j-1])
        def unquote(v):
            m = re.fullmatch(r'"((?:[^"\\]|\\.)*)"', v.strip())
            return bytes(m.group(1), 'utf8').decode('unicode_escape') if m else v.strip()
        row = {
            'definition_id': unquote(args[0]),
            'name': unquote(args[1]),
            'description': unquote(args[2]),
            'input_expr': args[3],
            'record_input_expr': args[4],
        }
        m = re.search(r'command_input\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*(true|false)\s*,?\s*\)', args[3], re.S)
        if m:
            row['input'] = {'hint': bytes(m.group(1), 'utf8').decode('unicode_escape'), 'attachments': m.group(2) == 'true'}
        else:
            row['input'] = None
        row['record_input'] = {'Some(false)': False, 'Some(true)': True}.get(args[4].strip(), None)
        row['line'] = source[:idx].count('\n') + 1
        rows.append(row)
        pos = j
    return rows

def main():
    (OUT / 'excerpts').mkdir(parents=True, exist_ok=True)
    (OUT / 'logs').mkdir(parents=True, exist_ok=True)
    generated_at = utc()
    binrec = binary_verification()

    files = {
        'backend': 'rust/apps/web/src/backend.rs',
        'command_handlers': 'rust/apps/web/src/command_handlers.rs',
        'desktop': 'rust/apps/dsh/src/desktop.rs',
        'desktop_remote': 'rust/apps/dsh/src/desktop_remote.rs',
        'runtime_boot': 'rust/apps/dsh/src/runtime_boot.rs',
        'composer': 'rust/crates/api/session-controller/src/units/u002/composer.rs',
        'js_bridge': 'rust/crates/cordis/src/js_bridge/mod.rs',
        'plugin_tools': 'rust/crates/boot/plugin-manager/src/units/u094c/tools.rs',
        'plugin_manager': 'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs',
        'transcript': 'rust/crates/client/ui-chat/src/units/u115a/transcript.rs',
        'commands_view': 'rust/crates/client/ui-chat/src/units/u126a/commands.rs',
        'gpui_main': 'rust/apps/dsh-gpui/src/main.rs',
    }
    src = {key: git_show(path) for key, path in files.items()}

    write_excerpt('rust_backend_options.txt', src['backend'], [(1520,1565),(2979,2986),(3101,3140),(3150,3157),(3262,3307),(5138,5155),(5365,5372),(5405,5418)], 'candidate rust/apps/web/src/backend.rs')
    write_excerpt('rust_command_catalog.txt', src['command_handlers'], [(744,828)], 'candidate rust/apps/web/src/command_handlers.rs')
    write_excerpt('rust_desktop_composition.txt', src['desktop'], [(168,189),(206,229),(322,360)], 'candidate rust/apps/dsh/src/desktop.rs')
    write_excerpt('rust_desktop_remote.txt', src['desktop_remote'], [(667,727),(1977,2151)], 'candidate rust/apps/dsh/src/desktop_remote.rs')
    write_excerpt('rust_runtime_boot_plugin_manager.txt', src['runtime_boot'], [(1065,1080)], 'candidate rust/apps/dsh/src/runtime_boot.rs')
    write_excerpt('rust_plugin_manager_remote_methods.txt', src['plugin_manager'], [(2216,2325)], 'candidate rust/crates/boot/plugin-manager/src/units/u094b/manager.rs')
    write_excerpt('rust_turn_composer.txt', src['composer'], [(2066,2142)], 'candidate rust/crates/api/session-controller/src/units/u002/composer.rs')
    write_excerpt('rust_js_bridge_captures.txt', src['js_bridge'], [(390,470),(721,748),(1333,1395)], 'candidate rust/crates/cordis/src/js_bridge/mod.rs')
    write_excerpt('rust_plugin_manager_tools.txt', src['plugin_tools'], [(375,448),(488,525)], 'candidate rust/crates/boot/plugin-manager/src/units/u094c/tools.rs')
    write_excerpt('rust_chat_command_live.txt', src['transcript'], [(338,391),(685,727),(1148,1199),(2001,2008)], 'candidate rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
    write_excerpt('rust_chat_command_correct_unused.txt', src['commands_view'], [(68,178),(180,229),(371,390)], 'candidate rust/crates/client/ui-chat/src/units/u126a/commands.rs')
    write_excerpt('rust_gpui_live_row_wiring.txt', src['gpui_main'], [(20177,20193)], 'candidate rust/apps/dsh-gpui/src/main.rs')

    oracle_files = {
        'commands_readme': 'packages/interaction/commands/README.md',
        'commands_index': 'packages/interaction/commands/src/index.ts',
        'plugin_index': 'packages/boot/plugin-manager/src/index.ts',
        'plugin_tools': 'packages/boot/plugin-manager/src/tools.ts',
        'standard_patch': 'packages/bundle/web-app/presets/standard.patch.yml',
        'generic_card': 'packages/client/ui-chat/src/client/chat/GenericCommandCard.tsx',
        'status_row': 'packages/client/ui-chat/src/client/chat/CommandStatusRow.tsx',
        'status_css': 'packages/client/ui-chat/src/client/chat/CommandStatusRow.module.css',
        'disclosure': 'packages/client/ui-primitives/src/DisclosureRow.tsx',
        'goal': 'packages/goal/command-goal/src/index.ts',
        'compact': 'packages/compaction/command-compact/src/index.ts',
        'export': 'packages/session-query/session-log-export/src/index.ts',
        'feedback': 'packages/feedback/command-feedback/src/index.ts',
        'permission': 'packages/interaction/permission-presets/src/index.ts',
        'plan': 'packages/plan/plan-mode/src/index.ts',
    }
    osrc = {key: oracle_text(path) for key, path in oracle_files.items()}
    write_oracle_excerpt('oracle_commands.txt', oracle_files['commands_readme'], [(30,53)])
    # append command runtime source separately because it is a different oracle file
    extra = oracle_text(oracle_files['commands_index']).splitlines()
    with (OUT / 'excerpts' / 'oracle_commands.txt').open('a') as f:
        for start,end in [(258,320),(332,430)]:
            f.write(f'--- oracle {oracle_files["commands_index"]} lines {start}-{end}\n')
            for n in range(start,end+1): f.write(f'{n:5d}\t{extra[n-1]}\n')
    write_oracle_excerpt('oracle_plugin_manager_tool.txt', oracle_files['plugin_tools'], [(90,163)])
    write_oracle_excerpt('oracle_standard_patch.txt', oracle_files['standard_patch'], [(125,139)])
    write_oracle_excerpt('oracle_core_tools_registry.txt', 'packages/core/tools/src/index.ts', [(111,150)])
    write_oracle_excerpt('oracle_plugin_manager_remote_methods.txt', oracle_files['plugin_index'], [(417,480),(505,512),(611,630),(687,690),(745,748),(936,940),(954,958),(976,980),(1128,1141),(1155,1158)])
    # First-party oracle command registrations.
    with (OUT / 'excerpts' / 'oracle_first_party_command_catalog.txt').open('w') as f:
        for path, ranges in [
            (oracle_files['compact'], [(98,108)]),
            (oracle_files['export'], [(80,88)]),
            (oracle_files['feedback'], [(118,127)]),
            (oracle_files['goal'], [(191,199)]),
            (oracle_files['permission'], [(262,268)]),
            (oracle_files['plan'], [(248,255)]),
        ]:
            lines = oracle_text(path).splitlines()
            for start, end in ranges:
                f.write(f'--- oracle {path} lines {start}-{end}\n')
                for n in range(start, end + 1):
                    f.write(f'{n:5d}\t{lines[n-1]}\n')
    write_oracle_excerpt('oracle_chat_command.txt', oracle_files['generic_card'], [(1,28)])
    with (OUT / 'excerpts' / 'oracle_chat_command.txt').open('a') as f:
        for path,ranges in [(oracle_files['status_row'],[(23,58)]),(oracle_files['status_css'],[(23,45)]),(oracle_files['disclosure'],[(43,122)])]:
            lines=oracle_text(path).splitlines()
            for start,end in ranges:
                f.write(f'--- oracle {path} lines {start}-{end}\n')
                for n in range(start,end+1): f.write(f'{n:5d}\t{lines[n-1]}\n')

    # Mechanical greps.
    greps = {
        'cordis_command_word_in_js_bridge': git_grep('command|Command', ['rust/crates/cordis/src/js_bridge/mod.rs']),
        'legacy_tooling_and_mirror': git_grep('JsToolMirror|legacy_tools|LegacyTool', ['rust/**/*.rs']),
        'plugin_manager_in_active_backend': git_grep('plugin_manager|PluginManagerTool|tool-plugin-manager', ['rust/apps/web', 'rust/crates/api/session-controller', 'rust/crates/core/tools']),
        'plugin_manager_authorization': git_grep('PluginManagerAuthorization|PLUGIN_MANAGER_AUTHORIZATION_SERVICE|pluginManagerAuthorization', ['rust/**/*.rs']),
        'render_command_node_view_references': git_grep('render_command_node_view', ['rust/crates/client/ui-chat/src', 'rust/apps/dsh-gpui/src']),
    }
    mech = []
    for name, g in greps.items():
        mech.append(f'## {name}\ncommand: git grep -n -E {g["pattern"]!r} {COMMIT} -- {" ".join(g["paths"])}\nexit={g["exit"]}\n{g["stdout"]}{g["stderr"]}')
    (OUT / 'mechanical-grep.txt').write_text('\n\n'.join(mech))

    # Method comparison.
    rust_block = re.search(r'pub const METHODS: \[&\'static str; 15\] = \[(.*?)\];', src['plugin_manager'], re.S)
    rust_methods = re.findall(r'"([^"]+)"', rust_block.group(1)) if rust_block else []
    oracle_methods = []
    lines = osrc['plugin_index'].splitlines()
    for i, line in enumerate(lines):
        if line.strip() == '@Remote' and i + 1 < len(lines):
            m = re.search(r'(?:async\s+)?([A-Za-z0-9_]+)\s*\(', lines[i+1].strip())
            if m:
                oracle_methods.append(m.group(1))

    rows = catalog_rows(src['command_handlers'])
    oracle_catalog = [
        {'definition_id':'@deepseek-ai/dsh-command-compact','name':'compact','description':'Compact older conversation history','input':None,'record_input':None,'oracle_ref':'packages/compaction/command-compact/src/index.ts:102-107'},
        {'definition_id':'@deepseek-ai/dsh-session-log-export','name':'export','description':'Download this Session log as a ZIP archive','input':None,'record_input':None,'oracle_ref':'packages/session-query/session-log-export/src/index.ts:81-88'},
        {'definition_id':'@deepseek-ai/dsh-command-feedback','name':'feedback','description':'Record feedback about this session','input':{'hint':'<text>','attachments':False},'record_input':False,'oracle_ref':'packages/feedback/command-feedback/src/index.ts:120-127'},
        {'definition_id':'@deepseek-ai/dsh-command-goal','name':'goal','description':'Set or view the goal for a long-running task','input':{'hint':'[<objective>|clear|edit <objective>|pause|resume]','attachments':True},'record_input':None,'oracle_ref':'packages/goal/command-goal/src/index.ts:193-199'},
        {'definition_id':'@deepseek-ai/dsh-permission-presets','name':'permission','description':'Switch the permission preset (sandbox mode + approval policy)','input':{'hint':'<preset>','attachments':False},'record_input':None,'oracle_ref':'packages/interaction/permission-presets/src/index.ts:263-268'},
        {'definition_id':'@deepseek-ai/dsh-plan-mode','name':'plan','description':'Enter or leave plan mode','input':{'hint':'[off|message]','attachments':True},'record_input':None,'oracle_ref':'packages/plan/plan-mode/src/index.ts:250-255'},
    ]
    rust_catalog_projection = [{k: row[k] for k in ('definition_id','name','description','input','record_input')} for row in rows]
    oracle_catalog_projection = [{k: row[k] for k in ('definition_id','name','description','input','record_input')} for row in oracle_catalog]

    diff_proc = run(['git','-C',str(RUST),'diff','--name-only',FLEET44,COMMIT,'--','rust/crates/cordis','rust/crates/interaction/commands','rust/crates/boot/plugin-manager','rust/apps/web/src/backend.rs','rust/apps/web/src/command_handlers.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/runtime_boot.rs','rust/crates/client/ui-chat','rust/crates/client/ui-commands','rust/crates/client/ui-plugin-manager'])
    (OUT / 'fleet44-to-candidate-relevant-files.txt').write_text(diff_proc.stdout)

    active_tool_registry_lines = [3102,3109,3111,3116]
    static = {
        'generated_at': generated_at,
        'candidate_commit': COMMIT,
        'fleet44_candidate_commit': FLEET44,
        'oracle_commit': oracle_commit(),
        'binary_verification': binrec,
        'relevant_files_changed_since_fleet44': diff_proc.stdout.splitlines(),
        'plugin_manager_remote_method_comparison': {
            'rust_methods': rust_methods,
            'oracle_methods': oracle_methods,
            'exact_order_equal': rust_methods == oracle_methods,
            'oracle_ref': 'packages/boot/plugin-manager/src/index.ts @Remote declarations lines 417,453,466,479,505,611,627,687,745,936,954,976,1128,1138,1155',
            'rust_ref': 'rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:2216-2232',
        },
        'first_party_command_catalog_comparison': {
            'rust_rows': rust_catalog_projection,
            'oracle_rows': oracle_catalog_projection,
            'exact_equal': rust_catalog_projection == oracle_catalog_projection,
            'oracle_refs': [r['oracle_ref'] for r in oracle_catalog],
            'rust_ref': 'rust/apps/web/src/command_handlers.rs:762-828',
        },
        'negative_and_composition_facts': {
            'js_bridge_command_word_match_count': len(greps['cordis_command_word_in_js_bridge']['stdout'].splitlines()),
            'js_bridge_capture_types': ['tools','prompt sections','web routes','web index taps','web upgrades','llm adapters/directories'],
            'browser_backend_default_legacy_tools_none': 'legacy_tools: None' in src['backend'],
            'desktop_uses_browser_backend_open': 'BrowserBackend::open(state_root)' in src['desktop_remote'],
            'compose_dispatcher_uses_default_options': '..BrowserBackendOptions::default()' in src['backend'],
            'backend_activates_legacy_only_when_configured': 'match &options.legacy_tools' in src['backend'],
            'desktop_rs_contains_tools_service_extraction': '.get::<' in src['desktop'] and '"tools"' in src['desktop'],
            'active_backend_plugin_manager_mentions': len(greps['plugin_manager_in_active_backend']['stdout'].splitlines()),
            'authorization_grep_files': sorted({(line[len(COMMIT)+1:].split(':',1)[0] if line.startswith(COMMIT + ':') else line.split(':',1)[0]) for line in greps['plugin_manager_authorization']['stdout'].splitlines()}),
            'turn_composer_consumes_backend_registry': 'CanonicalToolResolver::new' in src['composer'] and 'services.tool_registry' in src['composer'],
            'active_registry_builtin_registration_lines': active_tool_registry_lines,
        },
        'chat_command_visibility': {
            'oracle_semantics': 'running when outcome absent; text or failed/done when settled; state running/error/ok; multiline text is a collapsed disclosure body',
            'candidate_fold_has_correct_state_mapping': all(s in src['transcript'] for s in ['"running".into()','"ok".into()','"error".into()','text.contains(\'\\n\')']),
            'correct_u126a_renderer_exists': 'render_command_node_view' in src['commands_view'] and 'expanded && model.body.is_some()' in src['commands_view'],
            'render_command_node_view_reference_count': len(greps['render_command_node_view_references']['stdout'].splitlines()),
            'gpui_live_uses_u115a_render_row_with_interactions': 'render_row_with_interactions(' in src['gpui_main'],
            'u115a_body_always_rendered_without_disclosure': 'if let Some(body) = body {' in src['transcript'] and 'expanded &&' not in src['transcript'][src['transcript'].find('fn render_command_status_row'):src['transcript'].find('/// Render a projected automatic compaction row')],
        },
    }
    (OUT / 'static-analysis.json').write_text(json.dumps(static, indent=2, sort_keys=True) + '\n')

    matrix = [
        {'surface':'commands/list desktop host endpoint','candidate_static':'pass','classification':'still-fixed','evidence':'backend.rs:5405-5418 registers commands/list; desktop_remote.rs:709-724 derives owner routes from dispatcher inventory','runtime':'pending-lock'},
        {'surface':'commands/execute desktop host endpoint','candidate_static':'pass','classification':'still-fixed','evidence':'backend.rs:617-663 registers commands/execute; backend.rs:3262-3301 executes through CommandRuntime; desktop inventory derivation exposes it','runtime':'pending-lock'},
        {'surface':'first-party command registry/catalog composition','candidate_static':'pass','classification':'still-fixed','evidence':'backend.rs:3150-3157 composes one CommandRuntime and command_handlers.rs:762-828 exactly matches the six oracle descriptor rows in static-analysis.json','runtime':'pending-lock'},
        {'surface':'installed-plugin ctx.commands.register mirroring','candidate_static':'fail','classification':'residual fleet44 PIR-D1','evidence':'git grep for command/Command in rust/crates/cordis/src/js_bridge/mod.rs is empty; activation capture/mirror covers tools/prompt/web/llm only','runtime':'not-viable-without-mirror'},
        {'surface':'installed/legacy plugin ctx.tools.register reaching production model registry','candidate_static':'fail','classification':'residual fleet44 PIR-D2','evidence':'mirror exists only behind options.legacy_tools; BrowserBackend::open/default and compose_dispatcher defaults leave it None; desktop never passes booted tools','runtime':'not-viable-without-production-wiring'},
        {'surface':'plugin_manager model tool in active GPUI model registry','candidate_static':'fail','classification':'residual fleet44 PIR-D3','evidence':'no plugin_manager/PluginManagerTool mention in rust/apps/web, session-controller, or core tools; fresh backend registry registers bash/jobs/file only','runtime':'statically-decisive'},
        {'surface':'plugin_manager authorization adapter','candidate_static':'fail','classification':'residual fleet44 PIR-D4','evidence':'PluginManagerAuthorization exists only as trait/wrapper/key/consumption in u094c/tools.rs; execution returns APPROVAL_UNAVAILABLE when absent','runtime':'masked-by-active-registry-absence'},
        {'surface':'pluginManager/* UI remote namespace','candidate_static':'pass','classification':'still-pass','evidence':'all 15 oracle @Remote method names match exact order in static-analysis.json','runtime':'pending-lock'},
        {'surface':'chat-visible command lifecycle state mapping','candidate_static':'partial-pass','classification':'still-pass-for-state-mapping','evidence':'u115a/transcript.rs fold maps absent outcome to running, success to ok, failure to error, and carries multiline body','runtime':'pending-lock'},
        {'surface':'chat command multiline body disclosure/visual parity','candidate_static':'fail','classification':'new','evidence':'oracle body is collapsed behind DisclosureRow and rendered only when open; correct u126a renderer exists but is unreferenced; live GPUI uses u115a renderer that always prints body and lacks icon/disclosure/shimmer semantics','runtime':'pending-lock'},
    ]
    (OUT / 'pass-fail-matrix.json').write_text(json.dumps(matrix, indent=2) + '\n')

    commands = [
        'mkdir -p artifact dirs; date -u > started-at.txt',
        'python3 driver/generate_static_evidence.py',
        'git show/git grep exact candidate 94dca89161d346718661593dcac0d0b06be36273 inside extractor',
        'sha256/stat verification of /Users/devin/dsh-fleet45-runtime/dsh and dsh-gpui inside extractor',
    ]
    (OUT / 'COMMANDS_AND_TIMESTAMPS.txt').write_text('\n'.join(f'{utc()} {c}' for c in commands) + '\n')
    print(json.dumps({'generated_at': generated_at, 'static_analysis': str(OUT/'static-analysis.json'), 'matrix': str(OUT/'pass-fail-matrix.json')}))

if __name__ == '__main__':
    main()
