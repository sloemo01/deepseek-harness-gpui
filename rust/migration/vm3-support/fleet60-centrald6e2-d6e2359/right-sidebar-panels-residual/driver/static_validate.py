#!/usr/bin/env python3
"""Exact-commit static validation for fleet60 right-sidebar panels."""
import hashlib,json,pathlib,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-panels-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'; ORACLE_REPO='/Users/devin/repos/deepseek-harness'
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'; BASE='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE=subprocess.check_output(['git','-C',ORACLE_REPO,'rev-parse','HEAD'],text=True).strip()
MAIN='rust/apps/dsh-gpui/src/main.rs'; SHORTCUTS='rust/apps/dsh-gpui/src/shortcuts.rs'; WEBKIT='rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs'; VIEW='rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs'; FRAME='rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs'; CONTROLLER='rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs'; TERMINAL_VIEW='rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs'; LAYOUT='rust/crates/client/ui-core/src/layout/mod.rs'
commands=[]
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def git(repo,args):
 cmd=['git','-C',repo,*args]; commands.append(' '.join(cmd))
 return subprocess.check_output(cmd,text=True,stderr=subprocess.PIPE)
def show(repo,commit,path): return git(repo,['show',f'{commit}:{path}'])
def blob(repo,commit,path):
 try:return show(repo,commit,path)
 except subprocess.CalledProcessError:return None
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(repo,commit,path): return show(repo,commit,path).splitlines()
def first(ls,needle,start=1):
 for i,l in enumerate(ls,1):
  if i>=start and needle in l:return i
 return None
def write_excerpt(repo,commit,path,ranges,name):
 ls=lines(repo,commit,path); out=[]
 for a,b,label in ranges:
  out.append(f'--- {path}:{a}-{b} {label} (commit {commit})\n')
  for i in range(a,min(b,len(ls))+1):out.append(f'{i}: {ls[i-1]}\n')
 (ART/'excerpts'/name).write_text(''.join(out))
def main():
 (ART/'logs').mkdir(parents=True,exist_ok=True); (ART/'excerpts').mkdir(parents=True,exist_ok=True)
 ml=lines(RUST,CAND,MAIN); main='\n'.join(ml)+'\n'; sl=lines(RUST,CAND,SHORTCUTS); shortcuts='\n'.join(sl)+'\n'
 webkit=show(RUST,CAND,WEBKIT); view=show(RUST,CAND,VIEW)
 support=[MAIN,SHORTCUTS,FRAME,CONTROLLER,VIEW,WEBKIT,TERMINAL_VIEW,'rust/crates/api/terminal-controller/src/units/u004c/client.rs','rust/crates/api/terminal-controller/src/units/u004c/model.rs',LAYOUT,'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs']
 blobs={}
 for p in support:
  old=blob(RUST,BASE,p); new=blob(RUST,CAND,p)
  blobs[p]={'fleet58_sha256':sha(old) if old is not None else None,'candidate_sha256':sha(new) if new is not None else None,'identical_to_fleet58':old==new,'present_in_fleet58':old is not None,'present_in_candidate':new is not None}
 browser_branch=first(ml,'} else if active_tab_kind.as_deref() == Some("browser")')
 guide_start=first(ml,'let mut guide = div()',browser_branch or 1)
 browser_method_start=first(ml,'fn open_browser_page')
 browser_method_end=first(ml,'fn active_browser_workspace',browser_method_start)
 browser_method='\n'.join(ml[(browser_method_start or 1)-1:(browser_method_end or 1)-1])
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
  'guide_plain_justify_center':guide_start is not None and '.justify_center()' in '\n'.join(ml[guide_start-1:guide_start+20]),
  'guide_safe_center_present':'safe_center' in main or 'safe center' in main,
  'unknown_kind_falls_to_guide_else':'} else {\n            let description = terminal_copy' in main,
  'open_browser_page_always_new_uuid':'let id = uuid::Uuid::new_v4().to_string();' in browser_method,
  'open_browser_page_dedupes_existing':'open_dock_page("browser"' in browser_method,
  'open_browser_page_closes_source_guide':'close(&guide_key)' in browser_method,
  'browser_views_session_keyed':'browser_views: HashMap<(String, String), Entity<BrowserTabView>>' in main,
  'browser_stores_session_keyed':'browser_stores: HashMap<String, SharedBrowserStore>' in main,
  'browser_workspace_key_present':'fn browser_workspace_key(' in main,
  'browser_workspace_key_waits_for_readiness': 'await' in main[main.index('fn browser_workspace_key'):main.index('#[derive(Clone, Debug, PartialEq, Eq)]\nenum FileWorkspaceTarget')],
  'browser_storage_tests_present':'browser_storage_uses_registered_cwd_and_isolates_ungrouped_sessions' in main and 'browser_occurrences_are_owned_by_their_sessions' in main,
  'webkit_file_present':True,
  'webkit_attached_in_integrated_shell':'view.attach_webkit(' in main,
  'webkit_real_wkwebview':'WKWebView' in webkit and 'loadRequest' in webkit,
  'webkit_load_finish_failure_events':'webView:didFinishNavigation:' in webkit and 'didFailNavigation:withError:' in webkit,
  'webkit_visibility_synced':'sync_browser_visibility' in main and 'set_webkit_visible' in main,
  'webkit_workspace_scoped_nonpersistent_store':'nonPersistentDataStore' in webkit and 'WebKitStores' in webkit and 'workspace' in webkit,
  'browser_start_placeholder_present':'} else if target.is_none() {' in view and 'text(cx, "start")' in view,
  'browser_sandbox_state_native':'sandbox_enabled: None' in webkit,
 }
 refs={
  'browser_workspace_key':first(ml,'fn browser_workspace_key'),
  'open_browser_page':first(ml,'fn open_browser_page'),
  'active_browser_workspace':first(ml,'fn active_browser_workspace'),
  'ensure_browser_view':first(ml,'fn ensure_browser_view'),
  'sync_browser_visibility':first(ml,'fn sync_browser_visibility'),
  'browser_body_branch':browser_branch,
  'browser_guide_entry':first(ml,'id("guide-entry-browser")'),
  'more_menu_zero_entries':first(ml,'let menu_entries: [SidebarMenuEntry'),
  'keybinding_cmd_t':first(ml,'KeyBinding::new("secondary-t", NewTerminal, None)'),
  'keybinding_files':first(ml,'KeyBinding::new("secondary-shift-f", ToggleFiles, None)'),
  'visible_files_chip':first(ml,'vec!["⌥", "⌘", "P"]'),
  'guide_plain_center':None,
  'rightbar_default_ratio_expression':first(ml,'layout::RIGHTBAR_MIN.max((viewport * layout::RIGHTBAR_DEFAULT_RATIO).round())'),
  'browser_storage_test':first(ml,'fn browser_storage_uses_registered_cwd'),
  'browser_ownership_test':first(ml,'fn browser_occurrences_are_owned'),
 }
 if guide_start:
  refs['guide_plain_center']=next((i for i in range(guide_start,guide_start+24) if '.justify_center()' in ml[i-1]),None)
 write_excerpt(RUST,CAND,MAIN,[(2393,2410,'Browser workspace storage key resolution'),(14011,14122,'Browser opening, session/workspace ownership, WebKit attach, host and visibility synchronization'),(16341,16366,'Browser body readiness/unavailable branch'),(16367,16830,'Start guide geometry, shell chooser, Files/Terminal/Browser cards, More menu'),(21470,21540,'integrated key bindings'),(20866,20895,'right-sidebar width solve and browser visibility'),(22432,22496,'Browser workspace storage/session ownership unit tests')],'main-browser-guide-keys-layout.txt')
 write_excerpt(RUST,CAND,WEBKIT,[(45,53,'workspace-scoped native stores/host alias policy'),(210,285,'WKWebView workspace-scoped nonpersistent store construction and content rule installation'),(286,370,'native presentation, hiding and loading'),(400,435,'observed native state')],'webkit.txt')
 write_excerpt(RUST,CAND,VIEW,[(75,190,'native attach/event/loading methods'),(348,535,'Browser chrome, toolbar and native viewport presentation')],'browser-view.txt')
 write_excerpt(RUST,CAND,FRAME,[(56,69,'carrier-neutral render request contract'),(121,123,'pending requests'),(176,203,'load completion and failure')],'browser-frame.txt')
 write_excerpt(RUST,CAND,TERMINAL_VIEW,[(239,327,'implemented but unintegrated missing-terminal body')],'terminal-view.txt')
 write_excerpt(RUST,CAND,LAYOUT,[(1,70,'layout constants and compute_columns')],'ui-core-layout.txt')
 write_excerpt(RUST,CAND,SHORTCUTS,[(239,326,'native shortcut registry; no browser.new')],'gpui-shortcut-registry.txt')
 oracle_specs=[('packages/client/ui-sidebar-browser/src/client/definition.tsx',15,26),('packages/client/ui-sidebar-browser/src/client/index.ts',44,66),('packages/client/ui-sidebar-browser/src/client/electron/workspace.ts',1,34),('packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts',139,155),('packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx',116,130),('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',132,171),('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',4,28),('packages/client/ui-sidebar-files/src/client/index.ts',130,142),('packages/client/ui-sidebar-terminal/src/client/terminal.tsx',31,55),('packages/client/ui-layout/src/client/columns.ts',11,63),('packages/api/terminal-controller/src/client/model.ts',124,152),('packages/api/terminal-controller/src/terminal.ts',85,121)]
 out=[]
 for path,a,b in oracle_specs:
  try:ols=lines(ORACLE_REPO,ORACLE,path)
  except Exception as e:out.append(f'--- {path} unavailable {e}\n');continue
  out.append(f'--- {path}:{a}-{b} (oracle {ORACLE})\n')
  for i in range(a,min(b,len(ols))+1):out.append(f'{i}: {ols[i-1]}\n')
 (ART/'excerpts/oracle-numbered-excerpts.txt').write_text(''.join(out))
 analysis={
  'lane':'right-sidebar-panels-residual','candidate_commit':CAND,'fleet58_baseline_commit':BASE,'oracle_commit':ORACLE,'generated_at':utc(),
  'method':'exact candidate facts read with git show at d6e23593aa48c69ef4e823a842eaddb61d2ad200; TypeScript/React oracle read at exact HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96; no mutable parent-branch content used for candidate facts',
  'mechanical_checks':checks,'candidate_line_refs':refs,'support_file_blob_identity':blobs,
  'oracle_refs':{
   'browser_registration':['packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true','packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser'],
   'browser_rendering':['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129 live viewport, restore card, loading/start placeholders'],
   'browser_workspace_storage':['packages/client/ui-sidebar-browser/src/client/electron/workspace.ts:10-32 waits for authoritative ready Workspace list then returns cwd:<path> or session:<id>','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:145-147 frame initialization awaits workspace key before acquiring guest'],
   'guide_behavior':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and closes the guide','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-171 More menu receives registered entries and pin state','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 14px gap, safe center, padding, trailing 10% spacer'],
   'files_shortcut':['packages/client/ui-sidebar-files/src/client/index.ts:130-139 workspace.files desktop primary+KeyP'],
   'terminal_missing_state':['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/action'],
   'terminal_runtime':['packages/api/terminal-controller/src/terminal.ts:85-121 attach returns baseline/output and exclusive input control'],
   'layout':['packages/client/ui-layout/src/client/columns.ts:11-31 constants; columns.ts:55-63 computeColumns']},
  'fleet58_to_candidate_delta':'main.rs, Browser view.rs, and Browser webkit.rs changed; shortcuts.rs, terminal view/controller/model, layout, and shortcut ordering files are byte-identical to fleet58. Candidate adds workspace-scoped shared WKWebsiteDataStore instances, session-keyed Browser stores/views, workspace-key resolution, visibility filtering by owning session, and unit tests for those semantics.'
 }
 (ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
 (ART/'logs/static-mechanical-checks.log').write_text(json.dumps({'utc':utc(),'candidate_commit':CAND,'checks':checks,'candidate_line_refs':refs},indent=2,sort_keys=True))
 (ART/'logs/commands.log').write_text('\n'.join(commands)+'\n')
 print(json.dumps({'ok':True,'oracle':ORACLE,'checks':checks,'refs':refs},sort_keys=True))
if __name__=='__main__':main()
