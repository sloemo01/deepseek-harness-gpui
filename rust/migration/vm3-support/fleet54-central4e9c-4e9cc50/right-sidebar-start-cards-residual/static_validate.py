#!/usr/bin/env python3
import subprocess,pathlib,json,hashlib,datetime,re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/right-sidebar-start-cards-residual')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
F53='6839679c8d6163bd9a392e397c242a1b385b661f'
F45='94dca89161d346718661593dcac0d0b06be36273'
PATH='rust/apps/dsh-gpui/src/main.rs'

def gitshow(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def lines_numbered(text,start,end):
    ls=text.splitlines()
    return ''.join(f'{i+1}: {ls[i]}\n' for i in range(start-1,min(end,len(ls))))
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_of(text,needle,start=0):
    idx=text.find(needle,start)
    if idx<0: return None
    return text[:idx].count('\n')+1
def extract_region(text,kind):
    if kind=='open_dock_page':
        a=text.index('    fn open_dock_page(')
        b=text.index('    fn open_files_page(',a)
    elif kind=='guide_composition':
        card=text.index('.id("guide-entry-files-workspace")')
        a=text.rfind('            let mut guide = div()',0,card)
        b=text.index('            body = body.child(guide);',card)+len('            body = body.child(guide);')
    elif kind=='post_more_tail':
        marker='            guide = guide.child(div().flex_shrink().h(relative(0.10)));'
        a=text.index(marker)
        b=text.index('            body = body.child(guide);',a)+len('            body = body.child(guide);')
    elif kind=='more_menu_empty_entries':
        marker='let menu_entries: [SidebarMenuEntry'
        a=text.rfind('\n',0,text.index(marker))+1
        # through menu_content call close enough for stable small region
        b=text.index('                more_card = more_card.child(gpui::deferred(',a)
    else: raise ValueError(kind)
    return text[a:b], text[:a].count('\n')+1

src=gitshow(CAND,PATH)
regions={}
for kind in ['open_dock_page','guide_composition','post_more_tail','more_menu_empty_entries']:
    regions[kind]={}
    for c in [CAND,F53,F45]:
        try:
            t=gitshow(c,PATH); region,start=extract_region(t,kind)
            regions[kind][c]={'start_line':start,'sha256':sha(region),'bytes':len(region.encode())}
        except Exception as e:
            regions[kind][c]={'error':str(e)}
    regions[kind]['candidate_equals_fleet53']=regions[kind].get(CAND,{}).get('sha256')==regions[kind].get(F53,{}).get('sha256')
    regions[kind]['candidate_equals_fleet45']=regions[kind].get(CAND,{}).get('sha256')==regions[kind].get(F45,{}).get('sha256')
# mechanical facts exact candidate
ids=[]
for m in re.finditer(r'\.id\("(guide-entry-files-workspace|terminal-guide-entry|guide-entry-more-tools|guide-entry-browser)"\)',src):
    ids.append({'id':m.group(1),'line':src[:m.start()].count('\n')+1})
facts={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ'),
 'candidate':CAND,
 'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'prior_fleet53_candidate':F53,
 'prior_fleet45_candidate':F45,
 'source_method':'git show exact immutable commits; no mutable checkout source used for candidate facts',
 'regions':regions,
 'fixed_card_ids_in_source_order':ids,
 'browser_card_id_present':'guide-entry-browser' in src,
 'browser_guide_copy_reference_in_guide_composition':'guide.description' in extract_region(src,'guide_composition')[0] and 'browser' in extract_region(src,'guide_composition')[0].lower(),
 'browser_locale_copy_exists':None,
 'hardcoded_files_shortcut':{'macos_vector_line':line_of(src,'vec!["⌥", "⌘", "P"]'),'non_macos_vector_line':line_of(src,'vec!["Ctrl", "Alt", "P"]'),'render_line':line_of(src,'render_shortcut_keys(&files_shortcut_keys')},
 'native_app_keybinding_lines':[line_of(src,'KeyBinding::new("secondary-shift-f", ToggleFiles, None)'), line_of(src,'KeyBinding::new("secondary-shift-f", ToggleFiles, None)',src.find('KeyBinding::new("secondary-shift-f", ToggleFiles, None)')+1)],
 'guide_centering':{'plain_justify_center_line':line_of(src,'.justify_center()',src.find('let mut guide = div()')),'oracle_requires_safe_center':True},
 'open_dock_page':{'function_line':line_of(src,'fn open_dock_page('),'existing_return_line':line_of(src,'return key;',src.find('fn open_dock_page(')),'guide_close_line':line_of(src,'self.terminal_sidebar.close(&guide_key);')},
 'more_menu':{'empty_entries_line':line_of(src,'let menu_entries: [SidebarMenuEntry'),'entries_literal':'[SidebarMenuEntry<\'_>; 0] = []' in src},
 'workspace_files_shortcut_truth':{'rust_defaults_file':'rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs','oracle_desktop_macos':'KeyP + primary (⌘P)'},
}
# browser locale exact source
loc=gitshow(CAND,'rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs')
facts['browser_locale_copy_exists']='("guide.title", "Browser")' in loc and '("guide.description", "Browse web pages")' in loc
facts['browser_locale_lines']=[line_of(loc,'("guide.title", "Browser")'),line_of(loc,'("guide.description", "Browse web pages")')]
# files shortcut defaults exact lines
plug=gitshow(CAND,'rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs')
facts['workspace_files_shortcut_defaults_lines']=[line_of(plug,'pub fn workspace_files_shortcut_defaults'),line_of(plug,'code: "KeyP"')]
# write artifacts
(ART/'static-analysis.json').write_text(json.dumps({'static_proof':facts},indent=2,sort_keys=True))
(ART/'candidate-numbered-excerpts.txt').write_text(
 '--- open_dock_page exact candidate ---\n'+lines_numbered(src,13935,13982)+
 '\n--- guide composition exact candidate (start through files/terminal/more) ---\n'+lines_numbered(src,16212,16645)+
 '\n--- keybindings exact candidate ---\n'+lines_numbered(src,21215,21286))
(ART/'candidate-browser-locale.txt').write_text(lines_numbered(loc,42,52))
(ART/'candidate-files-shortcut-defaults.txt').write_text(lines_numbered(plug,40,84))
# oracle excerpts from current oracle commit working tree (verified same commit in result)
def oread(p): return pathlib.Path(ORACLE,p).read_text()
oracle_parts=[]
for p,ranges in {
 'packages/client/ui-sidebar-right/src/client/tab-registry.ts':[(405,413)],
 'packages/client/ui-sidebar-files/src/client/definition.tsx':[(28,39)],
 'packages/client/ui-sidebar-terminal/src/client/index.ts':[(70,76)],
 'packages/client/ui-sidebar-browser/src/client/definition.tsx':[(18,28)],
 'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx':[(128,176)],
 'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css':[(4,84),(120,130)],
 'packages/client/ui-sidebar-files/src/client/index.ts':[(130,140)],
 'packages/client/ui-sidebar-files/src/client/locales.ts':[(83,87)],
 'packages/client/ui-sidebar-browser/src/client/locales.ts':[(35,40)],
}.items():
 t=oread(p)
 for a,b in ranges: oracle_parts.append(f'--- {p}:{a}-{b} ---\n'+lines_numbered(t,a,b))
(ART/'oracle-numbered-excerpts.txt').write_text('\n'.join(oracle_parts))
# compare exact guide compositions textual diff
import difflib
try:
 a=extract_region(gitshow(F45,PATH),'guide_composition')[0].splitlines(True)
 b=extract_region(src,'guide_composition')[0].splitlines(True)
 (ART/'guide-fleet45-diff.txt').write_text(''.join(difflib.unified_diff(a,b,fromfile=F45,tofile=CAND,n=4)))
except Exception as e: (ART/'guide-fleet45-diff.txt').write_text('diff failed: '+str(e))
print(json.dumps({'status':'ok','cards':ids,'browser':facts['browser_card_id_present'],'generated':facts['generated_at']}))
