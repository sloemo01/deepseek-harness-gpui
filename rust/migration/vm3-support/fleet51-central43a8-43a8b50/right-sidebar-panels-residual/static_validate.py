#!/usr/bin/env python3
"""Exact-commit static validation for fleet51 right-sidebar-panels-residual.

Uses git show at the candidate only; never reads the mutable Rust worktree.
Oracle references are read from the clean TypeScript oracle checkout at its
recorded commit and copied as small numbered excerpts.
"""
import datetime, hashlib, json, pathlib, subprocess, os
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
NEW='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
OLD='94dca89161d346718661593dcac0d0b06be36273'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/right-sidebar-panels-residual')

def utc(): return datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
def show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def oracle_read(path): return pathlib.Path(ORACLE,path).read_text()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_no(text, needle):
    for i,line in enumerate(text.splitlines(),1):
        if needle in line: return i
    return None
def lines_no(text, needle): return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def region(text,start_marker,end_marker):
    a=text.index(start_marker); b=text.index(end_marker,a)
    return text[a:b]
def write_numbered(path,text,start,end):
    ls=text.splitlines(); rows=[]
    for i in range(start,min(end,len(ls))+1): rows.append(f'{i}: {ls[i-1]}')
    path.write_text('\n'.join(rows)+'\n')

def git_grep(pattern):
    r=subprocess.run(['git','-C',REPO,'grep','-n','-E',pattern,NEW,'--','rust/crates','rust/apps'],text=True,capture_output=True)
    return r.stdout

main=show(NEW,'rust/apps/dsh-gpui/src/main.rs')
old_main=show(OLD,'rust/apps/dsh-gpui/src/main.rs')
paths={
 'browser_frame':'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs',
 'browser_view':'rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs',
 'browser_controller':'rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs',
 'terminal_view':'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',
 'terminal_client':'rust/crates/api/terminal-controller/src/units/u004c/client.rs',
 'terminal_model':'rust/crates/api/terminal-controller/src/units/u004c/model.rs',
 'terminal_host':'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',
 'layout_core':'rust/crates/client/ui-core/src/layout/mod.rs',
 'app_terminal_presentation':'rust/apps/dsh-gpui/src/terminal.rs',
}
text={k:show(NEW,v) for k,v in paths.items()}
old_same={}
for k,p in paths.items():
    try: old_same[k]=(text[k]==show(OLD,p))
    except subprocess.CalledProcessError: old_same[k]=None

regions={
 'guide_access': ('let trigger = div()','guide = guide.child(more_card);'),
 'content_dispatch': ('} else if active_tab_kind.as_deref() == Some("text")','let mut surface = div()'),
 'open_dock_page': ('fn open_dock_page','fn open_files_page'),
 'keybindings': ('fn shell_key_bindings','fn main()'),
 'terminal_integrated_body': ('let mut body = div()','} else if active_tab_kind.as_deref() == Some("files")'),
 'layout_resolution': ('let (right_sidebar_requested, right_fullscreen)','let theme = cx.theme();'),
}
region_results={}
for name,(a,b) in regions.items():
    try:
      rn=region(main,a,b); ro=region(old_main,a,b)
      region_results[name]={'same_as_fleet45':rn==ro,'new_sha256':sha(rn),'old_sha256':sha(ro),'new_lines':rn.count('\n')+1}
    except ValueError as e: region_results[name]={'error':str(e)}

od=region(main,'fn open_dock_page','fn open_files_page')
guide=region(main,'let trigger = div()','guide = guide.child(more_card);')
content=region(main,'} else if active_tab_kind.as_deref() == Some("text")','let mut surface = div()')
term_body=region(main,'let mut body = div()','} else if active_tab_kind.as_deref() == Some("files")')
carrier_grep=git_grep(r'pending_requests\(|handle_loaded\(|handle_load_failed\(')
terminal_model=text['terminal_model']; terminal_host=text['terminal_host']; terminal_client=text['terminal_client']
checks={
 'browser_guide_card_absent': 'guide-entry-browser' not in main,
 'browser_new_command_absent_from_integrated_shell': 'browser.new' not in main and 'NewBrowser' not in main,
 'more_menu_entries_zero': 'let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];' in main,
 'open_browser_page_only_dead_or_manual_path': 'fn open_browser_page' in main and 'id.starts_with("browser:")' in main,
 'secondary_t_is_terminal': 'KeyBinding::new("secondary-t", NewTerminal, None)' in main,
 'files_binding_secondary_shift_f': 'KeyBinding::new("secondary-shift-f", ToggleFiles, None)' in main,
 'mac_guide_chip_alt_cmd_p': 'vec!["⌥", "⌘", "P"]' in main,
 'plain_guide_center_with_scroll': '.justify_center()\n                .gap(px(14.0))\n                .px(px(24.0))\n                .py(px(14.0))\n                .id("terminal-guide-scroll")\n                .overflow_y_scroll()' in main,
 'guide_trailing_ten_percent_present': '.h(relative(0.10))' in main,
 'open_dock_existing_early_return': 'if let Some(key) = existing' in od and 'return key;' in od.split('let guide_key')[0],
 'open_dock_closes_guide_only_on_new_page': 'self.terminal_sidebar.close(&guide_key);' in od,
 'unknown_kind_falls_into_guide_else': '} else {\n            let description = terminal_copy' in content,
 'tab_unavailable_only_nested_invalid_resource_or_browser_key': 'sidebar_copy(cx, "tab.unavailable", &[])' in content,
 'integrated_terminal_missing_view_absent': 'TerminalBodyView' not in main and 'terminal-new-missing' not in main,
 'integrated_terminal_missing_still_normal_screen_plus_footer': 'issue_error' in term_body and 'terminal-screen' in term_body,
 'browser_memory_frame_no_render_claim': 'It deliberately does not render web content' in text['browser_frame'],
 'browser_native_viewport_placeholder': 'browser-native-viewport' in text['browser_view'],
 'terminal_operation_lock_serializes_refresh': 'let _operation = self.operation_lock.lock().await;' in terminal_model,
 'terminal_close_joins_creation_operation': 'matching the oracle\'s `await this.creation` ordering' in terminal_model,
 'terminal_inventory_joins_inflight_read': 'Read the cached list or join its single in-flight request' in show(NEW,'rust/crates/api/terminal-controller/src/units/u004c/inventory.rs'),
 'terminal_host_new_attachment_takes_control': 'state.controller = Some(id);' in terminal_host,
 'terminal_client_starts_refresh_at_view_creation': 'let _ = refresh.refresh().await;' in terminal_client,
 'rightbar_ratio_045': 'RIGHTBAR_DEFAULT_RATIO: f32 = 0.45' in text['layout_core'],
 'rightbar_min_300': 'RIGHTBAR_MIN: f32 = 300.0' in text['layout_core'],
 'rightbar_max_ratio_07': 'RIGHTBAR_MAX_RATIO: f32 = 0.7' in text['layout_core'],
 'shell_menu_loading_error_empty_rows_present': all(s in main for s in ['terminal-shell-retry','shellLoading','shellEmpty','.h(px(34.0))']),
}
line_markers={k:lines_no(main,k) for k in [
 'let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];',
 'KeyBinding::new("secondary-t", NewTerminal, None)',
 'KeyBinding::new("secondary-shift-f", ToggleFiles, None)',
 'vec!["⌥", "⌘", "P"]',
 'fn open_dock_page',
 'active_tab_kind.as_deref() == Some("browser")',
 'sidebar_copy(cx, "tab.unavailable", &[])',
 'fn ensure_browser_view',
 'fn open_browser_page',
 '.overflow_y_scroll()',
 'terminal-shell-retry',
]}
model_markers={k:lines_no(terminal_model,k) for k in [
 'pub fn mount', 'pub async fn refresh', 'let _operation = self.operation_lock.lock().await;',
 'self.inventory.read(false).await', 'self.create(environment, path).await', 'fn adopt', 'pub fn connect',
 'matching the oracle\'s `await this.creation` ordering'
]}
host_markers={k:lines_no(terminal_host,k) for k in ['pub async fn attach','state.controller = Some(id);','writable: writable_locked','fn writable_locked']}

oracle_files={
 'browser_definition':'packages/client/ui-sidebar-browser/src/client/definition.tsx',
 'browser_index':'packages/client/ui-sidebar-browser/src/client/index.ts',
 'browser_body':'packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx',
 'iframe_impl':'packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts',
 'electron_impl':'packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts',
 'guide_body':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',
 'guide_css':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',
 'terminal_tsx':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx',
 'sidebar_right':'packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx',
 'files_index':'packages/client/ui-sidebar-files/src/client/index.ts',
 'columns':'packages/client/ui-layout/src/client/columns.ts',
 'terminal_model_ts':'packages/api/terminal-controller/src/client/model.ts',
 'terminal_host_ts':'packages/api/terminal-controller/src/terminal.ts',
 'stores':'packages/client/ui-sidebar-right/src/client/stores.ts',
}
oracle_checks={}
for name,rel in oracle_files.items():
    t=oracle_read(rel)
    oracle_checks[rel]={
      'browser_new_order30': "commandId: 'browser.new'" in t and 'order: 30' in t,
      'desktop_primary_t': "code: 'KeyT', modifiers: ['primary']" in t,
      'open_then_close': 'tab.actions.openTab(kind, { replaceTab: true })' in t and 'tab.actions.close()' in t,
      'safe_center': 'justify-content: safe center' in t,
      'missing_terminal_recovery': "state.issue === 'missingTerminal'" in t,
      'desktop_primary_p': "code: 'KeyP', modifiers: ['primary']" in t,
      'default_ratio_045': 'RIGHTBAR_DEFAULT_RATIO = 0.45' in t,
      'refresh_joins_creation': 'if (this.creation !== undefined) return this.creation' in t,
      'real_carrier_mount': '<iframe' in t or '<webview' in t or 'createWebView' in t or 'mount(' in t,
      'unknown_tab_unavailable': "t('tab.unavailable')" in t,
    }

# Small exact-candidate excerpts.
ex=OUT/'excerpts'; ex.mkdir(exist_ok=True)
write_numbered(ex/'rust-main-open-dock-14057-14115.txt',main,14057,14115)
write_numbered(ex/'rust-main-terminal-body-15929-16174.txt',main,15929,16174)
write_numbered(ex/'rust-main-content-guide-16280-16805.txt',main,16280,16805)
write_numbered(ex/'rust-main-keys-21209-21230.txt',main,21209,21230)
write_numbered(ex/'rust-main-layout-20590-20642.txt',main,20590,20642)
write_numbered(ex/'rust-browser-frame-1-230.txt',text['browser_frame'],1,230)
write_numbered(ex/'rust-browser-view-280-430.txt',text['browser_view'],280,430)
write_numbered(ex/'rust-terminal-model-164-370.txt',terminal_model,164,370)
write_numbered(ex/'rust-terminal-model-close-692-725.txt',terminal_model,692,725)
write_numbered(ex/'rust-terminal-host-attach-220-272.txt',terminal_host,220,272)
write_numbered(ex/'rust-terminal-host-writable-749-824.txt',terminal_host,749,824)
write_numbered(ex/'rust-layout-core-1-70.txt',text['layout_core'],1,70)
# Oracle numbered excerpts.
oracle_ranges={
 'oracle-browser-definition.txt':('packages/client/ui-sidebar-browser/src/client/definition.tsx',14,28),
 'oracle-browser-index.txt':('packages/client/ui-sidebar-browser/src/client/index.ts',73,100),
 'oracle-guide-body.txt':('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',129,177),
 'oracle-guide-css.txt':('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',4,60),
 'oracle-sidebar-right.txt':('packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx',231,255),
 'oracle-files-index.txt':('packages/client/ui-sidebar-files/src/client/index.ts',130,150),
 'oracle-terminal-body.txt':('packages/client/ui-sidebar-terminal/src/client/terminal.tsx',24,68),
 'oracle-terminal-client-model.txt':('packages/api/terminal-controller/src/client/model.ts',104,150),
 'oracle-terminal-host.txt':('packages/api/terminal-controller/src/terminal.ts',85,121),
 'oracle-columns.txt':('packages/client/ui-layout/src/client/columns.ts',10,64),
}
for outname,(rel,a,b) in oracle_ranges.items(): write_numbered(ex/outname,oracle_read(rel),a,b)

(OUT/'logs/carrier-consumer-grep.txt').write_text(carrier_grep)
res={
 'generated_at':utc(),'candidate_commit':NEW,'fleet45_commit':OLD,
 'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'unchanged_files_since_fleet45':old_same,'regions':region_results,
 'candidate_pattern_checks':checks,'oracle_marker_checks':oracle_checks,
 'main_line_markers':line_markers,'terminal_model_line_markers':model_markers,'terminal_host_line_markers':host_markers,
 'carrier_consumer_grep_file':'logs/carrier-consumer-grep.txt',
}
(OUT/'static-analysis.json').write_text(json.dumps(res,indent=2,sort_keys=True))
print(json.dumps(res,sort_keys=True))
