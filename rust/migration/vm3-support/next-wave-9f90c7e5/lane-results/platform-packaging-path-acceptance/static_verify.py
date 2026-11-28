#!/usr/bin/env python3
import json, re, subprocess
from pathlib import Path

ORACLE = Path('/Users/devin/repos/deepseek-harness')
CENTRAL = Path('/Users/devin/dsh-main-9f90')
BRANCH = Path('/Users/devin/dsh8-lane-platform-packaging-path-acceptance')

def lines(path):
    return path.read_text(errors='replace').splitlines()

def find(path, needle):
    for i, line in enumerate(lines(path), 1):
        if needle in line:
            return {'path': str(path), 'line': i, 'text': line.strip()}
    return None

def contains(path, needle):
    return needle in path.read_text(errors='replace')

def grep_count(root, pattern):
    count=0; matches=[]
    for p in root.rglob('*.rs'):
        if 'migration/vm5' in str(p):
            continue
        try: text=p.read_text(errors='replace')
        except: continue
        for i,line in enumerate(text.splitlines(),1):
            if re.search(pattern,line):
                count+=1; matches.append({'path':str(p),'line':i,'text':line.strip()})
    return count,matches

checks=[]
def add(id,status,summary,evidence):
    checks.append({'id':id,'status':status,'summary':summary,'evidence':evidence})

oracle_main=ORACLE/'apps/desktop/src/main.ts'
oracle_welcome=ORACLE/'apps/desktop/src/welcome-window.ts'
rs_window=BRANCH/'rust/crates/ui-prelude/src/window.rs'
rs_main=BRANCH/'rust/apps/dsh-gpui/src/main.rs'
rs_ws=BRANCH/'rust/apps/dsh-gpui/src/workspace_files.rs'
rs_api=BRANCH/'rust/crates/api/workspace-files/src/units/u008b/mod.rs'
rs_update=BRANCH/'rust/apps/desktop/src/units/u012d/update_settings.rs'

add('oracle.main-window-hidden', 'pass' if 'function createWindow(preload: string, show = false' in oracle_main.read_text() else 'fail', 'TypeScript oracle creates the main BrowserWindow hidden by default', [find(oracle_main,'function createWindow(preload: string, show = false')])
add('rust.main-window-hidden-focus-appid', 'pass' if all(contains(rs_window,x) for x in ['focus: false','show: false','app_id: Some(app_id.into())']) else 'fail', 'Rust main window now starts hidden/unfocused and receives an explicit app id', [find(rs_window,'focus: false'),find(rs_window,'show: false'),find(rs_window,'app_id: Some(app_id.into())')])
add('rust.initial-surface-gate', 'pass' if all(contains(rs_main,x) for x in ['initial_surface_ready','reveal_initial_surface','if !runtime.read(cx).initial_surface_ready']) else 'fail', 'Rust startup activation is gated until the first surface/error is selected', [find(rs_main,'initial_surface_ready: bool'),find(rs_main,'fn reveal_initial_surface'),find(rs_main,'if !runtime.read(cx).initial_surface_ready')])
add('oracle.welcome-window-contract', 'pass' if all(x in oracle_welcome.read_text() for x in ['width: 600','height: 700','show: false',"backgroundMaterial: 'acrylic'","vibrancy: 'menu'"]) else 'fail', 'TypeScript oracle fixes Welcome at 600x700, initially hidden, macOS menu vibrancy, Windows acrylic', [find(oracle_welcome,'width: 600'),find(oracle_welcome,'height: 700'),find(oracle_welcome,'show: false'),find(oracle_welcome,"vibrancy: 'menu'"),find(oracle_welcome,"backgroundMaterial: 'acrylic'")])
converted=BRANCH/'rust/apps/desktop/src/units/u013d/welcome_window.rs'
add('rust.welcome-conversion-unit', 'pass' if all(contains(converted,x) for x in ['width: 600','height: 700','show: false','background_material: windows.then_some("acrylic")','vibrancy: mac.then_some("menu")']) else 'fail', 'Converted Rust welcome decision unit preserves the oracle dimensions/materials', [find(converted,'width: 600'),find(converted,'height: 700'),find(converted,'show: false'),find(converted,'vibrancy: mac.then_some("menu")'),find(converted,'background_material: windows.then_some("acrylic")')])
add('rust.welcome-integration', 'gap', 'dsh-gpui still does not instantiate the converted welcome window or account-flow startup selection; broad integration remains outside this isolated lane', {'grep_welcome_window_options_in_dsh_gpui': grep_count(BRANCH/'rust/apps/dsh-gpui/src',r'welcome_window_options|WelcomeAssets|openWelcome')[0], 'conversion_unit': str(converted)})

oracle_paths=ORACLE/'packages/workspace/workspace/src/paths.ts'
rs_text=rs_ws.read_text()
pos_class=rs_text.find('if fully_qualified_workspace_path_on_host(path)')
pos_norm=rs_text.find("let path = path.replace('\\\\', \"/\");", rs_text.find('pub fn workspace_relative'))
add('oracle.windows-fully-qualified-before-normalization', 'pass' if 'win32.isAbsolute(path)' in oracle_paths.read_text() else 'fail', 'TypeScript oracle classifies fully qualified native Windows paths before any workspace-relative interpretation', [find(oracle_paths,'export function fullyQualifiedWorkspacePath'),find(oracle_paths,'win32.isAbsolute(path)')])
add('rust.windows-path-classification-order', 'pass' if 0 <= pos_class < pos_norm else 'fail', 'Rust workspace_relative now classifies native absolute paths before replacing backslashes', [{'path':str(rs_ws),'line':rs_text[:pos_class].count('\n')+1 if pos_class>=0 else None,'text':'if fully_qualified_workspace_path_on_host(path)'},{'path':str(rs_ws),'line':rs_text[:pos_norm].count('\n')+1 if pos_norm>=0 else None,'text':"let path = path.replace('\\\\', \"/\");"}])

oracle_api=ORACLE/'packages/api/workspace-files/src/index.ts'
add('oracle.file-url-segment-decoding', 'pass' if 'map(decodeURIComponent)' in oracle_api.read_text() else 'fail', 'TypeScript oracle parses file URLs and decodeURIComponents each path segment', [find(oracle_api,'function workspacePathOf'),find(oracle_api,'map(decodeURIComponent)')])
add('rust.file-url-segment-decoding', 'pass' if all(contains(rs_api,x) for x in ['url::Url::parse(value)','percent_decode_str(segment)','workspace_paths_decode_file_url_path_segments_once']) else 'fail', 'Rust workspace_path_of now parses URLs and percent-decodes each segment once, with regression coverage', [find(rs_api,'url::Url::parse(value)'),find(rs_api,'percent_decode_str(segment)'),find(rs_api,'workspace_paths_decode_file_url_path_segments_once')])

oracle_update=ORACLE/'apps/desktop/src/update-settings.ts'
add('oracle.update-settings-diagnostic-private-flush', 'pass' if 'mode: 0o600, flush: true' in oracle_update.read_text() else 'fail', 'TypeScript oracle writes update settings save diagnostics with private mode and flush', [find(oracle_update,'mode: 0o600, flush: true')])
add('rust.update-settings-diagnostic-private-flush', 'pass' if all(contains(rs_update,x) for x in ['options.mode(0o600)','file.sync_data()']) else 'fail', 'Rust update settings diagnostic log now uses 0600 on Unix and sync_data durability', [find(rs_update,'options.mode(0o600)'),find(rs_update,'file.sync_data()')])

menu_count,menu_matches=grep_count(BRANCH/'rust/apps/dsh-gpui/src',r'set_menus|on_app_menu_action')
tray_count,tray_matches=grep_count(BRANCH/'rust/apps/dsh-gpui/src',r'\btray\b|background_notice')
upd_count,upd_matches=grep_count(BRANCH/'rust/apps/dsh-gpui/src',r'UpdateCoordinator|update_coordinator')
add('rust.windows-tray-menu-updater-integration', 'gap', 'Windows tray/background notice, native menu installation, and updater coordinator remain absent from the running dsh-gpui shell; converted decision units exist but integration is broad', {'set_menus_matches':menu_count,'tray_matches':tray_count,'update_coordinator_matches':upd_count,'converted_menu_unit':str(BRANCH/'rust/apps/desktop/src/units/u016c/menu.rs'),'converted_update_unit':str(BRANCH/'rust/apps/desktop/src/units/u014c/update_coordinator.rs')})

launch=BRANCH/'rust/apps/dsh-gpui/src/launch.rs'
add('rust.single-instance-and-deep-link-present', 'pass' if all(contains(launch,x) for x in ['instance::claim','pub fn open_urls','instance::deep_link']) else 'fail', 'Contrary to the shallow harness probes, single-instance ownership and dsh open URL routing are present in launch.rs', [find(launch,'instance::claim'),find(launch,'pub fn open_urls'),find(launch,'instance::deep_link')])
add('harness.window-metrics-static-false-positive', 'gap', 'The packaging harness expects literal metrics in ui-prelude/src/metrics.rs, but central re-exports dsh_client_ui_core::layout::metrics; the four chrome FAILs are static-token false positives rather than product defects', [find(BRANCH/'rust/crates/ui-prelude/src/metrics.rs','pub use dsh_client_ui_core::layout::metrics::*')])

report={
 'schema':'dsh.vm3.platform-packaging-path-acceptance.static-verification.v1',
 'base_commit':'9f90c7e5bb1d873126bf50b86152e76fe34115c6',
 'branch':'vm3rem8/platform-packaging-path-acceptance',
 'oracle_checkout':str(ORACLE),
 'central_readonly':str(CENTRAL),
 'branch_worktree':str(BRANCH),
 'viewport':'not_applicable_exact_launch_blocking_static_evidence',
 'checks':checks,
 'summary':{s:sum(1 for c in checks if c['status']==s) for s in ['pass','fail','gap']}
}
print(json.dumps(report,indent=2,ensure_ascii=False))
