#!/usr/bin/env python3
"""Generate fleet56 lane result, matrix, and evidence narrative from collected exact artifacts."""
import json,pathlib,time,hashlib,os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/right-sidebar-panels-residual')
CAND='71192adb8480ad4c6102f808a241edc620829e61'; PREV='973e20525b92dc7cd03d9f693c4dac30531dc9eb'; ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def load(name,default=None):
 try: return json.loads((ART/name).read_text())
 except Exception: return default
def sha(rel):
 p=ART/rel
 return hashlib.sha256(p.read_bytes()).hexdigest() if p.exists() else None
runtime=load('runtime-summary.json',{})
quick=load('runtime-quick-summary.json',{})
quick_note='not available'
if quick:
 quick_note='quick probe finished; guide_opened={} backend_ready={}'.format(quick.get('guide_opened'),quick.get('backend_ready'))
# Supplemental runtime facts are updated manually only after visual inspection artifacts exist.
more_evidence=['excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt','logs/static-mechanical-checks.log','static-analysis.json']
if (ART/'screenshots/11-quick-more-tools-menu.png').exists():
 more_evidence.insert(0,'screenshots/11a-quick-more-menu-right576.png'); more_evidence.insert(0,'screenshots/11-quick-more-tools-menu.png')
else:
 more_evidence.insert(0,'screenshots/02-more-tools-menu.png')
defects=[
 {
  'id':'RSP56-001','fleet55_overlap':'RSP55-001','fleet54_overlap':'RSP54-001','classification':'residual','severity':'critical',
  'title':'Browser remains inaccessible from the integrated right-sidebar guide and shortcuts',
  'notes':'Exact-candidate runtime shows only Workspace files, New terminal, and More tools in the unobstructed guide; Cmd-T creates another bash terminal rather than Browser. Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the unreachable/dead More-menu action branch because the menu entry array is empty. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. The separate web-shell Browser row still does not reach rust/apps/dsh-gpui.',
  'reproduction':['Launch the exact candidate with an isolated seeded workspace.','Open the right-sidebar Start guide with Cmd-J.','Observe only Workspace files, New terminal, and More tools; no Browser card exists.','Press Cmd-T and observe a third bash tab, not Browser.','Inspect exact source: no browser.new command registration exists in the native GPUI shell, while secondary-t is NewTerminal.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16386-16481','rust/apps/dsh-gpui/src/main.rs:16482-16602','rust/apps/dsh-gpui/src/main.rs:21225','rust/apps/dsh-gpui/src/main.rs:16546','rust/apps/dsh-gpui/src/shortcuts.rs:239-326'],
  'oracle_refs':['packages/client/ui-sidebar-browser/src/client/definition.tsx:19-25','packages/client/ui-sidebar-browser/src/client/index.ts:47-63'],
  'evidence':['screenshots/02-more-tools-menu.png','screenshots/02b-guide-cards-zoom.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','excerpts/ui-shortcuts-browser-order.txt','static-analysis.json','runtime-observations.json']
 },
 {
  'id':'RSP56-002','fleet55_overlap':'RSP55-002','fleet54_overlap':'RSP54-002','classification':'residual','severity':'critical',
  'title':'Rust Browser has no real native web-content carrier or load-completion path',
  'notes':'Exact-candidate git grep finds no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests. Browser frame/controller/view support files are byte-identical to fleet55. Even if the dead Browser opening path were reached, MemoryBrowserFrame only queues render requests and the native viewport renders loading text or an empty string.',
  'reproduction':['Inspect exact candidate source or expose a Browser tab through any future access path.','Load any URL.','MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.','The viewport remains either loading text or an empty string rather than web content.'],
  'candidate_refs':['rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222','rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:43-67','rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303'],
  'oracle_refs':['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129','packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86'],
  'evidence':['excerpts/browser-frame.txt','excerpts/browser-controller.txt','excerpts/browser-view.txt','logs/static-mechanical-checks.log','logs/fleet55-to-7119-relevant-block-compare.json']
 },
 {
  'id':'RSP56-003','fleet55_overlap':'RSP55-003','fleet54_overlap':'RSP54-003','classification':'residual','severity':'major',
  'title':'More tools menu has no tool entries or pin customization rows',
  'notes':'Exact-candidate source hardcodes let menu_entries: [SidebarMenuEntry<\'_>; 0] = [] and passes that empty array to entry_customization::menu_content. Therefore no registered Browser/terminal/custom tool rows and no pin/unpin rows can exist; at most the fixed Browse/Create actions can render. This block is byte-identical to fleet55. '+('Unobstructed quick-probe screenshot 11 confirms only Browse other plugins and Create your plugin.' if (ART/'screenshots/11-quick-more-tools-menu.png').exists() else 'The first runtime click was obstructed by the Settings sheet, so runtime menu proof is inconclusive; the zero-length array is nevertheless exact and definitive.'),
  'reproduction':['Open the Start guide.','Click More tools.','Compare the menu with the oracle GuideMoreMenu entries list: no registered tool entries or pin controls are present.','Inspect exact source: menu_entries is a zero-length array.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16482-16602','rust/apps/dsh-gpui/src/main.rs:16535'],
  'oracle_refs':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-170'],
  'evidence':more_evidence
 },
 {
  'id':'RSP56-004','fleet55_overlap':'RSP55-004','fleet54_overlap':'RSP54-004','classification':'residual','severity':'major',
  'title':'Missing terminal recovery state is implemented but not integrated',
  'notes':'TerminalBodyView implements the oracle missingTerminal artwork/copy/action, but exact-candidate integrated GPUI main.rs never references TerminalBodyView. The integrated terminal path instead appends bottom error text for failed terminal state and can fall through to the guide. Support files and the integrated terminal render block are byte-identical to fleet55.',
  'reproduction':['Arrange for a terminal tab to reference a missing terminal or fail creation with missingTerminal.','Open that tab in the integrated right sidebar.','The integrated path does not construct TerminalBodyView, so the centered artwork/alert/New terminal recovery surface is absent.'],
  'candidate_refs':['rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327','rust/apps/dsh-gpui/src/main.rs:15998-16011','rust/apps/dsh-gpui/src/main.rs:16171-16184'],
  'oracle_refs':['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45'],
  'evidence':['excerpts/terminal-view.txt','excerpts/main-terminal-render.txt','excerpts/main-guide.txt','logs/static-mechanical-checks.log','static-analysis.json']
 },
 {
  'id':'RSP56-005','fleet55_overlap':'RSP55-005','fleet54_overlap':'RSP54-005','classification':'residual','severity':'major',
  'title':'Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable',
  'notes':'The exact integrated render chain handles terminal/files/text/browser and then uses the Start guide as the final else for every other kind. tab.unavailable exists only inside narrow text/browser missing-key branches. Thus an unknown kind is misidentified as a guide rather than receiving the unavailable-state treatment. The block is byte-identical to fleet55.',
  'reproduction':['Create or restore a right-sidebar tab whose kind is not terminal/files/text/browser.','Activate it.','The final else renders the Start guide rather than tab.unavailable.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16148-16170','rust/apps/dsh-gpui/src/main.rs:16171-16184'],
  'oracle_refs':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:136-171'],
  'evidence':['excerpts/main-guide.txt','static-analysis.json','logs/fleet55-to-7119-relevant-block-compare.json']
 },
 {
  'id':'RSP56-006','fleet55_overlap':'RSP55-006','fleet54_overlap':'RSP54-006','classification':'residual','severity':'major',
  'title':'Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip',
  'notes':'The oracle registers Browser desktop primary+KeyT and Files desktop primary+KeyP. Exact candidate binds secondary-t to NewTerminal, binds secondary-shift-f to ToggleFiles, and has no browser.new registration. Runtime Cmd-T creates another bash tab. Simultaneously the visible Files guide chip is hardcoded to option+command+P, matching neither the oracle nor the actual binding.',
  'reproduction':['Open the Start guide and inspect the Workspace files chip: it shows option+command+P.','Press Cmd-T in the integrated app.','Observe another bash terminal, not Browser.','Inspect exact key bindings: secondary-t is NewTerminal, secondary-shift-f is ToggleFiles, and browser.new is absent.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16376-16385','rust/apps/dsh-gpui/src/main.rs:21224-21227','rust/apps/dsh-gpui/src/main.rs:21275-21286','rust/apps/dsh-gpui/src/shortcuts.rs:239-326'],
  'oracle_refs':['packages/client/ui-sidebar-browser/src/client/index.ts:47-63','packages/client/ui-sidebar-files/src/client/index.ts:129-140'],
  'evidence':['screenshots/02b-guide-cards-zoom.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','excerpts/oracle-numbered-excerpts.txt','runtime-observations.json']
 },
 {
  'id':'RSP56-007','fleet55_overlap':'RSP55-007','fleet54_overlap':'RSP54-007','classification':'residual','severity':'medium',
  'title':'Guide vertical overflow does not implement safe centering',
  'notes':'The oracle uses justify-content: safe center so an overflowing guide starts at its top and all capsules remain reachable. Exact candidate uses GPUI plain .justify_center() in the guide and contains no safe-center implementation. The guide block is byte-identical to fleet55.',
  'reproduction':['Force the right-sidebar guide content taller than the available pane, for example with additional entries or a short height.','Scroll to the top.','Plain centering can keep leading content unreachable; the oracle requires safe centering.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:16174-16184'],
  'oracle_refs':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28'],
  'evidence':['excerpts/main-guide.txt','excerpts/oracle-numbered-excerpts.txt','logs/static-mechanical-checks.log']
 },
 {
  'id':'RSP56-008','fleet55_overlap':'RSP55-008','fleet54_overlap':'RSP54-008','classification':'residual','severity':'medium',
  'title':'Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes',
  'notes':'The oracle always opens/replaces the guide and then closes the guide. Exact open_dock_page first searches primary, secondary, and floating panes for an existing tab with the same kind and returns after selecting it, before the active-guide close logic. Therefore invoking Files from a guide while Files already existing elsewhere leaves the guide open and prevents an independent page. The block is byte-identical to fleet55.',
  'reproduction':['Open a Files page in one right-dock pane.','Open a Start guide in another tab/pane.','Invoke Workspace files from the guide.','open_dock_page finds the existing files kind, selects it, expands the dock, and returns before closing the source guide.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13896-13928','rust/apps/dsh-gpui/src/main.rs:13930-13933'],
  'oracle_refs':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142'],
  'evidence':['excerpts/main-browser-actions.txt','excerpts/oracle-numbered-excerpts.txt','logs/fleet55-to-7119-relevant-block-compare.json']
 },
 {
  'id':'RSP56-009','fleet55_overlap':'RSP55-009','fleet54_overlap':'RSP54-009','classification':'residual (path/timing-dependent: shortcut-path blankness reproduced; input/history loss persists)','severity':'major',
  'title':'Fresh terminal startup remains blank on the shortcut path and attachment lifecycle still loses shell input/history',
  'notes':'Exact-candidate runtime is path/timing-dependent but still defective. In the shell-chooser-first primary run, 06a shows a read-only banner and bash prompt in the second tab after five seconds. In the unobstructed shortcut-only quick probe, 12a shows the first Ctrl-backquote terminal blank at 1.5 seconds and 13a shows two bash tabs with an entirely blank terminal surface five seconds after Cmd-T created the second tab; that crop is byte-identical to the fleet55 blank crop but is a fresh fleet56 capture. After Take control and typing echo RSP56_SHELL_OK in the primary run, 07a shows only the output and a fresh bash prompt; it omits both the typed command line and the pre-existing initial prompt history, despite the oracle attach contract yielding a serialized screen baseline. Cmd-T still creates bash rather than Browser. Integrated terminal/render and controller files are byte-identical to fleet55.',
  'reproduction':['Path A: open a terminal through the shell chooser, press Ctrl-backquote, and wait five seconds; this path painted a prompt/read-only banner in the primary run.','Click Take control, focus the terminal, type echo RSP56_SHELL_OK, and press Enter; observe output without the typed command line or prior prompt history.','Path B: from the guide press Ctrl-backquote once, then Cmd-T, and wait five seconds; the quick probe shows two bash tabs and an entirely blank surface.','In both paths Cmd-T creates bash rather than Browser.'],
  'candidate_refs':['rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161','rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-205','rust/crates/api/terminal-controller/src/units/u004c/model.rs:303-335','rust/apps/dsh-gpui/src/main.rs:15768-16011'],
  'oracle_refs':['packages/api/terminal-controller/src/client/model.ts:124-152','packages/api/terminal-controller/src/terminal.ts:85-121'],
  'evidence':['screenshots/05-terminal-shortcut.png','screenshots/06a-terminal-blank-right576.png','screenshots/07a-shell-echo-right576.png','screenshots/08a-cmd-t-readonly-right576.png','screenshots/12a-quick-first-terminal-right576.png','screenshots/13a-quick-cmd-t-blank-right576.png','runtime-observations.json','logs/runtime-actions.jsonl','excerpts/terminal-client.txt','excerpts/terminal-model.txt','excerpts/main-terminal-render.txt']
 },
 {
  'id':'RSP56-010','fleet55_overlap':'RSP55-010','fleet54_overlap':'RSP54-010','classification':'residual','severity':'medium',
  'title':'Browser cannot support multiple simultaneous pages despite oracle multiple=true',
  'notes':'This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract. open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.',
  'reproduction':['Create one Browser page.','Invoke Browser creation again.','open_browser_page delegates to open_dock_page, which deduplicates the browser kind across all panes instead of constructing an independent Browser page.'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13896-13928','rust/apps/dsh-gpui/src/main.rs:13935-13953'],
  'oracle_refs':['packages/client/ui-sidebar-browser/src/client/definition.tsx:19'],
  'evidence':['excerpts/main-browser-actions.txt','excerpts/oracle-numbered-excerpts.txt']
 }
]
fleet45_map={
 'RSP56-001':('RSP-001','residual'),
 'RSP56-002':('RSP-002','residual'),
 'RSP56-003':('none direct; first split out as RSP54-003','not applicable'),
 'RSP56-004':('RSP-003','residual'),
 'RSP56-005':('RSP-004','residual'),
 'RSP56-006':('GEO-002','residual'),
 'RSP56-007':('GEO-003','residual'),
 'RSP56-008':('GEO-004','residual'),
 'RSP56-009':('TERM-001','residual'),
 'RSP56-010':('none direct; first split out as RSP54-010','not applicable'),
}
for defect in defects:
 defect['fleet45_overlap'],defect['fleet45_disposition']=fleet45_map[defect['id']]
rows=[
 {'id':'BIN-001','check':'exact manifest binary freshness','result':'pass','evidence':['logs/binary-verification.json','logs/binary-verification-manual.txt'],'notes':'sha256 and size match for dsh and dsh-gpui; candidate commit matches manifest'},
 {'id':'LOCK-001','check':'runtime serialization and cleanup','result':'pass','evidence':['runtime-summary.json','logs/runtime-actions.jsonl'],'notes':'mkdir lock acquired at 2026-11-29T13:10:10Z, owner/pid written, process tree exited 0, lock released at 13:11:24Z, isolated runtime state removed'},
 {'id':'GEO-001','check':'default right-sidebar geometry at 1280px','result':'pass','evidence':['screenshots/02a-more-menu-right576.png','excerpts/main-keys-layout.txt','excerpts/ui-core-layout.txt','runtime-observations.json'],'notes':'window x=160,width=1280; captured right track x=864..1440, exactly 576px = 45%; solver constants/mechanism match oracle'},
 {'id':'GUIDE-GEOM-001','check':'guide capsule geometry and trailing spacer','result':'pass','evidence':['screenshots/02b-guide-cards-zoom.png','excerpts/main-guide.txt'],'notes':'380px max-width capsules, 14px gaps, 56px minimum heights, compass hero, and 10% trailing spacer are present; unsafe-centering overflow remains a separate fail'},
 {'id':'SHELL-CHOOSER-001','check':'shell chooser rows and selection affordance','result':'pass','evidence':['screenshots/03-shell-menu.png','screenshots/03a-shell-menu-right576.png','excerpts/main-guide.txt'],'notes':'bash/zsh rows render with bash checked'},
 {'id':'TERM-PAINT-001','check':'shell-chooser-first second terminal can paint within five seconds','result':'pass','evidence':['screenshots/06a-terminal-blank-right576.png','runtime-observations.json'],'notes':'partial/path-dependent positive only: the shell-chooser-first path shows a bash-5.3 prompt after five seconds, though it is read-only; the shortcut-only path remains blank in quick probe 13a'}
]
for d in defects:
 rows.append({'id':d['id'],'check':d['title'],'result':'fail','severity':d['severity'],'classification':d['classification'],'evidence':d['evidence'],'candidate_refs':d['candidate_refs'],'oracle_refs':d['oracle_refs'],'notes':d['notes']})
matrix={'lane':'right-sidebar-panels-residual','candidate_commit':CAND,'generated_at':utc(),'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True))
screens=[]
for p in sorted((ART/'screenshots').glob('*.png')):
 screens.append({'file':'screenshots/'+p.name,'bytes':p.stat().st_size,'sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
result={
 'lane':'right-sidebar-panels-residual','status':'fail','central_commit':CAND,'oracle_commit':ORACLE,'baseline_commit':PREV,
 'artifact_dir':str(ART),'fleet45_baseline_commit':'94dca89161d346718661593dcac0d0b06be36273','binary_built_at':runtime.get('binary_built_at') or quick.get('binary_built_at') or '2026-11-29T13:05:31.842708+00:00','binary_verified_at':(runtime.get('binary_verification') or {}).get('verified_at'),
 'defect_count':len(defects),'defects':defects,
 'positive_findings':['Exact binaries matched the fleet56 manifest before launch.','Default right-sidebar geometry is mechanically and visually 576px for a 1280px window; the solver matches the oracle.','Guide capsule geometry, trailing 10% spacer, shell chooser rows, and prompt painting improved/validated where noted.','One shell-chooser-first terminal path painted a prompt after five seconds, but the shortcut-only path still reproduced the five-second blank terminal exactly.','All relevant Browser/guide/dock/terminal/keybinding blocks were mechanically compared at exact commits rather than copied from fleet55 conclusions.'],
 'runtime':runtime,'runtime_quick':quick,'runtime_quick_note':quick_note,
 'pass_fail_matrix':'pass-fail-matrix.json','static_analysis':'static-analysis.json','evidence':'evidence.md','screenshots':screens,
 'machine_readable_logs':['logs/runtime-actions.jsonl','logs/runtime-actions-quick.jsonl','logs/binary-verification.json','logs/static-mechanical-checks.log','logs/fleet55-to-7119-relevant-block-compare.json','runtime-observations.json','runtime-summary.json','runtime-quick-summary.json'],
 'cleanup':{'product_source_modified':False,'commits_or_pushes':False,'runtime_process_tree_killed':runtime.get('process_exit')==0,'temporary_runtime_state_removed':runtime.get('runtime_state_removed') is True,'artifact_large_runtime_state_copied':False},
 'summary':'FAIL: exact-candidate validation found 10 residual defects. Browser remains inaccessible in the integrated GPUI right sidebar, has no real web carrier, and cannot satisfy multiple=true; More tools has no registered entries/pin rows; missing-terminal and unknown-kind recovery remain unintegrated; shortcuts mismatch the oracle; guide overflow uses unsafe centering; existing-page guide-close semantics remain wrong. Terminal behavior remains residual and path-dependent: the shortcut-only path reproduces the five-second blank terminal exactly, echo/input history is lost after Take control, and Cmd-T still creates bash rather than Browser.'
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
# Evidence narrative. Keep exact timestamps and caveat explicit.
lines=[]
lines.append('# right-sidebar-panels-residual fleet56 validation evidence\n\n')
lines.append(f'- Lane: `right-sidebar-panels-residual`\n- Candidate: `{CAND}`\n- Fleet55 baseline treated as prior evidence only: `{PREV}`\n- Fleet45 overlap reference: `94dca89161d346718661593dcac0d0b06be36273` (`logs/fleet45-defect-baseline-reference.json`)\n- TypeScript oracle: `{ORACLE}`\n- Generated: `{utc()}`\n- Verdict: **FAIL**, 10 residual defects; no new defect count added beyond the refined terminal classification.\n\n')
lines.append('## Runtime provenance\n\n')
lines.append('- Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json` candidate `71192adb8480ad4c6102f808a241edc620829e61`, built at `2026-11-29T13:05:31.842708+00:00`.\n- Binary verification at `2026-11-29T13:06:59Z`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).\n- Primary launch `2026-11-29T13:10:10Z`, backend ready `13:10:27Z`, first guide screenshot `13:11:01Z`, terminal screenshots through `13:11:19Z`, process exit 0 and lock release `13:11:24Z` (`runtime-summary.json`).\n- Quick serialized relaunch `2026-11-29T13:18:52Z`, backend ready `13:19:07Z`, unobstructed guide screenshot `13:19:15Z`, More menu screenshot `13:19:16Z`, first terminal screenshot `13:19:18Z`, five-second Cmd-T screenshot `13:19:24Z`, process exit 0 and lock release `13:19:28Z` (`runtime-quick-summary.json`, `logs/runtime-actions-quick.jsonl`).\n- Lock `/tmp/dsh56-runtime-lock` was acquired with owner/pid, never stolen; isolated `/tmp/dsh56-right-sidebar-panels-runtime` was removed.\n- Window metrics after open: x=160, y=190, width=1280, height=820; right-sidebar crop x=864..1440 = exactly 576 CSS px.\n\n')
lines.append('## Runtime caveat and visual observations\n\n')
lines.append('The inherited first driver clicked the collapsed rail settings control while looking for a session control. As a result `01-start-guide.png` and `01a/01b` contain an in-app Settings sheet and are **not** used as product proof. The sheet was closed by the next click; `02-more-tools-menu.png` is unobstructed and is the valid guide capture. `02b-guide-cards-zoom.png` is derived from that unobstructed frame.\n\n')
lines.append('- `02b-guide-cards-zoom.png`: exactly three cards — Workspace files, New terminal, More tools. No Browser card. Files chip visibly shows `⌥ ⌘ P`.\n')
lines.append('- `03a-shell-menu-right576.png`: bash and zsh rows; bash checked.\n')
lines.append('- `06a-terminal-blank-right576.png`: despite its inherited filename, it is **not blank** at fleet56. It shows two bash tabs, a read-only banner with Take control, and a bash-5.3 prompt after five seconds.\n')
lines.append('- `07a-shell-echo-right576.png`: output `RSP56_SHELL_OK` and a bash prompt, but no typed `echo RSP56_SHELL_OK` command line or prior prompt history.\n')
lines.append('- `08a-cmd-t-readonly-right576.png`: Cmd-T creates a third bash tab, not Browser; the primary-run viewport is blank at a 1.2-second capture. The separate quick probe supplies the decisive five-second evidence: `13a-quick-cmd-t-blank-right576.png` is entirely blank five seconds after Cmd-T created the second tab, and `12a` shows the first shortcut-created terminal blank at 1.5 seconds.\n')
lines.append(f'- Quick unobstructed More/Cmd-T probe: {quick_note}.\n\n')
lines.append('## Static exact-commit comparison\n\n')
lines.append('Static inspection used `git show 71192adb...:path` only, never mutable parent-checkout source. Exact mechanical comparison shows these blocks byte-identical to fleet55 central `973e205`:\n\n')
for item in ['open_dock through open_browser','browser fallback through complete guide','integrated terminal render before files','shell key bindings function','application bind-keys array','separate web-shell Browser guide row']:
 lines.append(f'- {item}\n')
lines.append('\nBrowser frame/controller/view, terminal view/controller/model, ui-core layout, and ui-shortcuts ordering files are also byte-identical. Among integrated GPUI/right-sidebar files, only `rust/apps/dsh-gpui/src/main.rs` has a diff, and that diff is unrelated question-reply copy feedback/settings tests plus test harness setup. The separate standalone-web `browser_app.rs` changed substantially outside GPUI; the exact Browser guide-row block nevertheless remains byte-identical and GPUI still has zero `browser_app` references (`logs/fleet55-to-7119-relevant-diff.txt`).\n\n')
lines.append('Important exact candidate references are in `static-analysis.json`; line-numbered source extracts are under `excerpts/`, especially `main-accurate-line-ranges.txt`, `main-guide.txt`, `main-keys-layout.txt`, `main-browser-actions.txt`, and `main-terminal-render.txt`. Oracle line-numbered extracts are in `excerpts/oracle-numbered-excerpts.txt`.\n\n')
lines.append('## Defect dispositions\n\n')
for d in defects:
 lines.append(f"### {d['id']} — {d['title']}\n\n- Classification: **{d['classification']}**; severity **{d['severity']}**; fleet55 overlap `{d['fleet55_overlap']}`, fleet54 overlap `{d['fleet54_overlap']}`, fleet45 overlap `{d['fleet45_overlap']}` / disposition **{d['fleet45_disposition']}**.\n- Finding: {d['notes']}\n- Reproduction: {'; '.join(d['reproduction'])}\n- Evidence: {', '.join(d['evidence'])}\n\n")
lines.append('## Pass/fail matrix\n\n')
lines.append('| Row | Result | Check |\n|---|---|---|\n')
for r in rows:
 lines.append(f"| {r['id']} | {r['result']} | {r['check'].replace('|','/')} |\n")
lines.append('\n## Artifact discipline\n\nNo product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only.\n')
(ART/'evidence.md').write_text(''.join(lines))
print(json.dumps({'defects':len(defects),'rows':len(rows),'screenshots':len(screens),'quick':bool(quick)},sort_keys=True))
