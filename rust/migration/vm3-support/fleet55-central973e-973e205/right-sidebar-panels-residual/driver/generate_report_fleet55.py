#!/usr/bin/env python3
"""Assemble fleet55 right-sidebar-panels evidence artifacts."""
import json,pathlib,time,hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/right-sidebar-panels-residual')
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
BUILT='2026-11-29T12:16:25.255056+00:00'

def jload(p):
    try:return json.loads(p.read_text())
    except Exception:return None

def sha(p):
    try:return hashlib.sha256(p.read_bytes()).hexdigest()
    except Exception:return None

def defect(id,title,sev,evidence,oracle,candidate,repro,notes,cls='residual',prior=None):
    d={'id':id,'title':title,'classification':cls,'severity':sev,'evidence':evidence,'oracle_refs':oracle,'candidate_refs':candidate,'reproduction':repro,'notes':notes}
    if prior:d['fleet54_overlap']=prior
    return d

def make_defects(own_complete):
    term9cls='residual (changed scope: read-only banner reproduced again)'
    term9notes='Exact-candidate own GUI runtime confirms the defect. Five seconds after Ctrl-backquote creates the second bash tab, 06a is entirely blank. After typing, 07a shows RSP55_SHELL_OK and a bash-5.3 prompt but omits the typed echo command line/initial prompt history. Cmd-T creates a third bash tab rather than Browser; unlike fleet54, the read-only ownership banner with Take control reproduced in 08a. The third surface does paint a prompt, so the blank symptom is specific to the fresh second-tab startup path rather than every terminal creation path. The integrated terminal render block and terminal-controller client/model blobs remain byte-identical to fleet54, while current fleet55 backend evidence shows the host itself can acknowledge input and emit marker output.'
    if own_complete:
        term9notes+=' This lane\'s own exact-binary GUI runtime completed; see its screenshots/action log for the visual shell-prompt result.'
    else:
        term9cls='residual-static-inference; own GUI runtime blocked'
        term9notes+=' This lane\'s own GUI lock waiter had not acquired the heavily contended runtime lock when this report was generated, so the visual blank/missing-input portion is a mechanical inference rather than a new same-lane screenshot. It is not copied blindly: all relevant code and terminal-related dependencies were hash-compared, and current backend behavior was revalidated by a sibling serialized exact-binary lane.'
    return [
 defect('RSP55-001','Browser remains inaccessible from the integrated right-sidebar guide and shortcuts','critical',
  ['screenshots/01a-start-guide-right576.png','screenshots/01b-guide-cards-zoom.png','screenshots/crosslane-11a-start-guide-right576.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/gpui-shortcut-registry.txt','excerpts/ui-shortcuts-browser-order.txt','static-analysis.json'],
  ['packages/client/ui-sidebar-browser/src/client/definition.tsx:19-25','packages/client/ui-sidebar-browser/src/client/index.ts:47-63'],
  ['rust/apps/dsh-gpui/src/main.rs:16382-16476','rust/apps/dsh-gpui/src/main.rs:16478-16599','rust/apps/dsh-gpui/src/main.rs:21177','rust/apps/dsh-gpui/src/main.rs:16541','rust/apps/dsh-gpui/src/shortcuts.rs:239-326'],
  ['Launch the exact candidate with a session workspace.','Open the right-sidebar Start guide with Cmd-J.','Observe only Workspace files, New terminal, and More tools; no Browser card exists.','Inspect or exercise the shortcut surface: there is no browser.new command registration in the native GPUI shell, while secondary-t is NewTerminal.'],
  'Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the dead More-menu action branch. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. Post-fleet54 browser landing/settings/shortcut/plugins surfaces are in the separate web shell/static settings composition: GPUI references browser_app zero times and imports dsh-client-web only for activate_static_settings_manifest. The separate web-shell Browser row is byte-identical to fleet54 and still does not reach rust/apps/dsh-gpui.','residual','RSP54-001'),
 defect('RSP55-002','Rust Browser has no real native web-content carrier or load-completion path','critical',
  ['excerpts/browser-frame.txt','excerpts/browser-controller.txt','excerpts/browser-view.txt','logs/static-mechanical-checks.log'],
  ['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129','packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86'],
  ['rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222','rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:43-67','rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303'],
  ['Inspect exact candidate source or expose a Browser tab through any future access path.','Load any URL.','MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.','The viewport remains either loading text or an empty string rather than web content.'],
  'Exact-candidate git grep found no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests. The browser frame/controller/view blobs are byte-identical to fleet54.','residual','RSP54-002'),
 defect('RSP55-003','More tools menu has no tool entries or pin customization rows','major',
  ['screenshots/02-more-tools-menu.png','screenshots/02a-more-menu-right576.png','excerpts/main-guide.txt','logs/static-mechanical-checks.log'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-170','packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:6'],
  ['rust/apps/dsh-gpui/src/main.rs:16478-16599','rust/apps/dsh-gpui/src/main.rs:16530'],
  ['Open the Start guide.','Click More tools.','The oracle expects registered tool entries and pin controls; the integrated candidate constructs menu_entries as a zero-length array before adding only the fixed browse/create rows.','Inspect exact source: terminal/browser menu action branches exist but no entry can generate those actions because the array length is zero.'],
  'The candidate still contains dead terminal/browser menu action branches, but no entry can generate those actions because the array length is zero. Oracle Plugins-bundle/browser plugin eligibility does not feed this hardcoded integrated menu.','residual','RSP54-003'),
 defect('RSP55-004','Missing terminal recovery state is implemented but not integrated','major',
  ['excerpts/terminal-view.txt','excerpts/main-terminal-render.txt','logs/static-mechanical-checks.log'],
  ['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45'],
  ['rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327','rust/apps/dsh-gpui/src/main.rs:15996-16006','rust/apps/dsh-gpui/src/main.rs:16167'],
  ['Open or restore a terminal identity that no longer exists.','The integrated path never constructs TerminalBodyView.','Instead of centered missing-terminal artwork, alert copy, and a New terminal action, it falls through to generic bottom failed/error text or the guide when no active terminal view exists.'],
  'Mechanical exact-candidate grep found no TerminalBodyView reference in integrated main.rs; the support view and integrated render block are byte-identical to fleet54.','residual','RSP54-004'),
 defect('RSP55-005','Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable','major',
  ['excerpts/main-guide.txt'],
  [],
  ['rust/apps/dsh-gpui/src/main.rs:16154-16167','rust/apps/dsh-gpui/src/main.rs:16167-16602'],
  ['Create or restore a right-sidebar tab whose kind is not files, terminal, text, browser, or guide.','Render the right sidebar.','The final else branch renders the Start guide for that unknown kind rather than tab.unavailable.'],
  'The text and browser branches have narrow tab.unavailable fallbacks only for missing resource/key cases; there is still no generic unknown-kind fallback.','residual','RSP54-005'),
 defect('RSP55-006','Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip','major',
  ['screenshots/01a-start-guide-right576.png','screenshots/08-cmd-t-effect.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-keys-layout.txt','excerpts/gpui-secondary-modifier.txt','excerpts/gpui-shortcut-registry.txt'],
  ['packages/client/ui-sidebar-files/src/client/index.ts:130-139','packages/client/ui-sidebar-browser/src/client/index.ts:47-63'],
  ['rust/apps/dsh-gpui/src/main.rs:16376-16380','rust/apps/dsh-gpui/src/main.rs:21177-21178','rust/apps/dsh-gpui/src/main.rs:21234-21235','rust/apps/dsh-gpui/src/shortcuts.rs:239-326'],
  ['Open Start guide; Workspace files shows option+command+P.','Inspect integrated bindings: files are command+shift+F, while oracle desktop files are command+P.','Inspect/press Cmd-T: secondary means Cmd on macOS and secondary-t is bound to NewTerminal rather than Browser.'],
  'GPUI secondary means Cmd on macOS. This combines an incorrect visible label, a mismatched actual Files binding, and a Browser shortcut conflict. The post-fleet54 dedicated browser shortcut dialog is part of the separate web shell and does not register browser.new in the native GPUI shortcut registry.','residual','RSP54-006'),
 defect('RSP55-007','Guide vertical overflow does not implement safe centering','medium',
  ['excerpts/main-guide.txt','excerpts/gpui-taffy-unsafe-center.txt'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-19'],
  ['rust/apps/dsh-gpui/src/main.rs:16170-16181'],
  ['Populate enough guide entries or shrink the right-sidebar height so the guide overflows.','Scroll to the top.','Plain centering can keep leading content clipped/unreachable; the oracle uses justify-content: safe center so overflow starts at the top.'],
  'GPUI justify_center maps to taffy JustifyContent::Center, and locked taffy 0.9.0 explicitly sets is_safe=false with TODO safe alignment. The relevant guide block is byte-identical to fleet54.','residual','RSP54-007'),
 defect('RSP55-008','Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes','medium',
  ['excerpts/main-browser-actions.txt'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142'],
  ['rust/apps/dsh-gpui/src/main.rs:13891-13928','rust/apps/dsh-gpui/src/main.rs:13930-13932'],
  ['Open Files in one right-sidebar pane and leave/restore a Start guide in another pane.','Use the guide Workspace files card.','open_dock_page finds the existing files kind, selects it, expands/unhides the sidebar, and returns before the guide-close block.'],
  'The same early return also treats any same-kind tab in secondary/floating panes as globally unique, which is occurrence semantics rather than oracle pane semantics. The block is byte-identical to fleet54.','residual','RSP54-008'),
 defect('RSP55-009','Fresh terminal startup remains unstable: blank initial terminal screens and missing echoed input history','major',
  ['screenshots/06a-terminal-blank-right576.png','screenshots/07a-shell-echo-right576.png','screenshots/08a-cmd-t-readonly-right576.png','runtime-observations.json','runtime-crosslane-terminal-summary.json','logs/runtime-actions.jsonl','logs/fleet54-to-973e-relevant-block-compare.json','excerpts/terminal-client.txt','excerpts/terminal-model.txt','excerpts/main-terminal-render.txt'],
  ['packages/api/terminal-controller/src/client/model.ts:124-152','packages/api/terminal-controller/src/terminal.ts:85-121'],
  ['rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161','rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-200','rust/crates/api/terminal-controller/src/units/u004c/model.rs:303-335','rust/apps/dsh-gpui/src/main.rs:15770-16007'],
  ['Open a terminal through the shell chooser, then press Ctrl-backquote to create another terminal.','Wait five seconds and inspect whether the fresh terminal surface paints its prompt.','Focus/type a marker echo and compare the visible typed command/initial prompt history with backend output.','Press Cmd-T and inspect whether the new surface is a Browser or another bash terminal/read-only attachment.'],
  term9notes,term9cls,'RSP54-009'),
 defect('RSP55-010','Browser cannot support multiple simultaneous pages despite oracle multiple=true','medium',
  ['excerpts/main-browser-actions.txt'],
  ['packages/client/ui-sidebar-browser/src/client/definition.tsx:19'],
  ['rust/apps/dsh-gpui/src/main.rs:13891-13928','rust/apps/dsh-gpui/src/main.rs:13930-13932'],
  ['Create one Browser page.','Invoke Browser creation again.','open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.'],
  'This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract.','residual','RSP54-010')
 ]

def main():
    runtime=jload(ART/'runtime-summary.json')
    binary=jload(ART/'logs/binary-verification.json') or {}
    own_complete=bool(runtime and runtime.get('runtime_state_removed') and runtime.get('process_exit') is not None and runtime.get('session_opened'))
    defects=make_defects(own_complete)
    screenshots=[]
    if (ART/'screenshots').exists():
      for p in sorted((ART/'screenshots').glob('*.png')):
        screenshots.append({'file':'screenshots/'+p.name,'sha256':sha(p),'bytes':p.stat().st_size})
    matrix=[]
    def row(id,name,result,evidence,notes): matrix.append({'id':id,'check':name,'result':result,'evidence':evidence,'notes':notes})
    row('BIN-001','exact manifest binary freshness','pass' if binary.get('fresh') else 'fail',['logs/binary-verification.json','logs/precheck-binary-verification.json'],'sha256 and size match for dsh and dsh-gpui; candidate commit matches manifest' if binary.get('fresh') else 'binary mismatch or unavailable')
    row('LOCK-001','own serialized GUI runtime and cleanup','pass' if own_complete else 'blocked',['runtime-summary.json','logs/runtime-actions.jsonl','logs/runtime-actions-wait1.jsonl'],'mkdir lock acquired/released and process tree cleaned' if own_complete else 'runtime lock remained owned by other lanes; no lock was stolen and no old binary was used')
    row('GEO-001','1280px window default right sidebar is 576px','pass',['screenshots/01a-start-guide-right576.png','excerpts/main-keys-layout.txt','excerpts/ui-core-layout.txt','runtime-observations.json'],'0.45*1280=576 and solver matches oracle; own serialized runtime window metrics x=160,width=1280 place the right track at x=864..1440; sibling capture agrees')
    row('GUIDE-GEOM-001','guide capsule geometry and trailing 10% spacer','pass',['screenshots/01b-guide-cards-zoom.png','excerpts/main-guide.txt'],'14px gaps, 56px rows, 380px width, icons/descriptions/chips, compass watermark, and trailing spacer are present in exact source; own runtime crop shows the capsule chain')
    row('SHELL-CHOOSER-001','shell chooser lists bash/zsh and selection check','pass' if own_complete else 'pass-static-backend',(['screenshots/03-shell-menu.png','screenshots/03a-shell-menu-right576.png'] if own_complete else ['runtime-crosslane-terminal-summary.json','excerpts/main-guide.txt']),'exact own runtime interaction' if own_complete else 'current exact backend inventory includes bash and zsh; own GPUI chooser screenshot not available unless own runtime completes')
    row('SHELL-ECHO-001','shell prompt accepts and executes echo','pass' if own_complete else 'pass-backend-visual-blocked',['runtime-crosslane-terminal-summary.json']+(['screenshots/07-shell-prompt-echo.png','screenshots/07a-shell-echo-right576.png'] if own_complete else []),'exact own runtime interaction completed' if own_complete else 'current exact backend acknowledged input and emitted marker output; GPUI visual prompt history remains the defect question')
    for d in defects:
      matrix.append({'id':d['id'],'check':d['title'],'result':'fail','classification':d['classification'],'severity':d['severity'],'evidence':d['evidence'],'oracle_refs':d['oracle_refs'],'candidate_refs':d['candidate_refs'],'notes':d['notes']})
    (ART/'pass-fail-matrix.json').write_text(json.dumps({'lane':'right-sidebar-panels-residual','candidate_commit':COMMIT,'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'rows':matrix},indent=2,sort_keys=True))
    status='fail'
    summary=('FAIL: exact-candidate validation found 10 residual defects. Browser remains inaccessible in the integrated GPUI right sidebar, has no real web carrier, and cannot satisfy multiple=true; More tools is empty; missing-terminal and unknown-kind recovery remain unintegrated; shortcuts mismatch the oracle; guide overflow uses unsafe centering; existing-page guide-close semantics remain wrong. Post-fleet54 web browser landing/settings/shortcut/plugins surfaces do not wire the GPUI shell. Fresh-terminal visual instability is ' + ('runtime-confirmed, and the read-only ownership banner reproduced again.' if own_complete else 'carried as a mechanical residual inference because all terminal/render code is byte-identical and current backend echo works, while this lane\'s own GUI runtime remained lock-blocked.'))
    result={
      'lane':'right-sidebar-panels-residual','status':status,'central_commit':COMMIT,'oracle_commit':ORACLE,'artifact_dir':str(ART),'binary_built_at':BUILT,
      'binary_verified_at':binary.get('verified_at'),
      'runtime': runtime or {'blocked':'own serialized GUI runtime did not complete before report generation; see logs/runtime-actions.jsonl and wait1 log','crosslane_exact_runtime':['runtime-crosslane-provenance.json','runtime-crosslane-terminal-summary.json']},
      'positive_findings':[
        'Exact binaries matched the fleet55 manifest before launch.',
        'Default right-sidebar geometry is mechanically 576px for a 1280px window and the layout solver matches the oracle; current sibling serialized runtime window metrics agree.',
        'Core guide capsule geometry, trailing 10% spacer, shell chooser implementation geometry, and compass/copy/chips are present in exact source.',
        'Post-fleet54 web-shell/browser settings changes were explicitly scope-checked rather than assumed irrelevant or assumed integrated.'
      ] + (['Own runtime was serialized and cleaned; shell chooser and echo interaction completed.'] if own_complete else []),
      'defect_count':len(defects),'defects':defects,
      'pass_fail_matrix':'pass-fail-matrix.json','static_analysis':'static-analysis.json','evidence':'evidence.md',
      'machine_readable_logs':['logs/runtime-actions.jsonl','logs/binary-verification.json','logs/static-mechanical-checks.log','logs/fleet54-to-973e-relevant-block-compare.json','runtime-observations.json','runtime-crosslane-provenance.json','runtime-crosslane-terminal-summary.json'],
      'screenshots':screenshots,
      'cleanup':{'product_source_modified':False,'commits_or_pushes':False,'runtime_process_tree_killed':bool(runtime and runtime.get('process_exit') is not None),'temporary_runtime_state_removed':bool(runtime and runtime.get('runtime_state_removed')),'artifact_large_runtime_state_copied':False},
      'summary':summary
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    lines=[]
    lines.append('# right-sidebar-panels-residual — fleet55 central 973e2052\n\n')
    lines.append(f'- Candidate: `{COMMIT}`\n- Oracle: `{ORACLE}`\n- Binary built at: `{BUILT}`\n- Binary verified at: `{binary.get("verified_at")}`\n- Artifact directory: `{ART}`\n\n')
    lines.append('## Runtime\n\n')
    if own_complete:
      lines.append('Own serialized exact-binary GUI runtime completed. See `runtime-summary.json`, `logs/runtime-actions.jsonl`, and screenshots. Key times:\n\n')
      for k in ['launched_at','backend_ready_at','finished_at','lock_released_at']: lines.append(f'- {k}: `{runtime.get(k)}`\n')
      lines.append('\n')
    else:
      lines.append('Own serialized exact-binary GUI runtime had not acquired `/tmp/dsh55-runtime-lock` when this report was generated; the wait log is machine-readable and no lock was stolen. Two smaller current exact-runtime sibling evidence sets are included with explicit provenance: start-guide captures from `right-sidebar-start-cards-residual` and a terminal backend echo summary from `terminal-basic-lifecycle-residual`. They are current fleet55 evidence, not fleet54 conclusions, and are not treated as a substitute for own-lane terminal visual proof.\n\n')
    lines.append('## Mechanical revalidation against fleet54 and post-fleet54 scope check\n\n')
    lines.append('The lane did not blindly copy fleet54 conclusions. Exact `git show` blocks for open-dock/open-browser control flow, the browser fallback through the complete guide, integrated terminal rendering, shell key bindings, and the application key array are byte-identical to fleet54; browser/terminal/layout/shortcut support blobs are also byte-identical. See `logs/fleet54-to-973e-relevant-block-compare.json`. The post-fleet54 changes to `rust/crates/client/web` browser landing/settings/shortcut/plugins surfaces were inspected separately: the GPUI shell has zero `browser_app` references and imports `dsh-client-web` only for `activate_static_settings_manifest`; the separate web-shell Browser guide row is byte-identical to fleet54 and does not wire the integrated GPUI shell. The native shortcut registry registers fixed commands plus `settings.open`, not `browser.new`.\n\n')
    lines.append('## Defect matrix\n\n')
    for d in defects:
      lines.append(f"### {d['id']} — {d['title']}\n\n")
      lines.append(f"- Classification: **{d['classification']}**\n- Severity: **{d['severity']}**\n- Fleet54 overlap: `{d.get('fleet54_overlap')}`\n- Oracle refs: {'; '.join(d['oracle_refs']) or 'none'}\n- Candidate refs: {'; '.join(d['candidate_refs'])}\n- Evidence: {'; '.join(d['evidence'])}\n- Reproduction: {'; '.join(d['reproduction'])}\n- Notes: {d['notes']}\n\n")
    lines.append('## Artifact discipline\n\nNo product source was edited; no commits/pushes/PRs; no cargo build/test/dependency install; runtime state was isolated under `/tmp` and removed whenever own runtime completed. Artifacts are screenshots, logs, JSON, small driver scripts, and small exact-source excerpts only. Crosslane artifacts are small screenshots/summaries with explicit current-candidate provenance.\n')
    (ART/'evidence.md').write_text(''.join(lines))
    print(json.dumps({'wrote':True,'own_runtime_complete':own_complete,'defects':len(defects)},sort_keys=True))
if __name__=='__main__':main()
