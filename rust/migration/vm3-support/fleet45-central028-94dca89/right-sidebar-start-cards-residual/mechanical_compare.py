#!/usr/bin/env python3
import subprocess,pathlib,json,time
RG='/Users/devin/repos/deepseek-harness-gpui'; TS='/Users/devin/repos/deepseek-harness'
COMMIT='94dca89161d346718661593dcac0d0b06be36273'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/right-sidebar-start-cards-residual')
def gitshow(repo,commit,path): return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
rust=gitshow(RG,COMMIT,'rust/apps/dsh-gpui/src/main.rs')
oracle_commit=subprocess.check_output(['git','-C',TS,'rev-parse','HEAD'],text=True).strip()
files={
 'GuideBody.tsx':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',
 'GuideBody.module.css':'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',
 'files-definition.tsx':'packages/client/ui-sidebar-files/src/client/definition.tsx',
 'terminal-index.ts':'packages/client/ui-sidebar-terminal/src/client/index.ts',
 'browser-definition.tsx':'packages/client/ui-sidebar-browser/src/client/definition.tsx',
 'files-index.ts':'packages/client/ui-sidebar-files/src/client/index.ts',
 'tab-registry.ts':'packages/client/ui-sidebar-right/src/client/tab-registry.ts',
}
oracle={k:gitshow(TS,oracle_commit,p) for k,p in files.items()}
def all_lines(text,needle): return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def first_line(text,needle):
    xs=all_lines(text,needle); return xs[0] if xs else None
def span(text,startneedle,endneedle):
    ls=text.splitlines(); a=first_line(text,startneedle); b=first_line(text,endneedle)
    return (a,b,'\n'.join(ls[a-1:b]) if a and b else '')
ga,gb,guide=span(rust,'let mut guide = div()','body = body.child(guide);')
oa,ob,openfn=span(rust,'fn open_dock_page(&mut self','fn open_files_page(&mut self)')
def ref(text,needle,base=0):
    xs=all_lines(text,needle)
    return {'needle':needle,'present':bool(xs),'line':(base+xs[0]-1 if xs and base else (xs[0] if xs else None)),'all_lines':[base+x-1 if base else x for x in xs[:8]]}
def oref(file,needle): return {'file':file,**ref(oracle[file],needle)}
def gref(needle): return {'file':'rust/apps/dsh-gpui/src/main.rs guide region',**ref(guide,needle,ga)}
def rref(needle): return {'file':'rust/apps/dsh-gpui/src/main.rs',**ref(rust,needle)}
def oref2(needle): return {'file':'rust/apps/dsh-gpui/src/main.rs open_dock_page region',**ref(openfn,needle,oa)}
checks=[
 {'id':'guide-order-shape','status':'fail','oracle':[oref('files-definition.tsx','order: 10'),oref('terminal-index.tsx' if False else 'terminal-index.ts','order: 20'),oref('browser-definition.tsx','order: 30'),oref('tab-registry.ts','.flatMap(definition => (definition.guide ?? [])'),oref('GuideBody.tsx','{hasEntryActions && (')],'candidate':[gref('.id("guide-entry-files-workspace")'),gref('.id("terminal-guide-entry")'),gref('.id("guide-entry-more-tools")'),gref('.id("guide-entry-browser")')],'notes':'oracle sorted entries are files/terminal/browser then More; candidate has files/terminal/More and no browser guide-entry id'},
 {'id':'card-geometry','status':'pass','oracle':[oref('GuideBody.module.css','width: 380px'),oref('GuideBody.module.css','max-width: 100%'),oref('GuideBody.module.css','min-height: 56px'),oref('GuideBody.module.css','padding: 14px 20px'),oref('GuideBody.module.css','gap: 14px'),oref('GuideBody.module.css','border: 0.5px solid'),oref('GuideBody.module.css','width: 26px'),oref('GuideBody.module.css','height: 26px')],'candidate':[gref('.w(px(380.0))'),gref('.max_w_full()'),gref('.min_h(px(56.0))'),gref('.px(px(20.0))'),gref('.py(px(14.0))'),gref('.gap(px(14.0))'),gref('.border(px(0.5))'),gref('.w(px(26.0))'),gref('.h(px(26.0))')],'notes':'same numeric geometry for cards/icons/spacing/padding'},
 {'id':'hero-column-tail-geometry','status':'pass','oracle':[oref('GuideBody.module.css','margin-bottom: 16px'),oref('GuideBody.module.css','padding: 14px 24px'),oref('GuideBody.module.css','overflow-y: auto'),oref('GuideBody.module.css','flex: 0 1 10%')],'candidate':[gref('.w(px(56.0))'),gref('.h(px(56.0))'),gref('.mb(px(16.0))'),gref('.px(px(24.0))'),gref('.py(px(14.0))'),gref('.overflow_y_scroll()'),gref('.h(relative(0.10))')],'notes':'same hero/column/trailing-lift numeric geometry'},
 {'id':'overflow-centering','status':'fail','oracle':[oref('GuideBody.module.css','justify-content: safe center')],'candidate':[gref('.justify_center()')],'notes':'oracle uses safe centering; candidate uses plain GPUI justify_center'},
 {'id':'files-shortcut','status':'fail','oracle':[oref('files-index.ts',"'desktop:macos': { code: 'KeyP', modifiers: ['primary'] }"),oref('GuideBody.tsx','shortcuts.find(shortcut => shortcut.id === entry.commandId)')],'candidate':[gref('vec!["⌥", "⌘", "P"]'),gref('render_shortcut_keys(&files_shortcut_keys, false, cx)'),rref('KeyBinding::new("secondary-shift-f", ToggleFiles, None)')],'notes':'candidate hardcodes web modified chord and does not consult live catalog'},
 {'id':'open-close-behavior','status':'fail','oracle':[oref('GuideBody.tsx','tab.actions.openTab(kind, { replaceTab: true })'),oref('GuideBody.tsx','tab.actions.close()')],'candidate':[oref2('if let Some(key) = existing {'),oref2('self.select_terminal_tab(&key);'),oref2('return key;')],'notes':'candidate early return cannot close source guide'}]
result={'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'oracle_commit':oracle_commit,'candidate_commit':COMMIT,'candidate_guide_span':[ga,gb],'candidate_open_dock_page_span':[oa,ob],'checks':checks,'browser_entry_tokens':{'oracle_browser_order30':first_line(oracle['browser-definition.tsx'],'order: 30'),'candidate_guide_entry_browser_line':first_line(rust,'guide-entry-browser'),'candidate_open_browser_page_lines':all_lines(rust,'open_browser_page')}}
(ART/'mechanical-comparison.json').write_text(json.dumps(result,indent=2,ensure_ascii=False))
print(json.dumps(result,indent=2,ensure_ascii=False))
