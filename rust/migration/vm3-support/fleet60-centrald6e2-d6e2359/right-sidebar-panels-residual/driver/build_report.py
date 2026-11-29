#!/usr/bin/env python3
"""Build fleet60 right-sidebar-panels-residual result/evidence from exact static and runtime artifacts."""
import hashlib,json,pathlib,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-panels-residual')
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'; BASE='725e33f29b3c3e336fa9aade145c7de68d95701b'; ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def load(name,default=None):
 p=ART/name
 if not p.exists(): return default if default is not None else {}
 try:return json.loads(p.read_text())
 except Exception:return default if default is not None else {}
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
runtime=load('runtime-summary.json'); quick=load('runtime-quick-summary.json'); outer=load('runtime-outer-summary.json'); obs=load('runtime-observations.json'); static=load('static-analysis.json')
# The quick probe records readiness only in its action log; lift the exact timestamp into the summary view.
try:
 import json as _json
 for _line in (ART/'logs/runtime-actions-quick.jsonl').read_text().splitlines():
  _row=_json.loads(_line)
  if _row.get('action')=='backend_ready':
   quick['backend_ready_at']=_row.get('utc')
except Exception:
 pass
verification=runtime.get('binary_verification') or {}; binary_built_at=runtime.get('binary_built_at') or verification.get('manifest_built_at') or ''
oracle_browser=['packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true','packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser']
oracle_guide=['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and closes the guide','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-171 GuideMoreMenu receives all non-fixed entries and pinned state','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 14px gap, safe center, padding, trailing 10% spacer']
oracle_terminal=['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/New terminal action','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:47-56 loading/creating/connecting status and read-only control','packages/api/terminal-controller/src/terminal.ts:85-121 attach returns a serialized screen baseline before output']
defects=[
{
 'id':'RSP60-001','title':'Browser is guide-accessible but still has no browser.new command or Cmd-T shortcut','classification':'residual, narrowed/changed from fleet45','severity':'major','fleet58_overlap':'RSP58-001','fleet45_overlap':'RSP-001','fleet45_disposition':'residual',
 'notes':'The macOS guide card exists and opens a working Browser page, but exact candidate source still has no browser.new/NewBrowser command or native shortcut registration. secondary-t remains NewTerminal, and runtime Cmd-T created a second zsh tab rather than Browser.',
 'reproduction':['Open a session and press Cmd-J; the Browser card is visible and clickable.','Press Cmd-T.','Observe another zsh terminal tab rather than a Browser tab (08-cmd-t-effect.png and 13-quick-cmd-t-after-5s.png).','Inspect exact source: no browser.new/NewBrowser exists in integrated main.rs or shortcuts.rs; secondary-t remains NewTerminal.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16680-16699 Browser guide card exists on macOS','rust/apps/dsh-gpui/src/main.rs:21479 secondary-t is NewTerminal','rust/apps/dsh-gpui/src/shortcuts.rs:239-326 no browser.new registration'],
 'oracle_refs':oracle_browser,
 'evidence':['screenshots/01a-start-guide-right576.png','screenshots/04-browser-open-initial.png','screenshots/08a-cmd-t-readonly-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','excerpts/main-browser-guide-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','static-analysis.json']
},
{
 'id':'RSP60-003','title':'More tools menu still has no tool entries or pin customization rows','classification':'residual','severity':'major','fleet58_overlap':'RSP58-003','fleet45_overlap':'none direct; first split out as RSP54-003','fleet45_disposition':'not applicable',
 'notes':'Exact integrated source still constructs a zero-length SidebarMenuEntry array. Runtime shows only Browse other plugins and Create your plugin; no registered Browser/terminal/custom entries and no pin rows appear.',
 'reproduction':['Open the right-sidebar Start guide.','Click More tools.','Observe only Browse other plugins and Create your plugin; compare the oracle entries/pin rows contract.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16782 menu_entries is a zero-length array','rust/apps/dsh-gpui/src/main.rs:16817-16825 menu_content receives that empty array'],
 'oracle_refs':[oracle_guide[1]],
 'evidence':['screenshots/02a-more-menu-right576.png','screenshots/11a-quick-more-menu-right576.png','excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt']
},
{
 'id':'RSP60-004','title':'Missing-terminal recovery state remains implemented but not integrated','classification':'residual','severity':'major','fleet58_overlap':'RSP58-004','fleet45_overlap':'RSP-003','fleet45_disposition':'residual',
 'notes':'TerminalBodyView implements the oracle missingTerminal recovery body, but integrated dsh-gpui main.rs still has no TerminalBodyView or missingTerminal reference. Missing active terminals therefore cannot reach the centered artwork/copy/New terminal recovery UI.',
 'reproduction':['Inspect exact candidate source: TerminalBodyView exists in ui-sidebar-terminal view.rs.','Inspect integrated main.rs: no TerminalBodyView or missingTerminal reference exists in the active terminal render chain.','A missing terminal falls through the generic terminal/issue paths rather than the oracle recovery body.'],
 'candidate_refs':['rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 implementation exists','rust/apps/dsh-gpui/src/main.rs:15950-16195 integrated terminal render path lacks it'],
 'oracle_refs':[oracle_terminal[0],'packages/api/terminal-controller/src/client/model.ts:124-152 refresh can report missingTerminal'],
 'evidence':['excerpts/terminal-view.txt','excerpts/main-terminal-render.txt','static-analysis.json']
},
{
 'id':'RSP60-005','title':'Unknown sidebar tab kinds still fall through to the Start guide instead of tab.unavailable','classification':'residual','severity':'major','fleet58_overlap':'RSP58-005','fleet45_overlap':'RSP-004','fleet45_disposition':'residual',
 'notes':'The active_tab_kind chain still uses a final else that constructs the Start guide for non-file/non-text/non-browser/terminal-missing kinds. tab.unavailable is used only in narrow text/browser unavailable branches.',
 'reproduction':['Inspect the active_tab_kind chain in exact main.rs.','Non-file/non-text/non-browser/terminal-missing kinds enter the final else that constructs the Start guide.','Oracle guide/body separation does not silently convert unknown kinds into Start.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16341-16364 browser branch then final else','rust/apps/dsh-gpui/src/main.rs:16364-16852 final else constructs guide'],
 'oracle_refs':['packages/client/ui-sidebar-right guide/body separation shown in oracle excerpts; unknown kinds must not silently become Start'],
 'evidence':['excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt','static-analysis.json']
},
{
 'id':'RSP60-006','title':'Workspace-files/Browser shortcut semantics and visible chips still diverge from the oracle','classification':'residual','severity':'major','fleet58_overlap':'RSP58-006','fleet45_overlap':'GEO-002','fleet45_disposition':'residual',
 'notes':'The visible Workspace files chip remains option+command+P, while oracle desktop workspace.files is primary+P. Integrated keys use secondary-shift-f for files and secondary-t for NewTerminal; no browser.new primary-T binding exists. Runtime Cmd-T creates zsh.',
 'reproduction':['Open the Start guide and inspect the Workspace files chip.','Press Cmd-T.','Observe a terminal, then inspect exact bindings: secondary-shift-f ToggleFiles and secondary-t NewTerminal.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16575 visible option+command+P chip','rust/apps/dsh-gpui/src/main.rs:21479-21480 secondary-t NewTerminal and secondary-shift-f ToggleFiles'],
 'oracle_refs':['packages/client/ui-sidebar-files/src/client/index.ts:130-139 desktop primary+KeyP','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 desktop primary+KeyT'],
 'evidence':['screenshots/01a-start-guide-right576.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt']
},
{
 'id':'RSP60-007','title':'Guide vertical overflow still does not implement safe centering','classification':'residual','severity':'medium','fleet58_overlap':'RSP58-007','fleet45_overlap':'GEO-003','fleet45_disposition':'residual',
 'notes':'Exact guide construction still uses plain justify_center. No safe-center behavior exists. Oracle CSS uses justify-content: safe center so overflowing capsules remain reachable from the top.',
 'reproduction':['Inspect exact guide construction.','It uses plain justify_center; no safe-center behavior exists.','Compare GuideBody.module.css safe center.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16367-16376 plain justify_center','rust/apps/dsh-gpui/src/main.rs:16852 trailing 10% spacer exists'],
 'oracle_refs':[oracle_guide[2]],
 'evidence':['excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt','static-analysis.json']
},
{
 'id':'RSP60-008','title':'Revealing an existing Files page from the guide still leaves the source guide open and deduplicates across panes','classification':'residual','severity':'medium','fleet58_overlap':'RSP58-008','fleet45_overlap':'GEO-004','fleet45_disposition':'residual',
 'notes':'Exact open_dock_page first searches every primary/secondary/floating pane for kind files. If found it selects/reveals that existing tab and returns before the guide-close path. Oracle open() uses replaceTab and then close() for the source guide.',
 'reproduction':['Open a Files page in one right-dock pane.','Open a Start guide in another tab/pane.','Invoke Workspace files from the guide.','open_dock_page selects the existing files tab and returns before closing the source guide.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13972-13985 cross-pane dedupe/early return','rust/apps/dsh-gpui/src/main.rs:13986-14008 guide close only on creation path/open_files_page'],
 'oracle_refs':[oracle_guide[0]],
 'evidence':['excerpts/main-terminal-render.txt','excerpts/oracle-numbered-excerpts.txt','static-analysis.json']
},
{
 'id':'RSP60-009','title':'Terminal baseline/startup rendering and input history remain wrong: primary and Cmd-T terminals are blank and typed input is lost','classification':'residual, changed/narrowed from fleet58','severity':'major','fleet58_overlap':'RSP58-009','fleet45_overlap':'TERM-001','fleet45_disposition':'residual',
 'notes':'The quick first terminal now shows a transient Connecting... status at 1.5s, proving part of the oracle status path can render. However the primary terminal is blank at 1.5s and after five more seconds, the quick Cmd-T terminal remains blank five seconds later, and typing echoes only output plus a fresh zsh prompt without the typed command line or pre-existing prompt history. This violates the oracle serialized attach baseline/output contract. The inherited probe text is RSP58_SHELL_OK even though this run is fleet60/d6e23593.',
 'reproduction':['Primary probe: press Ctrl-backquote. At 1.5s the terminal viewport is blank; after five more seconds it is still blank with no loading/creating/connecting status or prompt.','Type echo RSP58_SHELL_OK and Enter. Output and a zsh prompt appear, but the typed command line and pre-existing prompt history do not.','Quick probe: first terminal correctly shows Connecting... at 1.5s; press Cmd-T and wait five seconds. The new second zsh viewport is blank.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:15950-16195 integrated terminal render/status path','rust/apps/dsh-gpui/src/main.rs:14440-14475 terminal fingerprint/pump','terminal-controller client/model files are byte-identical to fleet58'],
 'oracle_refs':oracle_terminal[1:],
 'evidence':['screenshots/05-terminal-shortcut.png','screenshots/06a-terminal-blank-right576.png','screenshots/07a-shell-echo-right576.png','screenshots/12a-quick-first-terminal-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','runtime-observations.json','logs/runtime-actions.jsonl','logs/runtime-actions-quick.jsonl','excerpts/main-terminal-render.txt']
},
{
 'id':'RSP60-010','title':'Multiple Browser pages are structurally possible but still not oracle-accessible as independent pages','classification':'residual, narrowed/changed from fleet45','severity':'medium','fleet58_overlap':'RSP58-010','fleet45_overlap':'none direct; first split out as RSP54-010','fleet45_disposition':'not applicable',
 'notes':'open_browser_page creates a fresh UUID and popup plumbing can invoke it again, so the old hard dedupe remains gone. Session-keyed stores/views improve ownership at this candidate. However the only normal visible entry is the one-shot guide card; after opening Browser the guide closes, More tools is empty, and browser.new/Cmd-T does not exist. A user still has no oracle-equivalent repeatable way to open independent Browser pages.',
 'reproduction':['Open Browser from the guide.','Try to open a second Browser page through the command/shortcut/more-tools UI.','No browser.new/Cmd-T or populated More-tools entry exists; only internal popup plumbing can create another page.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:14011-14028 fresh UUID per invocation','rust/apps/dsh-gpui/src/main.rs:14066-14077 popup opens another Browser page','rust/apps/dsh-gpui/src/main.rs:21479 Cmd-T remains NewTerminal'],
 'oracle_refs':oracle_browser[:1]+oracle_browser[2:],
 'evidence':['screenshots/04-browser-open-initial.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-browser-guide-keys-layout.txt','static-analysis.json']
},
{
 'id':'RSP60-011','title':'Browser workspace readiness is synchronous: a pending Workspace list renders tab.unavailable instead of the oracle loading/start state','classification':'new at candidate Browser-storage implementation','severity':'minor','fleet58_overlap':'none; fleet58 had no workspace-scoped Browser storage key','fleet45_overlap':'none','fleet45_disposition':'new',
 'notes':'Candidate browser_workspace_key returns None while the Workspace list phase is not Ready, and the integrated Browser branch then renders tab.unavailable. The oracle browserWorkspace waits asynchronously for the authoritative ready Workspace list, while Electron frame initialization keeps the Browser in its loading/start state before acquiring the guest. Runtime did not reproduce the slow-workspace edge because the seeded workspace was ready before interaction; this is an exact static oracle mismatch in the newly added storage path.',
 'reproduction':['Use a backend/workspace list that remains pending when a Browser tab is first shown.','Open Browser from the guide.','active_browser_workspace returns None, so the integrated branch renders tab.unavailable rather than retaining Browser body loading/start while workspace resolution waits.'],
 'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:2393-2410 browser_workspace_key returns None unless phase Ready','rust/apps/dsh-gpui/src/main.rs:16341-16362 None becomes tab.unavailable','rust/apps/dsh-gpui/src/main.rs:22432-22454 candidate test explicitly expects Pending => None'],
 'oracle_refs':['packages/client/ui-sidebar-browser/src/client/electron/workspace.ts:10-32 waits for authoritative ready Workspace list','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:145-147 frame initialization awaits workspace key before acquiring guest','packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:126-129 loading/start placeholders'],
 'evidence':['excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt','static-analysis.json']
}
]
rows=[
 {'id':'BIN-001','check':'exact manifest binary freshness','result':'pass' if verification.get('fresh') else 'fail','evidence':['logs/binary-verification.json'],'notes':'sha256/size exact for dsh and dsh-gpui at candidate d6e23593; verified before launch'},
 {'id':'LOCK-001','check':'runtime serialization and cleanup','result':'pass' if outer.get('lock_released_at') else 'blocked','evidence':['logs/outer-lock.jsonl','runtime-outer-summary.json','runtime-summary.json','runtime-quick-summary.json'],'notes':'mandatory /tmp/dsh60-runtime-lock was held by the outer orchestrator across both probes and released after process cleanup; one dead/unowned lock remnant was logged before acquisition'},
 {'id':'GEO-001','check':'default right-sidebar geometry at 1280px','result':'pass','evidence':['screenshots/01a-start-guide-right576.png','screenshots/02a-more-menu-right576.png','runtime-observations.json','excerpts/ui-core-layout.txt','excerpts/oracle-numbered-excerpts.txt'],'notes':'1280px viewport produced exact 576px right track (45%); candidate/oracle constants and solver match'},
 {'id':'GUIDE-GEOM-001','check':'guide capsule base geometry and trailing spacer','result':'pass','evidence':['screenshots/01a-start-guide-right576.png','excerpts/main-browser-guide-keys-layout.txt','excerpts/oracle-numbered-excerpts.txt'],'notes':'cards use oracle-like 380px/max width, 56px minimum height, 14px gap/padding; trailing 10% shrink spacer exists; unsafe overflow centering remains RSP60-007'},
 {'id':'SHELL-ORDER-001','check':'shell chooser default/login shell ordering','result':'pass','evidence':['screenshots/03a-shell-menu-right576.png','excerpts/terminal-shell-discovery.txt','excerpts/oracle-numbered-excerpts.txt'],'notes':'zsh is first/checked before bash on this macOS host, matching the oracle default-shell-first contract; this is fixed/changed since fleet58 showed bash first'},
 {'id':'BROWSER-CARRIER-001','check':'native Browser carrier loads real HTTPS content','result':'pass','evidence':['screenshots/04-browser-open-initial.png','screenshots/04b-browser-example-after-5s.png','runtime-observations.json','excerpts/webkit.txt'],'notes':'example.com rendered real web content in the native sidebar at exact candidate'},
 {'id':'BROWSER-STORAGE-001','check':'workspace-scoped process-local Browser storage and session-owned views','result':'pass with RSP60-011 readiness exception','evidence':['excerpts/webkit.txt','excerpts/main-browser-guide-keys-layout.txt','static-analysis.json'],'notes':'exact source shares nonpersistent WKWebsiteDataStore by canonical cwd key, isolates ungrouped sessions, keys stores/views by session, and has unit tests; readiness behavior is defective under RSP60-011'},
 {'id':'TERMINAL-STATUS-001','check':'terminal transient connecting status can render','result':'partial/pass','evidence':['screenshots/12a-quick-first-terminal-right576.png','runtime-observations.json'],'notes':'quick first terminal showed Connecting... at 1.5s; persistent blank/baseline failures remain RSP60-009'}
]
for d in defects: rows.append({'id':d['id'],'check':d['title'],'result':'fail','evidence':d['evidence'][:5],'classification':d['classification'],'severity':d['severity']})
(ART/'pass-fail-matrix.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
feature_rows=[
 {'feature':'Browser guide entry','oracle':'present through browser.new','candidate':'present directly on macOS guide; browser.new command absent','status':'partial'},
 {'feature':'Browser native carrier','oracle':'live viewport/loading/restore','candidate':'WKWebView loads real example.com content','status':'pass'},
 {'feature':'Browser desktop shortcut','oracle':'primary+T','candidate':'Cmd-T creates zsh terminal','status':'fail'},
 {'feature':'multiple Browser pages','oracle':'multiple=true repeatable command','candidate':'UUID/popup/session-owned structure supports multiples but no direct repeatable user command','status':'partial/fail'},
 {'feature':'Browser workspace storage','oracle':'wait for authoritative Workspace; canonical cwd shared, ungrouped sessions isolated, process-local storage','candidate':'canonical cwd/session keys and shared nonpersistent stores exist, but pending workspace synchronously becomes tab.unavailable','status':'partial/fail'},
 {'feature':'More tools entries/pins','oracle':'registered entries plus pin rows','candidate':'zero entries; only browse/create','status':'fail'},
 {'feature':'terminal missing state','oracle':'centered artwork/copy/New terminal','candidate':'implementation exists but unintegrated','status':'fail'},
 {'feature':'terminal startup status','oracle':'loading/creating/connecting status then baseline screen','candidate':'quick first terminal showed Connecting; primary and Cmd-T surfaces remained blank and baseline/history missing','status':'fail'},
 {'feature':'shell ordering','oracle':'environment default/login shell first','candidate':'zsh first/checked on macOS host','status':'pass'},
 {'feature':'right sidebar geometry','oracle':'default 45%, min clamped solver','candidate':'exact 576px at 1280 and matching constants/algorithm','status':'pass'},
 {'feature':'guide safe center','oracle':'justify-content: safe center','candidate':'plain justify_center','status':'fail'}
]
(ART/'oracle-feature-matrix.json').write_text(json.dumps({'candidate_commit':CAND,'oracle_commit':ORACLE,'generated_at':utc(),'rows':feature_rows},indent=2,sort_keys=True))
screens=[]
for p in sorted((ART/'screenshots').glob('*.png')): screens.append({'file':'screenshots/'+p.name,'sha256':sha(p),'bytes':p.stat().st_size})
summary_text='FAIL: exact-candidate validation found 10 defects. Browser renders real web content and workspace-scoped storage/session ownership is partly implemented, but browser.new/Cmd-T and repeatable Browser access remain absent; More tools remains empty; missing-terminal and unknown-kind recovery remain unintegrated; shortcut/chip semantics and safe-center/guide-close geometry diverge; terminal baseline/startup/input-history defects persist. Login-shell ordering is fixed (zsh first), exact 576px right-sidebar geometry passes, and the quick first terminal transiently shows Connecting. One new minor Browser-storage readiness mismatch was found.'
result={
 'lane':'right-sidebar-panels-residual','status':'fail','central_commit':CAND,'fleet58_baseline_commit':BASE,'oracle_commit':ORACLE,'artifact_dir':str(ART),'generated_at':utc(),
 'binary_built_at':binary_built_at,'binary_verified_at':verification.get('verified_at'),'defect_count':len(defects),'defects':defects,
 'pass_fail_matrix':'pass-fail-matrix.json','static_analysis':'static-analysis.json','oracle_feature_matrix':'oracle-feature-matrix.json','runtime_observations':'runtime-observations.json',
 'runtime':runtime,'runtime_quick':quick,'runtime_outer':outer,'screenshots':screens,
 'machine_readable_logs':['logs/outer-lock.jsonl','logs/runtime-actions.jsonl','logs/runtime-actions-quick.jsonl','logs/binary-verification.json','logs/static-mechanical-checks.log','logs/commands.log','logs/validation-commands.log','oracle-feature-matrix.json','runtime-observations.json','runtime-summary.json','runtime-quick-summary.json','runtime-outer-summary.json'],
 'fixed_or_improved_since_fleet58':['Login/default shell ordering fixed: zsh is first/checked on this macOS host, matching oracle default-shell-first behavior.','Browser workspace storage/session ownership largely implemented: canonical cwd keys, ungrouped session isolation, session-keyed stores/views, shared process-local nonpersistent WKWebsiteDataStore, and exact unit tests exist.','Real Browser carrier remains fixed and revalidated with example.com content.','Quick first terminal transiently rendered Connecting..., an improvement over the completely blank fleet58 quick first capture, but RSP60-009 remains residual.'],
 'summary':summary_text,
 'cleanup':{'product_source_modified':False,'commits_or_pushes':False,'runtime_process_tree_killed':bool(runtime.get('process_exit')==0 and quick.get('process_exit')==0),'temporary_runtime_state_removed':bool(runtime.get('runtime_state_removed') and quick.get('runtime_state_removed')),'artifact_large_runtime_state_copied':False}
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
# Markdown evidence.
lines=[]
lines.append(f'# fleet60 right-sidebar-panels-residual evidence\n\n- Lane: `right-sidebar-panels-residual`\n- Candidate: `{CAND}`\n- Fleet58 baseline treated as prior evidence only: `{BASE}`\n- TypeScript oracle: `{ORACLE}`\n- Generated: `{utc()}`\n- Verdict: **FAIL**, {len(defects)} defects.\n\n')
lines.append('## Runtime freshness and serialization\n\n')
lines.append(f'- Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` candidate `{verification.get("manifest_candidate_commit")}`, built at `{verification.get("manifest_built_at")}`.\n- Binary verification at `{verification.get("verified_at")}`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).\n- Outer lock `/tmp/dsh60-runtime-lock` owner/pid was written and held across primary and quick probes; see `logs/outer-lock.jsonl` and `runtime-outer-summary.json`. The log records recovery of a dead/unowned remnant before acquisition; no live lane lock was stolen.\n- Primary launch `{runtime.get("launched_at")}`, backend ready `{runtime.get("backend_ready_at")}`, process exit `{runtime.get("process_exit")}`, lock release `{runtime.get("lock_released_at")}`.\n- Quick launch `{quick.get("launched_at")}`, backend ready `{quick.get("backend_ready_at")}`, process exit `{quick.get("process_exit")}`, lock release `{quick.get("lock_released_at")}`.\n- Window metrics: primary `{runtime.get("window_metrics_after_open")}`, quick `{quick.get("window_metrics")}`. Right-sidebar width evidence: `{obs.get("geometry_pixel_analysis",{}).get("observed_width_css_px")}` CSS px.\n\n')
lines.append('## Runtime visual observations\n\n')
for k,v in (obs.get('observations') or {}).items(): lines.append(f'- **{k}**: {v}\n')
lines.append('\n## Static exact-candidate comparison\n\n')
lines.append('- Exact candidate facts were read with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path`; oracle facts with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path` (`logs/commands.log`).\n- `static-analysis.json` records exact mechanical checks and blob continuity. `main.rs`, Browser `view.rs`, and Browser `webkit.rs` changed since fleet58; shortcuts, terminal client/model/view, layout, and shortcut-ordering support files are byte-identical.\n- Candidate Browser changes add canonical-cwd workspace keys, ungrouped-session fallback keys, session-keyed Browser stores/views, shared nonpersistent `WKWebsiteDataStore` instances per workspace key, owner-session visibility filtering, and unit tests (`main.rs:22432-22496`).\n- Despite that, `main.rs:21479` still binds secondary-t/Cmd-T to `NewTerminal`, no `browser.new`/`NewBrowser` exists in the integrated shell or native shortcut registry, and `main.rs:16782` still uses a zero-length More-menu entry array.\n- `main.rs:16575` still renders the visible files chip as option+command+P while the oracle desktop default is primary+KeyP; integrated keys use secondary-shift-f.\n- `main.rs:16367-16376` uses plain `justify_center`, not safe center. `main.rs:16364-16852` keeps the unknown-kind fallthrough into the Start guide. `TerminalBodyView` remains absent from integrated `main.rs` even though `ui-sidebar-terminal/view.rs:239-327` implements it.\n- `terminal-shell-discovery.txt` and the runtime shell menu show the candidate login-shell ordering fix: the environment default (`zsh` here) is first, then deduplicated candidates such as bash.\n\n')
lines.append('## Fixed / improved since fleet58\n\n')
for x in result['fixed_or_improved_since_fleet58']: lines.append(f'- {x}\n')
lines.append('\n## Defects\n\n')
for d in defects:
 lines.append(f'### {d["id"]} — {d["title"]}\n\n- Classification: **{d["classification"]}**; severity **{d["severity"]}**; fleet58 overlap `{d["fleet58_overlap"]}`, fleet45 overlap `{d["fleet45_overlap"]}` / disposition **{d["fleet45_disposition"]}**.\n- Finding: {d["notes"]}\n- Reproduction: {"; ".join(d["reproduction"])}\n- Candidate refs: {"; ".join(d["candidate_refs"])}\n- Oracle refs: {"; ".join(d["oracle_refs"])}\n- Evidence: {", ".join(d["evidence"])}\n\n')
lines.append('## Pass/fail matrix\n\n| Row | Result | Check |\n|---|---|---|\n')
for r in rows: lines.append(f'| {r["id"]} | {r["result"]} | {r["check"]} |\n')
lines.append('\n## Artifact discipline\n\nNo product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only. Temporary runtime directories were removed (`runtime_state_removed=true` in both runtime summaries).\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'defects':len(defects),'rows':len(rows),'screenshots':len(screens),'binary_built_at':binary_built_at},sort_keys=True))
