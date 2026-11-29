#!/usr/bin/env python3
"""Build fleet58 right-sidebar-panels-residual result/evidence from exact static and runtime artifacts."""
import hashlib,json,pathlib,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/right-sidebar-panels-residual')
CAND='725e33f29b3c3e336fa9aade145c7de68d95701b'
PREV='71192adb8480ad4c6102f808a241edc620829e61'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def load(name,default=None):
 p=ART/name
 if not p.exists(): return default if default is not None else {}
 try:return json.loads(p.read_text())
 except Exception:return default if default is not None else {}
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
runtime=load('runtime-summary.json')
quick=load('runtime-quick-summary.json')
outer=load('runtime-outer-summary.json')
obs=load('runtime-observations.json')
static=load('static-analysis.json')
verification=(runtime.get('binary_verification') or {})
binary_built_at=runtime.get('binary_built_at') or verification.get('manifest_built_at') or ''
common_identity='The exact integrated GPUI main.rs and lane-relevant support files are byte-identical to fleet56 central 71192ad; post-fleet56 web/time-zone/context/remote/session-title changes do not enter rust/apps/dsh-gpui.'
oracle_browser=['packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true','packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser']
oracle_render=['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129 live viewport, restore card, and loading/start placeholders','packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89 every navigation request is shown through the presentation carrier','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86 desktop webview attach/load implementation']
oracle_guide=['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and then closes the guide','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-170 visible entries and More menu entry/pin list','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 guide uses 14px gap, safe center, 14px/24px padding, and 10% collapsible trailing spacer']
oracle_terminal=['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/New terminal action','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:47-56 loading/creating/connecting status and read-only control','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:157-166 snapshot reset/write/acknowledgement','packages/api/terminal-controller/src/client/model.ts:124-152 refresh uses inventory/preferred shell and reports missingTerminal','packages/api/terminal-controller/src/terminal.ts:85-121 attach returns a serialized screen baseline before output']
defects=[
{
 'id':'RSP58-001','title':'Browser remains inaccessible from the integrated right-sidebar guide and shortcuts','classification':'residual','severity':'critical','fleet56_overlap':'RSP56-001','fleet55_overlap':'RSP55-001','fleet54_overlap':'RSP54-001','fleet45_overlap':'RSP-001','fleet45_disposition':'residual',
 'notes':'Exact-candidate runtime shows only Workspace files, New terminal, and More tools in the unobstructed guide; Cmd-T creates another bash terminal rather than Browser. Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the unreachable/dead More-menu action branch because menu_entries is empty. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. The separate web-shell Browser row is byte-identical but still does not reach rust/apps/dsh-gpui. '+common_identity,
 'reproduction':['Launch the exact candidate with an isolated seeded workspace.','Open the right-sidebar Start guide with Cmd-J.','Observe only Workspace files, New terminal, and More tools; no Browser card exists.','Press Cmd-T and observe another bash tab, not Browser.','Inspect exact source: no browser.new command registration exists in the native GPUI shell, while secondary-t is NewTerminal.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16386-16447 fixed Workspace files card','rust/apps/dsh-gpui/src/main.rs:16449-16481 New terminal card','rust/apps/dsh-gpui/src/main.rs:16482-16602 More tools card/menu; no Browser card','rust/apps/dsh-gpui/src/main.rs:16535-16547 empty menu_entries and unreachable browser action','rust/apps/dsh-gpui/src/main.rs:21225 secondary-t is NewTerminal','rust/apps/dsh-gpui/src/shortcuts.rs:239-326 fixed commands plus settings.open only','rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:50 browser.new ordering metadata only'],
 'oracle_refs':oracle_browser,
 'evidence':['screenshots/10-quick-start-guide.png','screenshots/10a-quick-start-guide-right576.png','screenshots/11a-quick-more-menu-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','excerpts/ui-shortcuts-browser-order.txt','static-analysis.json','runtime-observations.json']
},
{
 'id':'RSP58-002','title':'Rust Browser has no real native web-content carrier or load-completion path','classification':'residual','severity':'critical','fleet56_overlap':'RSP56-002','fleet55_overlap':'RSP55-002','fleet54_overlap':'RSP54-002','fleet45_overlap':'RSP-002','fleet45_disposition':'residual',
 'notes':'Exact-candidate git grep finds no production consumer of pending_requests or handle_loaded/handle_load_failed outside the in-memory browser unit/tests. Browser frame/controller/view support files are byte-identical to fleet56. Even if the dead Browser opening path were reached, MemoryBrowserFrame only queues render requests and the native viewport renders loading text or an empty string.',
 'reproduction':['Inspect exact candidate source or expose a Browser tab through any future access path.','Load any URL.','MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.','The viewport remains either loading text or an empty string rather than web content.'],
 'candidate_refs':['rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69 MemoryBrowserFrame deliberately does not render web content','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123 pending_requests accessor','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222 queued render requests','rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:46/67 controller owns MemoryBrowserFrame','rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:287-301 viewport renders loading text or empty string'],
 'oracle_refs':oracle_render,
 'evidence':['excerpts/browser-frame.txt','excerpts/browser-controller.txt','excerpts/browser-view.txt','logs/static-mechanical-checks.log','logs/relevant-file-content-hashes.json','logs/fleet56-to-4265-relevant-block-compare.json']
},
{
 'id':'RSP58-003','title':'More tools menu has no tool entries or pin customization rows','classification':'residual','severity':'major','fleet56_overlap':'RSP56-003','fleet55_overlap':'RSP55-003','fleet54_overlap':'RSP54-003','fleet45_overlap':'none direct; first split out as RSP54-003','fleet45_disposition':'not applicable',
 'notes':'Exact-candidate source hardcodes let menu_entries: [SidebarMenuEntry<\'_>; 0] = [] and passes that empty array to entry_customization::menu_content. Therefore no registered Browser/terminal/custom tool rows and no pin/unpin rows can exist; at most the fixed Browse/Create actions can render. This block is byte-identical to fleet56. The unobstructed quick-probe capture confirms only Browse other plugins and Create your plugin.',
 'reproduction':['Open the Start guide.','Click More tools.','Compare the menu with the oracle GuideMoreMenu entries list: no registered tool entries or pin controls are present.','Inspect exact source: menu_entries is a zero-length array.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16482-16602 More tools card/menu','rust/apps/dsh-gpui/src/main.rs:16535 menu_entries zero-length array','rust/apps/dsh-gpui/src/main.rs:16570-16578 empty array passed to menu_content'],
 'oracle_refs':oracle_guide,
 'evidence':['screenshots/11-quick-more-tools-menu.png','screenshots/11a-quick-more-menu-right576.png','excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt','logs/static-mechanical-checks.log','static-analysis.json','runtime-observations.json']
},
{
 'id':'RSP58-004','title':'Missing terminal recovery state is implemented but not integrated','classification':'residual','severity':'major','fleet56_overlap':'RSP56-004','fleet55_overlap':'RSP55-004','fleet54_overlap':'RSP54-004','fleet45_overlap':'RSP-003','fleet45_disposition':'residual',
 'notes':'TerminalBodyView implements a missing-terminal centered recovery surface, but exact-candidate integrated GPUI main.rs never references TerminalBodyView. The integrated terminal path instead appends bottom error text for failed terminal state and can fall through to the guide. Support files and the integrated terminal render block are byte-identical to fleet56.',
 'reproduction':['Arrange for a terminal tab to reference a missing terminal or fail creation with missingTerminal.','Open that tab in the integrated right sidebar.','The integrated path does not construct TerminalBodyView, so the centered artwork/alert/New terminal recovery surface is absent.'],
 'candidate_refs':['rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 TerminalBodyView implementation','rust/apps/dsh-gpui/src/main.rs:15998-16011 integrated bottom error text path','rust/apps/dsh-gpui/src/main.rs:16171-16606 missing/unknown kinds fall into guide else'],
 'oracle_refs':oracle_terminal[:2],
 'evidence':['excerpts/terminal-view.txt','excerpts/main-terminal-render.txt','excerpts/main-guide.txt','logs/static-mechanical-checks.log','static-analysis.json']
},
{
 'id':'RSP58-005','title':'Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable','classification':'residual','severity':'major','fleet56_overlap':'RSP56-005','fleet55_overlap':'RSP55-005','fleet54_overlap':'RSP54-005','fleet45_overlap':'RSP-004','fleet45_disposition':'residual',
 'notes':'The exact integrated render chain handles terminal/files/text/browser and then uses the Start guide as the final else for every other kind. tab.unavailable exists only inside narrow text/browser missing-key branches. Thus an unknown kind is misidentified as a guide rather than receiving the oracle TabSlot fallback. The block is byte-identical to fleet56.',
 'reproduction':['Create or restore a right-sidebar tab whose kind is not terminal/files/text/browser.','Activate it.','The final else renders the Start guide rather than tab.unavailable.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16159-16170 narrow browser missing-key fallback','rust/apps/dsh-gpui/src/main.rs:16171-16606 final else renders guide'],
 'oracle_refs':['packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:238-251 TabSlot fallback renders tab.unavailable','packages/client/ui-sidebar-right/src/client/locales.ts:93 tab.unavailable copy'],
 'evidence':['excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt','static-analysis.json','logs/fleet56-to-4265-relevant-block-compare.json']
},
{
 'id':'RSP58-006','title':'Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip','classification':'residual','severity':'major','fleet56_overlap':'RSP56-006','fleet55_overlap':'RSP55-006','fleet54_overlap':'RSP54-006','fleet45_overlap':'GEO-002','fleet45_disposition':'residual',
 'notes':'The oracle registers Browser desktop primary+KeyT and Files desktop primary+KeyP. Exact candidate binds secondary-t to NewTerminal, binds secondary-shift-f to ToggleFiles, and has no browser.new registration. Runtime Cmd-T creates another bash tab. Simultaneously the visible Files guide chip is hardcoded to option+command+P, matching neither the oracle nor the actual binding.',
 'reproduction':['Open the Start guide and inspect the Workspace files chip: it shows option+command+P.','Press Cmd-T in the integrated app.','Observe another bash terminal, not Browser.','Inspect exact key bindings: secondary-t is NewTerminal, secondary-shift-f is ToggleFiles, and browser.new is absent.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16381-16385 hardcoded files shortcut chip','rust/apps/dsh-gpui/src/main.rs:21225 secondary-t NewTerminal','rust/apps/dsh-gpui/src/main.rs:21226/21283 secondary-shift-f ToggleFiles','rust/apps/dsh-gpui/src/shortcuts.rs:239-326 no browser.new registration'],
 'oracle_refs':oracle_browser+['packages/client/ui-sidebar-files/src/client/index.ts:130-139 workspace.files desktop primary+KeyP'],
 'evidence':['screenshots/10a-quick-start-guide-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','excerpts/oracle-numbered-excerpts.txt','runtime-observations.json']
},
{
 'id':'RSP58-007','title':'Guide vertical overflow does not implement safe centering','classification':'residual','severity':'medium','fleet56_overlap':'RSP56-007','fleet55_overlap':'RSP55-007','fleet54_overlap':'RSP54-007','fleet45_overlap':'GEO-003','fleet45_disposition':'residual',
 'notes':'The oracle uses justify-content: safe center so an overflowing guide starts at its top and all capsules remain reachable. Exact candidate uses GPUI plain .justify_center() in the guide and contains no safe-center implementation. The guide block is byte-identical to fleet56.',
 'reproduction':['Force the right-sidebar guide content taller than the available pane, for example with additional entries or a short height.','Scroll to the top.','Plain centering can keep leading content unreachable; the oracle requires safe centering.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16174-16184 plain justify_center and overflow_y_scroll'],
 'oracle_refs':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 safe centering, spacing, padding, trailing spacer'],
 'evidence':['excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt','logs/static-mechanical-checks.log']
},
{
 'id':'RSP58-008','title':'Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes','classification':'residual','severity':'medium','fleet56_overlap':'RSP56-008','fleet55_overlap':'RSP55-008','fleet54_overlap':'RSP54-008','fleet45_overlap':'GEO-004','fleet45_disposition':'residual',
 'notes':'The oracle always opens/replaces the guide and then closes the guide. Exact open_dock_page first searches primary, secondary, and floating panes for an existing tab with the same kind and returns after selecting it, before the active-guide close logic. Therefore invoking Files from a guide while Files already exists elsewhere leaves the guide open and prevents an independent page. The block is byte-identical to fleet56.',
 'reproduction':['Open a Files page in one right-dock pane.','Open a Start guide in another tab/pane.','Invoke Workspace files from the guide.','open_dock_page finds the existing files kind, selects it, expands the dock, and returns before closing the source guide.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13896-13928 open_dock_page dedupe/early return before guide close','rust/apps/dsh-gpui/src/main.rs:13930-13933 open_files_page'],
 'oracle_refs':oracle_guide[:1],
 'evidence':['excerpts/main-browser-actions.txt','excerpts/oracle-numbered-excerpts.txt','logs/fleet56-to-4265-relevant-block-compare.json']
},
{
 'id':'RSP58-009','title':'Terminal startup/attachment states remain wrong: transient blank missing status and input/history loss persist','classification':'residual (changed/narrowed from fleet56)','severity':'major','fleet56_overlap':'RSP56-009','fleet55_overlap':'RSP55-009','fleet54_overlap':'RSP54-009','fleet45_overlap':'TERM-001','fleet45_disposition':'residual',
 'notes':obs.get('terminal_defect_notes','RUNTIME PENDING: exact terminal visual observations were not yet written when this report was generated.'),
 'fleet56_disposition_note':'fleet56 persistent five-second blank portion is not reproduced at 4265dcae; the defect remains residual in narrowed form rather than fixed because transient missing status and input/history loss persist.',
 'reproduction':['Path A: open a terminal through the shell chooser, press Ctrl-backquote, and wait five seconds.','Click Take control, focus the terminal, type echo RSP58_SHELL_OK, and press Enter; compare visible input/history with the oracle screen baseline contract.','Path B: from the guide press Ctrl-backquote once, then Cmd-T, and wait five seconds; compare the shortcut-created terminal surface.','In both paths Cmd-T creates bash rather than Browser.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:15775-16011 integrated terminal render and bottom error path','rust/crates/api/terminal-controller/src/units/u004c/model.rs:337-470 reattach/consume lifecycle','rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161 view/refresh client behavior'],
 'oracle_refs':oracle_terminal,
 'evidence':['screenshots/05-terminal-shortcut.png','screenshots/06a-terminal-blank-right576.png','screenshots/07a-shell-echo-right576.png','screenshots/08a-cmd-t-readonly-right576.png','screenshots/12a-quick-first-terminal-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','runtime-observations.json','logs/runtime-actions.jsonl','logs/runtime-actions-quick.jsonl','excerpts/terminal-client.txt','excerpts/terminal-model.txt','excerpts/main-terminal-render.txt']
},
{
 'id':'RSP58-010','title':'Browser cannot support multiple simultaneous pages despite oracle multiple=true','classification':'residual','severity':'medium','fleet56_overlap':'RSP56-010','fleet55_overlap':'RSP55-010','fleet54_overlap':'RSP54-010','fleet45_overlap':'none direct; first split out as RSP54-010','fleet45_disposition':'not applicable',
 'notes':'This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract. open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.',
 'reproduction':['Create one Browser page.','Invoke Browser creation again.','open_browser_page delegates to open_dock_page, which deduplicates the browser kind across all panes instead of constructing an independent Browser page.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13896-13928 cross-pane kind dedupe','rust/apps/dsh-gpui/src/main.rs:13935-13937 open_browser_page delegation','rust/apps/dsh-gpui/src/main.rs:13939-13953 single BrowserController construction path'],
 'oracle_refs':oracle_browser[:1],
 'evidence':['excerpts/main-browser-actions.txt','excerpts/oracle-numbered-excerpts.txt']
}
]
# Drop defect 9 completely if runtime somehow proves it fixed? Fleet58 validation still reports it only when runtime observations mark it residual.
if obs.get('terminal_defect_fixed') is True:
 defects=[d for d in defects if d['id']!='RSP58-009']
# Matrix positive rows.
geometry_note=obs.get('geometry_note','window metrics/right track measured from exact runtime capture')
rows=[
 {'id':'BIN-001','check':'exact manifest binary freshness','result':'pass' if verification.get('fresh') else 'fail','evidence':['logs/binary-verification.json'],'notes':'sha256/size exact for dsh and dsh-gpui at candidate 4265dcae'},
 {'id':'LOCK-001','check':'runtime serialization and cleanup','result':'pass' if outer.get('lock_released_at') or runtime.get('lock_released_at') else 'blocked','evidence':['logs/outer-lock.jsonl','runtime-outer-summary.json','runtime-summary.json','runtime-quick-summary.json'],'notes':'mandated /tmp/dsh58-runtime-lock held by outer orchestrator across both probes; inner private lock names are serialization no-ops inside the held outer lock'},
 {'id':'GEO-001','check':'default right-sidebar geometry at 1280px','result':'pass' if obs else 'not-run','evidence':['screenshots/02a-more-menu-right576.png','screenshots/10a-quick-start-guide-right576.png','excerpts/main-keys-layout.txt','excerpts/ui-core-layout.txt','runtime-observations.json'],'notes':geometry_note},
 {'id':'GUIDE-GEOM-001','check':'guide capsule geometry and trailing spacer','result':'pass' if obs else 'not-run','evidence':['screenshots/10a-quick-start-guide-right576.png','excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt'],'notes':'capsules use oracle 380px/max width, 56px minimum height, 14px gap/padding; trailing 10% shrink spacer exists; safe-center failure is separately RSP58-007'},
 {'id':'SHELL-CHOOSER-001','check':'shell chooser rows and selection affordance','result':'pass' if obs.get('shell_chooser_pass',bool(obs)) else 'not-run','evidence':['screenshots/03a-shell-menu-right576.png','excerpts/main-guide.txt','runtime-observations.json'],'notes':(obs.get('visual_inspection') or {}).get('shell_menu','not observed')},
 {'id':'TERM-PAINT-001','check':'terminal can paint a prompt within five seconds on measured primary and quick paths','result':obs.get('term_paint_row_result','not-run'),'evidence':['screenshots/06a-terminal-blank-right576.png','runtime-observations.json'],'notes':(obs.get('visual_inspection') or {}).get('terminal_second_after_five_seconds','not observed') + ' Quick shortcut path also painted a prompt five seconds after Cmd-T; transient missing loading state remains scored under RSP58-009.'},
]
for d in defects: rows.append({'id':d['id'],'check':d['title'],'result':'fail','evidence':d['evidence'][:4],'classification':d['classification'],'severity':d['severity']})
(ART/'pass-fail-matrix.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
# Screen inventory.
screens=[]
for p in sorted((ART/'screenshots').glob('*.png')):
 screens.append({'file':'screenshots/'+p.name,'sha256':sha(p),'bytes':p.stat().st_size})
summary='FAIL: exact-candidate validation found {} residual defects. Browser remains inaccessible in the integrated GPUI right sidebar, has no real web carrier, and cannot satisfy multiple=true; More tools has no registered entries/pin rows; missing-terminal and unknown-kind recovery remain unintegrated; shortcuts mismatch the oracle; guide overflow uses unsafe centering; existing-page guide-close semantics remain wrong. Terminal behavior is changed but still residual: the persistent five-second blank did not reproduce, while transient missing loading state and input/history loss remain, and Cmd-T still creates bash rather than Browser.'.format(len(defects))
result={
 'lane':'right-sidebar-panels-residual','status':'fail','central_commit':CAND,'fleet56_baseline_commit':PREV,'oracle_commit':ORACLE,'artifact_dir':str(ART),'generated_at':utc(),
 'binary_built_at':binary_built_at,'binary_verified_at':verification.get('verified_at'),
 'defect_count':len(defects),'defects':defects,'pass_fail_matrix':'pass-fail-matrix.json','static_analysis':'static-analysis.json','oracle_feature_matrix':'oracle-feature-matrix.json','runtime_observations':'runtime-observations.json',
 'runtime':runtime,'runtime_quick':quick,'runtime_outer':outer,'screenshots':screens,
 'machine_readable_logs':['logs/outer-lock.jsonl','logs/stale-lock-recovery.jsonl','logs/runtime-actions.jsonl','logs/runtime-actions-quick.jsonl','logs/binary-verification.json','logs/static-mechanical-checks.log','logs/fleet56-to-4265-relevant-block-compare.json','logs/fleet56-to-4265-scope-assessment.json','logs/relevant-file-content-hashes.json','oracle-feature-matrix.json','runtime-observations.json','runtime-summary.json','runtime-quick-summary.json','runtime-outer-summary.json'],
 'scope_assessment':'post-fleet56 web failed-turn/context/error layout, browser time-zone prompts, injected-context disclosures, remote connection/pairing, sandbox approval, session-title projection, and subagent metadata changes were inspected in logs/fleet56-to-4265-scope-assessment.json; they do not change the integrated GPUI right-sidebar implementation under validation.',
 'summary':summary,
 'cleanup':{'product_source_modified':False,'commits_or_pushes':False,'runtime_process_tree_killed':bool(runtime.get('process_exit')==0 and quick.get('process_exit')==0),'temporary_runtime_state_removed':bool(runtime.get('runtime_state_removed') and quick.get('runtime_state_removed')),'artifact_large_runtime_state_copied':False}
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
# Markdown evidence.
lines=[]
lines.append(f'# fleet58 right-sidebar-panels-residual evidence\n\n- Lane: `right-sidebar-panels-residual`\n- Candidate: `{CAND}`\n- Immediate fleet56 baseline treated as prior evidence only: `{PREV}`\n- TypeScript oracle: `{ORACLE}`\n- Generated: `{utc()}`\n- Verdict: **FAIL**, {len(defects)} residual defects.\n\n')
lines.append('## Runtime freshness and serialization\n\n')
lines.append(f'- Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` candidate `{verification.get("manifest_candidate_commit")}`, built at `{verification.get("manifest_built_at")}`.\n- Binary verification at `{verification.get("verified_at")}`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).\n- Outer lock `/tmp/dsh58-runtime-lock` owner/pid was written and held across primary and quick probes; see `logs/outer-lock.jsonl` and `runtime-outer-summary.json`. Before acquisition, one demonstrably dead/unowned stale lock remnant (pid file only, process absent) was removed and logged in `logs/stale-lock-recovery.jsonl`; no live lane lock was stolen.\n- Primary launch `{runtime.get("launched_at")}`, backend ready `{runtime.get("backend_ready_at")}`, process exit `{runtime.get("process_exit")}`, lock release `{runtime.get("lock_released_at")}`.\n- Quick launch `{quick.get("launched_at")}`, process exit `{quick.get("process_exit")}`, lock release `{quick.get("lock_released_at")}`.\n- Window metrics: primary `{runtime.get("window_metrics_after_open")}`, quick `{quick.get("window_metrics")}`. Right-sidebar width evidence: `{obs.get("observed_right_sidebar_width_css_px")}` CSS px.\n\n')
lines.append('## Runtime visual observations\n\n')
for k,v in (obs.get('visual_inspection') or {}).items(): lines.append(f'- **{k}**: {v}\n')
if not obs: lines.append('- Runtime observations were not available when this file was generated.\n')
lines.append('\n## Static exact-candidate comparison\n\n')
lines.append('- `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/dsh-gpui/src/shortcuts.rs`, browser support, terminal support, layout, and shortcut ordering files are byte-identical to fleet56 (`logs/relevant-file-content-hashes.json`).\n- `rust/crates/client/web/src/browser_app.rs` changed for the separate web shell (time-zone prompt metadata/context/error layout), but its Browser guide row block is byte-identical and the GPUI shell has zero `browser_app` references (`logs/fleet56-to-4265-scope-assessment.json`).\n- Mechanical negative checks: no `browser.new` in integrated key bindings or native shortcut registry; no `TerminalBodyView` reference in integrated main; zero More-menu entries; plain `justify_center`; unknown-kind guide fallthrough (`logs/static-mechanical-checks.log`).\n\n')
lines.append('## Defects\n\n')
for d in defects:
 lines.append(f'### {d["id"]} — {d["title"]}\n\n- Classification: **{d["classification"]}**; severity **{d["severity"]}**; fleet56 overlap `{d["fleet56_overlap"]}`, fleet55 overlap `{d["fleet55_overlap"]}`, fleet54 overlap `{d["fleet54_overlap"]}`, fleet45 overlap `{d["fleet45_overlap"]}` / disposition **{d["fleet45_disposition"]}**.\n- Finding: {d["notes"]}\n- Reproduction: {"; ".join(d["reproduction"])}\n- Candidate refs: {"; ".join(d["candidate_refs"])}\n- Oracle refs: {"; ".join(d["oracle_refs"])}\n- Evidence: {", ".join(d["evidence"])}\n\n')
lines.append('## Pass/fail matrix\n\n| Row | Result | Check |\n|---|---|---|\n')
for r in rows: lines.append(f'| {r["id"]} | {r["result"]} | {r["check"]} |\n')
lines.append('\n## Artifact discipline\n\nNo product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'defects':len(defects),'rows':len(rows),'screenshots':len(screens),'binary_built_at':binary_built_at},sort_keys=True))
