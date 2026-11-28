#!/usr/bin/env python3
"""Static evidence extraction for the fe4a6a311b web UI audit. Cargo-independent."""
import csv, json, os, re
from pathlib import Path

OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/web-ui-runtime-gaps')
RUST = Path('/Users/devin/dsh-integrated-audit-fe4a6a311b')
ORACLE = Path('/Users/devin/repos/deepseek-harness')

def rel_files(root, suffixes=('.rs',)):
    for dp, dns, fs in os.walk(root):
        dns[:] = [d for d in dns if d not in {'target','node_modules','.git'}]
        for f in fs:
            if f.endswith(suffixes):
                yield Path(dp) / f

def read(p):
    return p.read_text(errors='ignore')

# Rust client endpoint inventory.
app = RUST/'rust/crates/client/web/src/webclient/app.rs'
app_txt = read(app)
unary = sorted(set(re.findall(r'unary(?:_with_signal)?\(\s*"([^"]+)"', app_txt)))
dynamic = ['workspace/archiveSession','workspace/unarchiveSession','workspace/pinSession','workspace/unpinSession']
streams = sorted(set(re.findall(r'open_stream\("([^"]+)"', app_txt)))
rust_wired = sorted(set(unary + dynamic))

# Oracle decorator inventory in selected API packages.
oracle_rows = []
for pkg in ['session-controller','workspace-controller','settings-controller','terminal-controller','job-controller','workspace-files']:
    root = ORACLE/'packages/api'/pkg/'src'
    for p in rel_files(root, ('.ts',)):
        lines = read(p).splitlines()
        for i, line in enumerate(lines):
            if '@Remote' not in line: continue
            method = None
            for j in range(i+1, min(i+8, len(lines))):
                m = re.search(r'(?:async\s+)?(?:\*\s*)?([A-Za-z_][A-Za-z0-9_]*)\s*\(', lines[j])
                if m and not lines[j].strip().startswith(('if','for','while','return','constructor')):
                    method = m.group(1)
                    break
            if method:
                explicit = re.search(r"@Remote\(['\"]([^'\"]+)['\"]\)", line)
                wire = explicit.group(1) if explicit else method
                namespace = {
                    'session-controller':'session', 'workspace-controller':'workspace',
                    'settings-controller':'settings', 'terminal-controller':'terminal',
                    'job-controller':'jobs', 'workspace-files':'workspaceFiles'
                }[pkg]
                # file-references and skill-catalog are separate namespaces in practice;
                # keep package label in evidence rather than overclaiming exact namespace.
                oracle_rows.append({
                    'package': pkg,
                    'oraclePath': str(p.relative_to(ORACLE)),
                    'line': i+1,
                    'decorator': line.strip(),
                    'method': method,
                    'probableWireEndpoint': f'{namespace}/{wire}',
                    'stream': 'mode' in line and 'stream' in line,
                })

with (OUT/'oracle-api-decorators.json').open('w') as f:
    json.dump(oracle_rows, f, indent=2)

# Coverage for the core session/workspace surfaces the Rust app actually attempts.
core = [r for r in oracle_rows if r['package'] in {'session-controller','workspace-controller'}]
with (OUT/'endpoint-coverage.csv').open('w', newline='') as f:
    w = csv.writer(f)
    w.writerow(['oraclePackage','oracleEndpoint','oracleMethod','oraclePath','oracleLine','oracleStream','wiredInRustBrowserApp'])
    for r in sorted(core, key=lambda x: (x['package'], x['probableWireEndpoint'], x['line'])):
        endpoint = r['probableWireEndpoint']
        wired = endpoint in rust_wired or (endpoint == 'session/follow' and endpoint in streams) or (endpoint == 'workspace/follow' and endpoint in streams)
        w.writerow([r['package'], endpoint, r['method'], r['oraclePath'], r['line'], r['stream'], wired])

# UI inventory stats.
ui_rows = []
for d in sorted((RUST/'rust/crates/client').iterdir()):
    if not d.is_dir() or not d.name.startswith('ui-'): continue
    files = loc = components = leptos_refs = gpui_refs = 0
    for p in rel_files(d/'src', ('.rs',)):
        txt = read(p)
        files += 1
        loc += txt.count('\n') + 1
        components += len(re.findall(r'#\[component\]', txt))
        leptos_refs += len(re.findall(r'\bleptos::', txt))
        gpui_refs += len(re.findall(r'\bgpui::|dsh_ui_prelude::gpui', txt))
    ui_rows.append({
        'crate': d.name, 'rustFiles': files, 'rustLines': loc,
        'leptosComponentMacros': components, 'leptosReferences': leptos_refs,
        'gpuiReferences': gpui_refs,
    })
with (OUT/'ui-crate-inventory.csv').open('w', newline='') as f:
    w = csv.DictWriter(f, fieldnames=list(ui_rows[0]))
    w.writeheader(); w.writerows(ui_rows)

# Integration scan facts: exact patterns and counts.
def count_pattern(pattern, roots, globber=('.rs','.toml','.html','.js','.ts')):
    matches=[]
    for root in roots:
        for p in rel_files(root, globber):
            txt=read(p)
            for i,line in enumerate(txt.splitlines(),1):
                if re.search(pattern,line):
                    matches.append({'path':str(p.relative_to(RUST)),'line':i,'text':line.strip()[:180]})
    return matches

scan = {
    'rustAppsWebHasMainRs': (RUST/'rust/apps/web/src/main.rs').exists(),
    'rustAppsWebHtmlFiles': [str(p.relative_to(RUST)) for p in (RUST/'rust/apps/web').rglob('*.html')],
    'productionCallSites': count_pattern(r'WebHostState::production\s*\(', [RUST/'rust']),
    'bootConfigInjectionSites': count_pattern(r'dsh-boot-config|BOOT_CONFIG_ELEMENT_ID', [RUST/'rust/apps', RUST/'rust/crates/host', RUST/'rust/crates/bundle']),
    'wasmArtifactBuildScripts': count_pattern(r'wasm-pack|wasm-bindgen-cli|dsh_client_web_bg\.wasm', [RUST/'rust/apps', RUST/'rust/crates', RUST/'rust/scripts'] if (RUST/'rust/scripts').exists() else [RUST/'rust/apps', RUST/'rust/crates']),
    'appUsesCanonicalTransport': count_pattern(r'BrowserFetchUnary|BrowserWebSocketMux|BrowserRecoveryDriver|transport::wire', [RUST/'rust/crates/client/web/src/webclient/app.rs', RUST/'rust/crates/client/web/src/webclient/boot.rs']),
    'fileUploadDependencyInAppWeb': count_pattern(r'dsh-client-file-upload|file-upload', [RUST/'rust/apps/web/Cargo.toml']),
}
scan['counts'] = {k: (len(v) if isinstance(v,list) else v) for k,v in scan.items() if k != 'counts'}
scan[' rustClientUnaryEndpoints'.strip()] = rust_wired
scan['rustClientStreamEndpoints'] = streams
scan['oracleAppsWebE2eCount'] = len([p for p in (ORACLE/'apps/web/tests').iterdir() if p.name.endswith('.e2e.ts')])
scan['oracleClientUiPackageCount'] = len([p for p in (ORACLE/'packages/client').iterdir() if p.is_dir() and p.name.startswith('ui-')])
scan['oracleClientSourceFileCount'] = sum(1 for p in rel_files(ORACLE/'packages/client', ('.ts','.tsx','.css')) if '/src/' in str(p) and '/tests/' not in str(p))
scan['oracleClientSourceLineCount'] = sum(read(p).count('\n')+1 for p in rel_files(ORACLE/'packages/client', ('.ts','.tsx','.css')) if '/src/' in str(p) and '/tests/' not in str(p))
with (OUT/'integration-scan.json').open('w') as f:
    json.dump(scan, f, indent=2)

print(json.dumps({
    'rustUnaryEndpoints': rust_wired,
    'rustStreamEndpoints': streams,
    'oracleDecoratorCount': len(oracle_rows),
    'scanCounts': scan['counts'],
    'oracleAppsWebE2eCount': scan['oracleAppsWebE2eCount'],
    'oracleClientUiPackageCount': scan['oracleClientUiPackageCount'],
}, indent=2))
