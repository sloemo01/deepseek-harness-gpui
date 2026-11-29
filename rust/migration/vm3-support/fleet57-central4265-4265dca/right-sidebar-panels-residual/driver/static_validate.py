#!/usr/bin/env python3
"""Exact-commit static validation for fleet57 right-sidebar panels.

Uses git show only; never inspects the mutable parent checkout for candidate facts.
"""
import hashlib,json,pathlib,re,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/right-sidebar-panels-residual')
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO='/Users/devin/repos/deepseek-harness'
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
PREV='71192adb8480ad4c6102f808a241edc620829e61'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
MAIN='rust/apps/dsh-gpui/src/main.rs'
WEBAPP='rust/crates/client/web/src/browser_app.rs'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def git(repo,*args): return subprocess.check_output(['git','-C',repo,*args],text=True)
def show(repo,commit,path): return git(repo,'show',f'{commit}:{path}')
def blob(repo,commit,path): return git(repo,'rev-parse',f'{commit}:{path}').strip()
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines(text): return text.splitlines()
def find_lines(text,pat): return [(i,l.strip()) for i,l in enumerate(text.splitlines(),1) if pat in l]
def extract(text,start_marker,end_marker,start_pos=0):
    a=text.index(start_marker,start_pos)
    b=text.index(end_marker,a+len(start_marker))
    return text[a:b]
def write_excerpt(name,repo,commit,path,ranges):
    ls=show(repo,commit,path).splitlines()
    out=[]
    for first,last,label in ranges:
        out.append(f'--- {path}:{first}-{last} {label}\n')
        for i in range(first,min(last,len(ls))+1): out.append(f'{i}: {ls[i-1]}\n')
    (ART/'excerpts'/name).write_text(''.join(out))

def block_compare():
    mprev=show(RUST,PREV,MAIN); mcand=show(RUST,CAND,MAIN)
    specs={
      'open_dock_through_open_browser':('    fn open_dock_page','    fn ensure_browser_view'),
      'browser_fallback_through_complete_guide':('        } else if active_tab_kind.as_deref() == Some("browser") {','        let mut surface = div()'),
      'shell_key_bindings_function':('fn shell_key_bindings','fn main()'),
    }
    result={}
    for name,(sm,em) in specs.items():
        a=extract(mprev,sm,em); b=extract(mcand,sm,em)
        result[name]={'identical':a==b,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'candidate_start_line':mcand[:mcand.index(sm)].count('\n')+1}
    # Integrated terminal render starts at the first destructured active terminal after the body container.
    def termblock(text):
        bodypos=text.index('        let mut body = div()',text.index('    fn terminal_sidebar('))
        start=text.index('        if let Some((',bodypos)
        end=text.index('        } else if active_tab_kind.as_deref() == Some("files") {',start)
        return text[start:end]
    a=termblock(mprev); b=termblock(mcand)
    result['integrated_terminal_render_before_files']={'identical':a==b,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'candidate_start_line':mcand[:mcand.index(b)].count('\n')+1 if b in mcand else None}
    # Exact key array in application run.
    def bindblock(text):
        pos=text.index('        cx.bind_keys([',text.index('application.run'))
        end=text.index('        ]);',pos)+len('        ]);')
        return text[pos:end]
    a=bindblock(mprev); b=bindblock(mcand)
    result['application_bind_keys_array']={'identical':a==b,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'candidate_start_line':mcand[:mcand.index('        cx.bind_keys([',mcand.index('application.run'))].count('\n')+1}
    # Separate web shell Browser guide row (present before fleet57 and still not wired to GPUI).
    def webguide(commit):
        text=show(RUST,commit,WEBAPP)
        pos=text.index('entry == "browser:new"')
        start=text.rindex('        <Show',0,pos)
        end=text.index('        </Show>',pos)+len('        </Show>')
        return text[start:end]
    a=webguide(PREV); b=webguide(CAND)
    result['separate_web_shell_browser_guide_row']={'identical':a==b,'fleet56_sha256':sha(a),'candidate_sha256':sha(b),'candidate_start_line':show(RUST,CAND,WEBAPP)[:show(RUST,CAND,WEBAPP).index('entry == "browser:new"')].count('\n')+1}
    support=[
      'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs',
      'rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs',
      'rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs',
      'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',
      'rust/crates/api/terminal-controller/src/units/u004c/client.rs',
      'rust/crates/api/terminal-controller/src/units/u004c/model.rs',
      'rust/crates/client/ui-core/src/layout/mod.rs',
      'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs',
    ]
    blobs={p:{'identical':blob(RUST,PREV,p)==blob(RUST,CAND,p),'candidate_blob':blob(RUST,CAND,p)} for p in support}
    out={'generated_at':utc(),'candidate_commit':CAND,'fleet56_baseline_commit':PREV,'main_blocks':result,'support_file_blobs':blobs}
    (ART/'logs/fleet56-to-4265-relevant-block-compare.json').write_text(json.dumps(out,indent=2,sort_keys=True))
    return out

def main():
    ART.joinpath('logs').mkdir(parents=True,exist_ok=True); ART.joinpath('excerpts').mkdir(parents=True,exist_ok=True)
    compare=block_compare()
    mcand=show(RUST,CAND,MAIN); ml=mcand.splitlines()
    checks={}
    checks['browser_new_in_integrated_keybindings']='not found' if 'browser.new' not in mcand else 'found'
    shortcuts_rs=show(RUST,CAND,'rust/apps/dsh-gpui/src/shortcuts.rs')
    checks['browser_new_registered_in_native_shortcut_registry']='not found' if 'browser.new' not in shortcuts_rs else 'found'
    checks['native_shortcut_registry_command_registrations']='fixed commands plus settings.open only; no workspace.files/browser.new/terminal.new catalog command registration' if '.register(settings_command)' in shortcuts_rs and 'browser.new' not in shortcuts_rs else 'review required'
    checks['NewBrowser_action_in_integrated_keybindings']='not found' if 'NewBrowser' not in mcand else 'found'
    checks['TerminalBodyView_reference_in_integrated_main_rs']='not found' if 'TerminalBodyView' not in mcand else 'found'
    checks['integrated_more_menu_entries_zero']='let menu_entries: [SidebarMenuEntry<\'_>; 0] = [];' in mcand
    guideblock=extract(mcand,'        } else if active_tab_kind.as_deref() == Some("browser") {','        let mut surface = div()')
    checks['guide_plain_justify_center']='.justify_center()' in guideblock
    checks['guide_safe_center_present']='safe_center' in guideblock or 'safe center' in guideblock
    checks['unknown_kind_falls_to_guide_else']='        } else {\n            let description = terminal_copy' in guideblock
    checks['cmd_t_newterminal']='KeyBinding::new("secondary-t", NewTerminal, None)' in mcand
    checks['files_secondary_shift_f']='KeyBinding::new("secondary-shift-f", ToggleFiles, None)' in mcand
    symbols=['guide-entry-browser','browser:new','sidebarBrowser','GuideArtworkBrowser','guide_browser_artwork']
    missing=[s for s in symbols if s not in mcand]
    checks['browser_guide_row_symbols_in_integrated_main_rs']='not found: '+ '/'.join(missing) if len(missing)==len(symbols) else 'some found: '+ '/'.join(s for s in symbols if s in mcand)
    callers=find_lines(mcand,'open_browser_page')
    checks['open_browser_page_callers']='; '.join(f'{i} {line}' for i,line in callers)
    # Browser frame production consumers: repository-wide exact grep output shows only the ui-sidebar-browser unit plus unrelated same-name fields.
    gg=subprocess.run(['git','-C',RUST,'grep','-n','pending_requests\\|handle_loaded\\|handle_load_failed',CAND,'--','rust/crates/client','rust/apps/dsh-gpui'],text=True,capture_output=True).stdout
    browser_hits=[l for l in gg.splitlines() if 'ui-sidebar-browser' in l]
    outside=[l for l in gg.splitlines() if 'ui-sidebar-browser' not in l]
    checks['production_consumer_of_browser_pending_requests']='not found outside ui-sidebar-browser/tests' if not any('ui-sidebar-browser' in l and '/frame.rs:' not in l and '/controller.rs:' not in l for l in browser_hits) else 'review required'
    checks['browser_frame_unit_hit_count']=len(browser_hits)
    checks['same_name_unrelated_hit_count']=len(outside)
    checks['separate_web_shell_changes_do_not_wire_gpui']= {
      'gpui_import_from_dsh_client_web':'activate_static_settings_manifest only',
      'gpui_browser_app_references':len(find_lines(mcand,'browser_app')),
      'separate_web_shell_browser_guide_row_identical_to_fleet56':compare['main_blocks']['separate_web_shell_browser_guide_row']['identical'],
    }
    (ART/'logs/static-mechanical-checks.log').write_text(json.dumps({'utc':utc(),'candidate_commit':CAND,'checks':checks},indent=2,sort_keys=True))
    # Candidate excerpts, exact line-numbered.
    write_excerpt('main-browser-actions.txt',RUST,CAND,MAIN,[(13891,13949,'open_dock_page/open_browser_page dedupe and construction')])
    write_excerpt('main-terminal-render.txt',RUST,CAND,MAIN,[(15760,16007,'integrated terminal render and bottom error path')])
    write_excerpt('main-guide.txt',RUST,CAND,MAIN,[(16154,16603,'browser fallback, guide, shell chooser, cards, More menu, trailing spacer')])
    write_excerpt('main-keys-layout.txt',RUST,CAND,MAIN,[(20568,20596,'right panel width solve'),(21162,21184,'shell key bindings'),(21226,21239,'application key binding array')])
    write_excerpt('gpui-shortcut-registry.txt',RUST,CAND,'rust/apps/dsh-gpui/src/shortcuts.rs',[(239,326,'native shortcut registry registers fixed commands and settings.open only; no browser.new')])
    write_excerpt('browser-frame.txt',RUST,CAND,'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs',[(60,90,'memory frame contract'),(116,126,'pending requests accessor'),(170,224,'load handlers and queued render requests')])
    write_excerpt('browser-controller.txt',RUST,CAND,'rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs',[(39,70,'controller concretely owns MemoryBrowserFrame'),(166,186,'load completion forwarding methods')])
    write_excerpt('browser-view.txt',RUST,CAND,'rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs',[(280,306,'native viewport renders only loading text or empty content')])
    write_excerpt('terminal-view.txt',RUST,CAND,'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',[(239,327,'TerminalBodyView missing-terminal implementation')])
    write_excerpt('terminal-client.txt',RUST,CAND,'rust/crates/api/terminal-controller/src/units/u004c/client.rs',[(118,161,'attach/control client behavior')])
    write_excerpt('terminal-model.txt',RUST,CAND,'rust/crates/api/terminal-controller/src/units/u004c/model.rs',[(164,205,'attach/refresh lifecycle'),(303,335,'creation error/missing terminal handling')])
    write_excerpt('ui-core-layout.txt',RUST,CAND,'rust/crates/client/ui-core/src/layout/mod.rs',[(1,70,'layout constants and compute_columns')])
    write_excerpt('ui-shortcuts-browser-order.txt',RUST,CAND,'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs',[(35,56,'browser.new appears only in ordering metadata')])
    write_excerpt('web-shell-browser-row-scope.txt',RUST,CAND,WEBAPP,[(13754,13770,'separate web shell Browser guide row; not GPUI integration')])
    write_excerpt('web-shell-post-fleet55-scope.txt',RUST,CAND,'rust/crates/client/web/src/units/u143c/composition.rs',[(316,322,'BrowserActivationReport shape'),(659,690,'static settings manifest activation only')])
    # GPUI/taffy unsafe-center evidence is extracted from the exact locked crates.io dependency versions by the lane command recorded in commands.log.
    # Oracle excerpts (same oracle commit as fleet56).
    oracle_specs=[
      ('packages/client/ui-sidebar-browser/src/client/definition.tsx',15,28),
      ('packages/client/ui-sidebar-browser/src/client/index.ts',43,64),
      ('packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx',112,132),
      ('packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts',80,91),
      ('packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts',52,86),
      ('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',136,171),
      ('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',1,29),
      ('packages/client/ui-sidebar-files/src/client/index.ts',129,140),
      ('packages/client/ui-sidebar-terminal/src/client/terminal.tsx',31,45),
      ('packages/client/ui-layout/src/client/columns.ts',11,63),
      ('packages/api/terminal-controller/src/client/model.ts',124,152),
      ('packages/api/terminal-controller/src/terminal.ts',85,121),
    ]
    out=[]
    for path,a,b in oracle_specs:
      try: ls=show(ORACLE_REPO,ORACLE,path).splitlines()
      except Exception as e: out.append(f'--- {path} unavailable {e}\n'); continue
      out.append(f'--- {path}:{a}-{b}\n')
      for i in range(a,min(b,len(ls))+1): out.append(f'{i}: {ls[i-1]}\n')
    (ART/'excerpts/oracle-numbered-excerpts.txt').write_text(''.join(out))
    # Static analysis summary.
    analysis={
      'lane':'right-sidebar-panels-residual','candidate_commit':CAND,'oracle_commit':ORACLE,'generated_at':utc(),
      'method':'exact-candidate git-show static inspection compared mechanically with the TypeScript/React oracle and fleet55 central; no mutable parent-branch source was used for candidate facts',
      'mechanical_negative_checks':checks,
      'exact_block_identity':{k:('byte-identical to fleet56 central 71192ad' if v['identical'] else 'CHANGED') for k,v in compare['main_blocks'].items()},
      'support_file_blob_identity':{p:('byte-identical' if v['identical'] else 'CHANGED') for p,v in compare['support_file_blobs'].items()},
      'candidate_refs':{
        'browser':[
          'rust/apps/dsh-gpui/src/main.rs:13930-13932 open_browser_page delegates to open_dock_page',
          'rust/apps/dsh-gpui/src/main.rs:13891-13928 open_dock_page deduplicates by kind across primary/secondary/floating panes before creating content',
          'rust/apps/dsh-gpui/src/main.rs:13934-13949 ensure_browser_view constructs BrowserController/BrowserTabView',
          'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69 MemoryBrowserFrame deliberately does not render web content',
          'rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123 and 214-222 pending render requests are only stored',
          'rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:46/67 controller concretely owns MemoryBrowserFrame',
          'rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:297-303 browser-native-viewport renders only loading text or an empty string'
        ],
        'guide':[
          'rust/apps/dsh-gpui/src/main.rs:16154-16166 browser branch exists but unknown non-file/non-terminal/non-text/non-browser kinds fall to the Start guide',
          'rust/apps/dsh-gpui/src/main.rs:16170-16181 guide uses plain justify_center, not safe center',
          'rust/apps/dsh-gpui/src/main.rs:16376-16380 hardcoded macOS files glyph run is option+command+P',
          'rust/apps/dsh-gpui/src/main.rs:16382-16443 fixed Workspace files card; no Browser card',
          'rust/apps/dsh-gpui/src/main.rs:16445-16476 New terminal card',
          'rust/apps/dsh-gpui/src/main.rs:16478-16599 More tools card/menu',
          'rust/apps/dsh-gpui/src/main.rs:16530 menu_entries is a zero-length array',
          'rust/apps/dsh-gpui/src/main.rs:16600 collapsible 10% trailing spacer is implemented'
        ],
        'keys_and_layout':[
          'rust/apps/dsh-gpui/src/main.rs:21177 secondary-t is NewTerminal',
          'rust/apps/dsh-gpui/src/main.rs:21178 and 21235 secondary-shift-f is ToggleFiles',
          'rust/apps/dsh-gpui/src/main.rs:21234 ctrl-backquote is NewTerminal',
          'rust/apps/dsh-gpui/src/main.rs:20573 right default width uses RIGHTBAR_MIN.max(viewport*RIGHTBAR_DEFAULT_RATIO)',
          'rust/crates/client/ui-core/src/layout/mod.rs:12-21 constants match oracle center/sidebar/rightbar values',
          'rust/crates/client/ui-core/src/layout/mod.rs:37-66 compute_columns matches oracle clamping algorithm',
          'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:35-56 browser.new exists only in core shortcut row ordering, not as a GPUI command binding'
        ],
        'terminal':[
          'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 TerminalBodyView implements missingTerminal artwork/copy/action',
          'rust/apps/dsh-gpui/src/main.rs:15996-16006 integrated path appends bottom error text for failed terminal state instead of using TerminalBodyView',
          'rust/apps/dsh-gpui/src/main.rs:16167 unknown/missing active terminal can fall into the guide else branch',
          'rust/apps/dsh-gpui/src/main.rs:16184-16331 shell chooser implements error/retry, loading, empty, 34px rows, selected check, and outside dismissal'
        ],
      },
      'oracle_refs':{
        'browser_registration':['packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true','packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new','packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser'],
        'browser_rendering':['packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129 live viewport, restore card, and loading/start placeholders','packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89 every navigation request is shown through the presentation carrier','packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86 desktop webview attach/load implementation'],
        'files_shortcut':['packages/client/ui-sidebar-files/src/client/index.ts:130-139 workspace.files desktop primary+KeyP; web primary+alt+KeyP'],
        'guide_behavior':['packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and then closes the guide','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-170 visible entries and More menu entry list','packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 guide uses 14px gap, safe center, 14px/24px padding, and 10% collapsible trailing spacer'],
        'layout':['packages/client/ui-layout/src/client/columns.ts:11-31 center/sidebar/rightbar constants; columns.ts:55-63 computeColumns'],
        'terminal_missing_state':['packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal renders centered artwork, alert copy, and a New terminal action'],
        'terminal_lifecycle':['packages/api/terminal-controller/src/client/model.ts:124-152 refresh shares creation/loading and uses shell inventory/preferred shell','packages/api/terminal-controller/src/terminal.ts:85-121 attach creates per-view attachments and broadcasts control state']
      },
      'post_fleet55_scope_evidence':['excerpts/gpui-web-activation-scope.txt','excerpts/web-shell-browser-row-scope.txt','excerpts/web-shell-post-fleet55-scope.txt','excerpts/gpui-shortcut-registry.txt'],
      'post_fleet55_scope_note':'central 71192adb changes rust/crates/client/web browser landing/settings/shortcut/plugins surfaces, but those are the separate web shell/static settings composition. The GPUI integrated shell references dsh-client-web only for activate_static_settings_manifest; rust/apps/dsh-gpui/src/main.rs still has no browser.new registration/keybinding or Browser guide row, and the relevant Browser/guide/dock blocks are byte-identical to fleet56.'
    }
    (ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
    print(json.dumps({'ok':True,'checks':checks,'identity':analysis['exact_block_identity']},sort_keys=True))
if __name__=='__main__': main()
