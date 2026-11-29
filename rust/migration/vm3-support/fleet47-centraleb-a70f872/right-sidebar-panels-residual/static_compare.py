#!/usr/bin/env python3
import json, subprocess, hashlib, pathlib, datetime
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
NEW='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
OLD='94dca89161d346718661593dcac0d0b06be36273'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/right-sidebar-panels-residual')
def show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_no(text, needle):
    for i,line in enumerate(text.splitlines(),1):
        if needle in line: return i
    return None
def region(text,start_marker,end_marker):
    a=text.index(start_marker); b=text.index(end_marker,a)
    return text[a:b]
main_new=show(NEW,'rust/apps/dsh-gpui/src/main.rs')
main_old=show(OLD,'rust/apps/dsh-gpui/src/main.rs')
files={
 'browser_frame':'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs',
 'browser_view':'rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs',
 'terminal_view':'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',
 'terminal_client':'rust/crates/api/terminal-controller/src/units/u004c/client.rs',
 'terminal_model':'rust/crates/api/terminal-controller/src/units/u004c/model.rs',
 'layout':'rust/crates/client/ui-layout/src/units/u147a/mod.rs',
}
file_same={name: show(NEW,path)==show(OLD,path) for name,path in files.items()}
regions={
 'guide_access': ('let trigger = div()','guide = guide.child(more_card);'),
 'unknown_content_fallback': ('} else if active_tab_kind.as_deref() == Some("browser")','let mut surface = div()'),
 'open_dock_page': ('fn open_dock_page','fn open_files_page'),
 'keybindings': ('fn shell_key_bindings','fn main()'),
 'terminal_integrated_body': ('let mut body = div()','} else if active_tab_kind.as_deref() == Some("files")'),
}
region_results={}
for name,(a,b) in regions.items():
    try:
      rn=region(main_new,a,b); ro=region(main_old,a,b)
      region_results[name]={'same_as_fleet45':rn==ro,'new_sha256':sha(rn),'old_sha256':sha(ro),'new_lines':rn.count('\n')+1}
    except ValueError as e:
      region_results[name]={'error':str(e)}
patterns=[
 ('no_browser_new_command','browser.new' not in main_new),
 ('no_guide_entry_browser','guide-entry-browser' not in main_new),
 ('zero_more_menu_entries','let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];' in main_new),
 ('secondary_t_is_terminal','KeyBinding::new("secondary-t", NewTerminal, None)' in main_new),
 ('files_binding_secondary_shift_f','KeyBinding::new("secondary-shift-f", ToggleFiles, None)' in main_new),
 ('mac_guide_chip_alt_cmd_p','vec!["⌥", "⌘", "P"]' in main_new),
 ('plain_guide_justify_center','.justify_center()\n                .gap(px(14.0))\n                .px(px(24.0))' in main_new),
 ('open_dock_existing_early_return','if let Some(key) = existing {\n            self.select_terminal_tab(&key);' in main_new and 'return key;' in region(main_new,'fn open_dock_page','fn open_files_page')),
 ('integrated_terminal_missing_view_absent','TerminalBodyView' not in main_new and 'terminal-new-missing' not in main_new),
 ('browser_branch_integrated','active_tab_kind.as_deref() == Some("browser")' in main_new),
]
oracle_files={
 'browser_definition':'packages/client/ui-sidebar-browser/src/client/definition.tsx',
 'browser_index':'packages/client/ui-sidebar-browser/src/client/index.ts',
 'guide_body':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',
 'guide_css':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',
 'terminal_tsx':'packages/client/ui-sidebar-terminal/src/client/terminal.tsx',
 'sidebar_right':'packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx',
 'files_index':'packages/client/ui-sidebar-files/src/client/index.ts',
 'columns':'packages/client/ui-layout/src/client/columns.ts',
 'terminal_model_ts':'packages/api/terminal-controller/src/client/model.ts',
}
oracle={}
for name,rel in oracle_files.items():
    text=pathlib.Path(ORACLE,rel).read_text()
    oracle[name]={
      'path':rel,
      'browser_new_order30': 'commandId: \'browser.new\'' in text and 'order: 30' in text,
      'primary_t': "code: 'KeyT', modifiers: ['primary']" in text,
      'open_then_close': 'tab.actions.openTab(kind, { replaceTab: true })' in text and 'tab.actions.close()' in text,
      'safe_center': 'justify-content: safe center' in text,
      'missing_terminal': "state.issue === 'missingTerminal'" in text,
      'primary_p': "code: 'KeyP', modifiers: ['primary']" in text,
      'default_ratio_045': 'RIGHTBAR_DEFAULT_RATIO = 0.45' in text,
      'refresh_joins_creation': 'if (this.creation !== undefined) return this.creation' in text,
    }
lines={k:line_no(main_new,k) for k in ['let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];','KeyBinding::new("secondary-t", NewTerminal, None)','vec!["⌥", "⌘", "P"]','fn open_dock_page','active_tab_kind.as_deref() == Some("browser")','sidebar_copy(cx, "tab.unavailable", &[])','fn ensure_browser_view','fn open_browser_page']}
res={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':NEW,'fleet45_commit':OLD,'unchanged_files_since_fleet45':file_same,'regions':region_results,'candidate_pattern_checks':dict(patterns),'oracle_marker_checks':oracle,'main_line_markers':lines}
(OUT/'static-analysis.json').write_text(json.dumps(res,indent=2,sort_keys=True))
print(json.dumps(res,sort_keys=True))
