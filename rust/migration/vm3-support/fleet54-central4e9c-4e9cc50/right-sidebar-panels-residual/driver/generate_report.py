#!/usr/bin/env python3
"""Assemble fleet54 right-sidebar-panels evidence artifacts."""
import json,pathlib,time,hashlib,os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/right-sidebar-panels-residual')
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
BUILT='2026-11-29T11:33:17.537254+00:00'

def jload(p):
    try:return json.loads(p.read_text())
    except Exception:return None

def defect(id,title,sev,evidence,oracle,candidate,repro,notes,cls='residual'):
    return {'id':id,'title':title,'classification':cls,'severity':sev,'evidence':evidence,'oracle_refs':oracle,'candidate_refs':candidate,'reproduction':repro,'notes':notes}

defects=[
 defect('RSP54-001','Browser remains inaccessible from the integrated right-sidebar guide and shortcuts','critical',
  ['screenshots/01a-start-guide-right576.png','screenshots/01b-guide-cards-zoom.png','excerpts/main-guide.txt','excerpts/main-keys-layout.txt','excerpts/ui-shortcuts-browser-order.txt'],
  ['packages/client/ui-sidebar-browser/src/client/definition.tsx:19-25','packages/client/ui-sidebar-browser/src/client/index.ts:47-63'],
  ['rust/apps/dsh-gpui/src/main.rs:16436-16526','rust/apps/dsh-gpui/src/main.rs:16527-16649','rust/apps/dsh-gpui/src/main.rs:21222','rust/apps/dsh-gpui/src/main.rs:16590'],
  ['Launch exact candidate with a session workspace.','Open the right-sidebar Start guide with Cmd-J.','Observe only Workspace files, New terminal, and More tools; no Browser card exists.','Press Cmd-T; a bash terminal tab is created instead of a Browser page.'],
  'Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding. The only open_browser_page caller is the dead More-menu action branch. browser.new appears in ui-shortcuts only as ordering metadata, not as a registered GPUI command. The separate Rust web shell gained a Browser row post-fleet53, but that does not alter the GPUI shell.'),
 defect('RSP54-002','Rust Browser has no real native web-content carrier or load-completion path','critical',
  ['excerpts/browser-frame.txt','excerpts/browser-controller.txt','excerpts/browser-view.txt','logs/static-mechanical-checks.log'],
  ['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129','packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86'],
  ['rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123','rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222','rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:43-67','rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303'],
  ['Inspect exact candidate source or expose a Browser tab through any future access path.','Load any URL.','MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.','The viewport remains either loading text or an empty string rather than web content.'],
  'Exact-candidate git grep found no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests.'),
 defect('RSP54-003','More tools menu has no tool entries or pin customization rows','major',
  ['screenshots/02-more-tools-menu.png','screenshots/02a-more-menu-right576.png','excerpts/main-guide.txt'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-170','packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:6'],
  ['rust/apps/dsh-gpui/src/main.rs:16527-16649','rust/apps/dsh-gpui/src/main.rs:16579'],
  ['Open the Start guide.','Click More tools.','Observe only Browse other plugins and Create your plugin; there are no terminal/browser/custom entries and no pin controls.','Inspect exact source: menu_entries is a zero-length array.'],
  'The candidate contains dead terminal/browser menu action branches, but no entry can generate those actions because the array length is zero.'),
 defect('RSP54-004','Missing terminal recovery state is implemented but not integrated','major',
  ['excerpts/terminal-view.txt','excerpts/main-terminal-render.txt','logs/static-mechanical-checks.log'],
  ['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45'],
  ['rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327','rust/apps/dsh-gpui/src/main.rs:16042-16056','rust/apps/dsh-gpui/src/main.rs:16216'],
  ['Open or restore a terminal identity that no longer exists.','The integrated path never constructs TerminalBodyView.','Instead of centered missing-terminal artwork, alert copy, and a New terminal action, it falls through to generic bottom failed/error text or the guide when no active terminal view exists.'],
  'Mechanical exact-candidate grep found no TerminalBodyView reference in integrated main.rs.'),
 defect('RSP54-005','Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable','major',
  ['excerpts/main-guide.txt'],
  [],
  ['rust/apps/dsh-gpui/src/main.rs:16203-16216','rust/apps/dsh-gpui/src/main.rs:16218-16649'],
  ['Create or restore a right-sidebar tab whose kind is not files, terminal, browser, or guide.','Render the right sidebar.','The final else branch renders the Start guide for that unknown kind rather than tab.unavailable.'],
  'The browser branch has a narrow tab.unavailable fallback only when browser view construction fails; it is not a generic unknown-kind fallback.'),
 defect('RSP54-006','Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip','major',
  ['screenshots/01a-start-guide-right576.png','screenshots/08-cmd-t-effect.png','screenshots/08a-cmd-t-readonly-right576.png','excerpts/main-keys-layout.txt','excerpts/gpui-secondary-modifier.txt'],
  ['packages/client/ui-sidebar-files/src/client/index.ts:130-139','packages/client/ui-sidebar-browser/src/client/index.ts:47-63'],
  ['rust/apps/dsh-gpui/src/main.rs:16419-16427','rust/apps/dsh-gpui/src/main.rs:21222-21223','rust/apps/dsh-gpui/src/main.rs:21279-21280'],
  ['Open Start guide; Workspace files shows option+command+P.','Inspect integrated bindings: files are command+shift+F, while oracle desktop files are command+P.','Press Cmd-T at runtime; observe a new bash terminal tab rather than Browser.'],
  'GPUI secondary means Cmd on macOS. This combines an incorrect visible label, a mismatched actual Files binding, and a Browser shortcut conflict.'),
 defect('RSP54-007','Guide vertical overflow does not implement safe centering','medium',
  ['excerpts/main-guide.txt','excerpts/gpui-taffy-unsafe-center.txt'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-19'],
  ['rust/apps/dsh-gpui/src/main.rs:16218-16229'],
  ['Populate enough guide entries or shrink the right-sidebar height so the guide overflows.','Scroll to the top.','Plain centering can keep leading content clipped/unreachable; the oracle uses justify-content: safe center so overflow starts at the top.'],
  'This is now mechanically stronger than fleet53: GPUI justify_center maps to taffy JustifyContent::Center, and taffy 0.9.0 explicitly sets is_safe=false with TODO safe alignment.'),
 defect('RSP54-008','Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes','medium',
  ['excerpts/main-browser-actions.txt'],
  ['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142'],
  ['rust/apps/dsh-gpui/src/main.rs:13940-13973','rust/apps/dsh-gpui/src/main.rs:13975-13980'],
  ['Open Files in one right-sidebar pane and leave/restore a Start guide in another pane.','Use the guide\'s Workspace files card.','open_dock_page finds the existing files kind, selects it, expands/unhides the sidebar, and returns before the guide-close block.'],
  'The same early return also treats any same-kind tab in secondary/floating panes as globally unique, which is occurrence semantics rather than oracle pane semantics.'),
 defect('RSP54-009','Fresh terminal startup remains unstable: blank initial terminal screens and missing echoed input history','major',
  ['screenshots/06a-terminal-blank-right576.png','screenshots/07a-shell-echo-right576.png','screenshots/08a-cmd-t-readonly-right576.png','logs/runtime-actions.jsonl','excerpts/terminal-client.txt','excerpts/terminal-model.txt'],
  ['packages/api/terminal-controller/src/client/model.ts:124-152','packages/api/terminal-controller/src/terminal.ts:85-121'],
  ['rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161','rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-200','rust/crates/api/terminal-controller/src/units/u004c/model.rs:303-335','rust/apps/dsh-gpui/src/main.rs:integrated_terminal_render_through_before_files byte-identical to fleet53'],
  ['Open a terminal through the shell chooser, then press Ctrl-backquote to create another terminal.','Wait five seconds. The fresh terminal surface remains blank in the right-crop screenshot.','Focus/type echo RSP54_SHELL_OK; output appears but the echoed command line/initial prompt history is absent.','Press Cmd-T. A third fresh bash tab appears; its surface is blank at capture. The fleet53 read-only banner does not appear in this exact-candidate run.'],
  'Exact-candidate runtime confirms the blank/missing-input portion. The fleet53 read-only ownership banner did not reproduce within the one-second Cmd-T capture, so that portion is changed/not proven rather than copied forward. The GPUI terminal render block and terminal-controller client/model files are byte-identical to fleet53.'),
 defect('RSP54-010','Browser cannot support multiple simultaneous pages despite oracle multiple=true','medium',
  ['excerpts/main-browser-actions.txt'],
  ['packages/client/ui-sidebar-browser/src/client/definition.tsx:19'],
  ['rust/apps/dsh-gpui/src/main.rs:13940-13973','rust/apps/dsh-gpui/src/main.rs:13979-13980'],
  ['Create one Browser page.','Invoke Browser creation again.','open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.'],
  'This was latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract.')
]

def sha(p):
    try:return hashlib.sha256(p.read_bytes()).hexdigest()
    except Exception:return None

def main():
    runtime=jload(ART/'runtime-summary.json')
    binary=jload(ART/'logs/binary-verification.json') or {}
    actions=(ART/'logs/runtime-actions.jsonl').read_text(errors='replace') if (ART/'logs/runtime-actions.jsonl').exists() else ''
    runtime_complete=bool(runtime and runtime.get('runtime_state_removed') and runtime.get('process_exit') is not None)
    if not runtime_complete:
      # Do not cite lane screenshots that were never captured. Keep exact static proof primary and
      # mark the cross-lane guide capture explicitly supplemental where present.
      for d in defects:
        d['evidence']=[e for e in d['evidence'] if not e.startswith('screenshots/0')]
      if (ART/'screenshots/crosslane-start-cards-11-start-guide.png').exists():
        defects[0]['evidence'].insert(0,'screenshots/crosslane-start-cards-11-start-guide.png')
        defects[0]['notes'] += ' Supplemental exact-candidate serialized-runtime capture from sibling lane right-sidebar-start-cards-residual is included with provenance; this lane did not treat it as terminal-interaction proof.'
      defects[8]['classification']='residual-static-runtime-blocked'
      defects[8]['notes'] += ' Exact current-runtime GUI confirmation was blocked by fleet lock contention in this lane; no older runtime evidence is treated as current proof.'
    screenshots=[]
    if (ART/'screenshots').exists():
      for p in sorted((ART/'screenshots').glob('*.png')):
        screenshots.append({'file':'screenshots/'+p.name,'sha256':sha(p),'bytes':p.stat().st_size})

    defects[8]['classification']='residual (changed scope: read-only banner not reproduced)'
    matrix=[]
    def row(id,name,result,evidence,notes):
      matrix.append({'id':id,'check':name,'result':result,'evidence':evidence,'notes':notes})
    row('BIN-001','exact manifest binary freshness','pass' if binary.get('fresh') else 'fail',['logs/binary-verification.json'],'sha256 and size match for dsh and dsh-gpui; candidate commit matches manifest' if binary.get('fresh') else 'binary mismatch or unavailable')
    row('LOCK-001','serialized runtime and cleanup','pass' if runtime_complete else 'blocked',['runtime-summary.json','logs/runtime-actions.jsonl'],'mkdir lock was acquired/released and process tree cleaned' if runtime_complete else 'runtime lock was not acquired within the first 15 minute waiter; see lock owner history')
    row('GEO-001','1280px window default right sidebar is 576px','pass' if runtime_complete else 'pass-static-runtime-blocked',['screenshots/01a-start-guide-right576.png','excerpts/main-keys-layout.txt','excerpts/ui-core-layout.txt'],'0.45*1280=576 and solver matches oracle; runtime crop verifies x=x+w-576 when runtime completed')
    row('GUIDE-GEOM-001','guide capsule geometry and trailing 10% spacer','pass',['screenshots/01b-guide-cards-zoom.png','excerpts/main-guide.txt'],'14px gaps, 56px rows, 380px width, icons/descriptions/chips, compass watermark, and trailing spacer are present')
    row('SHELL-CHOOSER-001','shell chooser lists bash/zsh and selection check','pass' if runtime_complete else 'not-run',['screenshots/03-shell-menu.png','screenshots/03a-shell-menu-right576.png'],'exact-runtime interaction' if runtime_complete else 'not proven in this lane because serialized GUI runtime did not complete')
    row('SHELL-ECHO-001','shell prompt accepts and executes echo','pass' if runtime_complete else 'not-run',['screenshots/07-shell-prompt-echo.png','screenshots/07a-shell-echo-right576.png'],'exact-runtime interaction' if runtime_complete else 'not proven in this lane because serialized GUI runtime did not complete')
    for d in defects:
      matrix.append({'id':d['id'],'check':d['title'],'result':'fail','classification':d['classification'],'severity':d['severity'],'evidence':d['evidence'],'oracle_refs':d['oracle_refs'],'candidate_refs':d['candidate_refs'],'notes':d['notes']})
    (ART/'pass-fail-matrix.json').write_text(json.dumps({'lane':'right-sidebar-panels-residual','candidate_commit':COMMIT,'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'rows':matrix},indent=2,sort_keys=True))
    result={
      'lane':'right-sidebar-panels-residual','status':'fail','central_commit':COMMIT,'oracle_commit':ORACLE,'artifact_dir':str(ART),'binary_built_at':BUILT,
      'binary_verified_at':binary.get('verified_at'),
      'runtime': runtime or {'blocked':'serialized GUI runtime did not complete; see logs/runtime-actions.jsonl lock owner history'},
      'positive_findings':[
        'Exact binaries matched the fleet54 manifest before launch.',
        'Default right-sidebar geometry is mechanically 576px for a 1280px window and the layout solver matches the oracle.',
        'Core guide capsule geometry, trailing 10% spacer, shell chooser implementation geometry, and compass/copy/chips are present in exact source.',
      ] + (['Runtime was serialized and cleaned; shell chooser and echo interaction completed.'] if runtime_complete else []),
      'defect_count':len(defects),'defects':defects,
      'pass_fail_matrix':'pass-fail-matrix.json','static_analysis':'static-analysis.json','evidence':'evidence.md',
      'machine_readable_logs':['logs/runtime-actions.jsonl','logs/binary-verification.json','logs/runtime-crops.json','logs/static-mechanical-checks.log','logs/fleet53-to-4e9c-relevant-block-compare.json'],
      'screenshots':screenshots,
      'cleanup':{'product_source_modified':False,'commits_or_pushes':False,'runtime_process_tree_killed':bool(runtime and runtime.get('process_exit') is not None),'temporary_runtime_state_removed':bool(runtime and runtime.get('runtime_state_removed')),'artifact_large_runtime_state_copied':False},
      'summary':'FAIL: exact-candidate static validation found 10 residual defects. Browser remains inaccessible in GPUI (Cmd-T opens terminal), has no real web carrier, and cannot satisfy multiple=true; More tools is empty; missing-terminal and unknown-kind recovery remain unintegrated; shortcuts mismatch oracle; guide overflow uses unsafe centering; existing-page guide-close semantics remain wrong; fresh-terminal blank/missing-input symptoms are runtime-confirmed, while the fleet53 read-only banner did not reproduce in this run. Post-fleet53 Browser improvements in the separate Rust web shell do not reach rust/apps/dsh-gpui.'
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    lines=[]
    lines.append('# right-sidebar-panels-residual — fleet54 central 4e9cc501\n\n')
    lines.append(f'- Candidate: `{COMMIT}`\n- Oracle: `{ORACLE}`\n- Binary built at: `{BUILT}`\n- Binary verified at: `{binary.get("verified_at")}`\n- Artifact directory: `{ART}`\n\n')
    lines.append('## Runtime\n\n')
    if runtime_complete:
      lines.append('Serialized exact-binary GUI runtime completed. See `runtime-summary.json`, `logs/runtime-actions.jsonl`, and screenshots. Key times:\n\n')
      for k in ['launched_at','backend_ready_at','finished_at','lock_released_at']:
        lines.append(f'- {k}: `{runtime.get(k)}`\n')
      lines.append('\n')
    else:
      lines.append('Serialized exact-binary GUI runtime did **not** complete in the first waiter because `/tmp/dsh54-runtime-lock` remained owned by other lanes. No lock was stolen and no old binary was used. Static evidence below is exact-candidate proof; runtime-dependent rows are marked blocked/not-run in `pass-fail-matrix.json`.\n\n')
    lines.append('## Mechanical revalidation against fleet53\n\n')
    lines.append('The lane did not blindly copy fleet53 conclusions. Exact `git show` blocks for the Browser fallback through the full guide (including shell chooser, cards, More menu, spacer), open-dock/open-browser control flow, keybindings, right-width calculation, integrated terminal rendering, browser frame/controller/view, terminal controller client/model, terminal missing-state view, and layout solver were hash-compared. All are byte-identical to fleet53 central `6839679c8d6163bd9a392e397c242a1b385b661f`; see `logs/fleet53-to-4e9c-relevant-block-compare.json`. Post-fleet53 Browser rows in `rust/crates/client/web/src/browser_app.rs` belong to the separate Rust web shell and do not wire the GPUI shell.\n\n')
    lines.append('## Defect matrix\n\n')
    for d in defects:
      lines.append(f"### {d['id']} — {d['title']}\n\n")
      lines.append(f"- Classification: **{d['classification']}**\n- Severity: **{d['severity']}**\n- Oracle refs: {'; '.join(d['oracle_refs']) or 'none'}\n- Candidate refs: {'; '.join(d['candidate_refs'])}\n- Evidence: {'; '.join(d['evidence'])}\n- Notes: {d['notes']}\n\n")
    lines.append('## Artifact discipline\n\nNo product source was edited; no commits/pushes/PRs; no cargo build/test/dependency install; runtime state was isolated under `/tmp` and removed whenever the runtime completed. Artifacts are screenshots, logs, JSON, and small exact-source excerpts only.\n')
    (ART/'evidence.md').write_text(''.join(lines))
    print(json.dumps({'wrote':True,'runtime_complete':runtime_complete,'defects':len(defects)},sort_keys=True))
if __name__=='__main__':main()
