#!/usr/bin/env python3
"""Exact-commit static validation for fleet58 right-sidebar panels."""
import hashlib,json,pathlib,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/right-sidebar-panels-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'; ORACLE_REPO='/Users/devin/repos/deepseek-harness'
CAND='725e33f29b3c3e336fa9aade145c7de68d95701b'; PREV='4265dcaee0524760e053106a80a1dab890e3831f'; ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MAIN='rust/apps/dsh-gpui/src/main.rs'; WEBKIT='rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs'; VIEW='rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs'; FRAME='rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs'; CONTROLLER='rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs'; TERMINAL_VIEW='rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs'; LAYOUT='rust/crates/client/ui-core/src/layout/mod.rs'; SHORTCUTS='rust/apps/dsh-gpui/src/shortcuts.rs'
commands=[]
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def git(repo,args):
 cmd=['git','-C',repo,*args]; commands.append(' '.join(cmd))
 return subprocess.check_output(cmd,text=True,stderr=subprocess.PIPE)
def show(repo,commit,path): return git(repo,['show',f'{commit}:{path}'])
def blob(repo,commit,path):
 try:return git(repo,['show',f'{commit}:{path}'])
 except subprocess.CalledProcessError:return None
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(repo,commit,path): return show(repo,commit,path).splitlines()
def find(ls,needle): return [{'line':i,'text':l.strip()} for i,l in enumerate(ls,1) if needle in l]
def excerpt(repo,commit,path,ranges,name):
 ls=lines(repo,commit,path); out=[]
 for a,b,label in ranges:
  out.append(f'--- {path}:{a}-{b} {label}\n')
  for i in range(a,min(b,len(ls))+1):out.append(f'{i}: {ls[i-1]}\n')
 (ART/'excerpts'/name).write_text(''.join(out))
def main():
 (ART/'logs').mkdir(parents=True,exist_ok=True); (ART/'excerpts').mkdir(parents=True,exist_ok=True)
 ml=lines(RUST,CAND,MAIN); main='\n'.join(ml)+'\n'
 shortcuts=show(RUST,CAND,SHORTCUTS)
 webkit=show(RUST,CAND,WEBKIT); view=show(RUST,CAND,VIEW)
 # Exact blob continuity from immediate fleet57 baseline.
 support=[MAIN,SHORTCUTS,FRAME,CONTROLLER,VIEW,WEBKIT,TERMINAL_VIEW,'rust/crates/api/terminal-controller/src/units/u004c/client.rs','rust/crates/api/terminal-controller/src/units/u004c/model.rs',LAYOUT,'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs']
 blobs={}
 for p in support:
  old=blob(RUST,PREV,p); new=blob(RUST,CAND,p)
  blobs[p]={'fleet57_sha256':sha(old) if old is not None else None,'candidate_sha256':sha(new) if new is not None else None,'identical_to_fleet57':old==new,'present_in_fleet57':old is not None}
 checks={
  'browser_guide_entry_present_macos':'id("guide-entry-browser")' in main,
  'browser_guide_click_opens_browser':'this.open_browser_page();' in main,
  'browser_new_command_or_action_present':'browser.new' in main or 'NewBrowser' in main,
  'browser_new_in_native_shortcut_registry':'browser.new' in shortcuts,
  'cmd_t_bound_to_new_terminal':'KeyBinding::new("secondary-t", NewTerminal, None)' in main,
  'files_bound_to_secondary_shift_f':'KeyBinding::new("secondary-shift-f", ToggleFiles, None)' in main,
  'visible_files_chip_is_option_command_p':'vec!["⌥", "⌘", "P"]' in main,
  'integrated_more_menu_entries_zero':'let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];' in main,
  'terminal_body_view_reference_in_integrated_main':'TerminalBodyView' in main,
  'missing_terminal_copy_reference_in_integrated_main':'missingTerminal' in main,
  'guide_plain_justify_center':'.justify_center()' in main[main.index('let mut guide = div()',main.index('} else if active_tab_kind.as_deref() == Some("browser")')):main.index('let mut surface = div()',main.index('} else if active_tab_kind.as_deref() == Some("browser")'))],
  'guide_safe_center_present':'safe_center' in main or 'safe center' in main,
  'unknown_kind_falls_to_guide_else':'} else {\n            let description = terminal_copy' in main,
  'open_browser_page_always_new_uuid':'let id = uuid::Uuid::new_v4().to_string();' in main[main.index('fn open_browser_page'):main.index('fn ensure_browser_view')],
  'open_browser_page_dedupes_existing':'open_dock_page("browser"' in main,
  'webkit_file_present':True,
  'webkit_attached_in_integrated_shell':'view.attach_webkit(' in main,
  'webkit_real_wkwebview':'WKWebView' in webkit and 'loadRequest' in webkit,
  'webkit_load_finish_failure_events':'webView:didFinishNavigation:' in webkit and 'didFailNavigation:withError:' in webkit,
  'webkit_visibility_synced':'sync_browser_visibility' in main and 'set_webkit_visible' in main,
  'browser_start_placeholder_present':'} else if target.is_none() {' in view and 'text(cx, "start")' in view,
  'browser_sandbox_state_native':'sandbox_enabled: None' in webkit,
 }
 # Browser open_dock dedupe branch for files: record exact facts.
 browser_method=main[main.index('    fn open_browser_page'):main.index('    fn ensure_browser_view')]
 checks['open_browser_page_closes_source_guide']='close(&guide_key)' in browser_method
 # Exact line references.
 def first(needle,source_lines=ml):
  f=find(source_lines,needle); return f[0]['line'] if f else None
 refs={
  'browser_methods':[first('fn open_browser_page'),first('fn ensure_browser_view'),first('fn sync_browser_host'),first('fn sync_browser_visibility')],
  'browser_body_branch':first('} else if active_tab_kind.as_deref() == Some("browser")'),
  'browser_guide_entry':first('id("guide-entry-browser")'),
  'more_menu_zero_entries':first('let menu_entries: [SidebarMenuEntry'),
  'keybinding_cmd_t':first('KeyBinding::new("secondary-t", NewTerminal, None)'),
  'keybinding_files':first('KeyBinding::new("secondary-shift-f", ToggleFiles, None)'),
  'rightbar_default_ratio_expression':first('layout::RIGHTBAR_MIN.max((viewport * layout::RIGHTBAR_DEFAULT_RATIO).round())'),
  'terminal_integrated_error_footer':first('let issue_error = state'),
  'guide_plain_center':first('.justify_center()',ml[first('let mut guide = div()')-1:] ) if first('let mut guide = div()') else None,
 }
 # correct guide center line absolute
 browser_branch_pos=main.index('} else if active_tab_kind.as_deref() == Some("browser")')
 guide_start=main[:browser_branch_pos].count('\n')+main[browser_branch_pos:].index('let mut guide = div()')//1
 # convert byte-ish relative search to exact line by scanning instead
 guide_start=next((i for i,l in enumerate(ml,1) if i>refs['browser_body_branch'] and 'let mut guide = div()' in l),None)
 refs['guide_plain_center']=next((i for i in range(guide_start,guide_start+25) if '.justify_center()' in ml[i-1]),None)
 # File excerpts at exact candidate lines.
 excerpt(RUST,CAND,MAIN,[(13984,14082,'Browser opening, WebKit attach, host and visibility synchronization'),(16299,16315,'Browser body readiness branch'),(16316,16805,'Start guide, shell chooser, Files/Terminal/Browser cards, More menu'),(21415,21492,'integrated key bindings'),(20817,20843,'right-sidebar width solve and browser visibility')],'main-browser-guide-keys-layout.txt')
 excerpt(RUST,CAND,WEBKIT,[(45,53,'host alias policy'),(204,276,'WKWebView construction and content rule installation'),(279,360,'native presentation, hiding and loading'),(392,424,'observed native state')],'webkit.txt')
 excerpt(RUST,CAND,VIEW,[(75,180,'native attach/event/loading methods'),(348,529,'Browser chrome, toolbar and native viewport presentation')],'browser-view.txt')
 excerpt(RUST,CAND,FRAME,[(56,69,'carrier-neutral render request contract'),(121,123,'pending requests'),(176,203,'load completion and failure')],'browser-frame.txt')
 excerpt(RUST,CAND,TERMINAL_VIEW,[(239,327,'implemented but unintegrated missing-terminal body')],'terminal-view.txt')
 excerpt(RUST,CAND,LAYOUT,[(1,70,'layout constants and compute_columns')],'ui-core-layout.txt')
 excerpt(RUST,CAND,SHORTCUTS,[(239,326,'native shortcut registry; no browser.new')],'gpui-shortcut-registry.txt')
 # Oracle excerpts.
 oracle_specs=[('packages/client/ui-sidebar-browser/src/client/definition.tsx',15,26),('packages/client/ui-sidebar-browser/src/client/index.ts',46,64),('packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx',116,130),('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',138,171),('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',4,28),('packages/client/ui-sidebar-files/src/client/index.ts',130,139),('packages/client/ui-sidebar-terminal/src/client/terminal.tsx',31,45),('packages/client/ui-layout/src/client/columns.ts',11,63),('packages/api/terminal-controller/src/client/model.ts',124,152),('packages/api/terminal-controller/src/terminal.ts',85,121)]
 out=[]
 for path,a,b in oracle_specs:
  try:ls=lines(ORACLE_REPO,ORACLE,path)
  except Exception as e:out.append(f'--- {path} unavailable {e}\n');continue
  out.append(f'--- {path}:{a}-{b}\n')
  for i in range(a,min(b,len(ls))+1):out.append(f'{i}: {ls[i-1]}\n')
 (ART/'excerpts/oracle-numbered-excerpts.txt').write_text(''.join(out))
 analysis={
  'lane':'right-sidebar-panels-residual','candidate_commit':CAND,'fleet57_baseline_commit':PREV,'oracle_commit':ORACLE,'generated_at':utc(),
  'method':'exact candidate facts read with git show at 725e33f29b3c3e336fa9aade145c7de68d95701b; TypeScript/React oracle read at 4b399c39a6d1479cd84ca591b4d7c88e24d38a96; no mutable parent-branch content used for candidate facts',
  'mechanical_checks':checks,'candidate_line_refs':refs,'support_file_blob_identity':blobs,
  'oracle_refs':{
   'browser_registration':['packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true','packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser'],
   'browser_rendering':['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129 live viewport, restore card, loading/start placeholders'],
   'guide_behavior':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and closes the guide','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-171 More menu receives registered entries and pin state','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 14px gap, safe center, padding, trailing 10% spacer'],
   'files_shortcut':['packages/client/ui-sidebar-files/src/client/index.ts:130-139 workspace.files desktop primary+KeyP'],
   'terminal_missing_state':['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/action'],
   'layout':['packages/client/ui-layout/src/client/columns.ts:11-31 constants; columns.ts:55-63 computeColumns']},
  'fleet57_delta':'central 725e33f2 adds guide-entry-browser, open_browser_page multiple-instance construction, macOS WebKit carrier attach/present/hide/load event plumbing, browser_host synchronization, and native visibility synchronization. shortcuts.rs, terminal view/controller/model, layout, and shortcut ordering files are byte-identical to fleet57 central 4265dcae.'
 }
 (ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
 (ART/'logs/static-mechanical-checks.log').write_text(json.dumps({'utc':utc(),'candidate_commit':CAND,'checks':checks,'candidate_line_refs':refs},indent=2,sort_keys=True))
 (ART/'logs/commands.log').write_text('\n'.join(commands)+'\n')
 print(json.dumps({'ok':True,'checks':checks},sort_keys=True))
if __name__=='__main__':main()
