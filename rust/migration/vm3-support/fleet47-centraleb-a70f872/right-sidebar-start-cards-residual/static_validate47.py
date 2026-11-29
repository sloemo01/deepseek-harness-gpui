#!/usr/bin/env python3
import subprocess, pathlib, json, hashlib, re, time, os
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
OLD='94dca89161d346718661593dcac0d0b06be36273'
NEW='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
CENTRAL='eb495ec3979117df7d370d80f43a2c73436b5b92'
PATH='rust/apps/dsh-gpui/src/main.rs'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/right-sidebar-start-cards-residual')
def show(commit,path=PATH,repo=REPO):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
def lines(text): return text.splitlines()
def find(ls, needle, start=1):
    for i,l in enumerate(ls,1):
        if i>=start and needle in l: return i
    return -1
def slice_lines(ls,a,b): return '\n'.join(ls[a-1:b])+'\n'
def digest(s): return hashlib.sha256(s.encode()).hexdigest()
def region_guide(ls):
    a=find(ls,'let mut guide = div()')
    b=find(ls,'body = body.child(guide);',a)
    return a,b,slice_lines(ls,a,b)
def region_open(ls):
    a=find(ls,'fn open_dock_page(&mut self')
    b=find(ls,'fn open_files_page(&mut self)',a)-1
    return a,b,slice_lines(ls,a,b)
def region_more_tail(ls):
    a=find(ls,'guide = guide.child(more_card);')
    b=find(ls,'body = body.child(guide);',a)
    return a,b,slice_lines(ls,a,b)
old=show(OLD); new=show(NEW); ol=lines(old); nl=lines(new)
regions={}
for name,fn in [('guide_composition',region_guide),('open_dock_page',region_open),('post_more_tail',region_more_tail)]:
    oa,ob,osx=fn(ol); na,nb,nsx=fn(nl)
    regions[name]={
        'fleet45_lines':[oa,ob], 'candidate_lines':[na,nb],
        'fleet45_sha256':digest(osx), 'candidate_sha256':digest(nsx),
        'byte_identical_to_fleet45': osx==nsx,
    }
needles=[
 '.justify_center()','.id("terminal-guide-scroll")','vec!["⌥", "⌘", "P"]','vec!["Ctrl", "Alt", "P"]',
 '.id("guide-entry-files-workspace")','.id("terminal-guide-entry")','.id("guide-entry-more-tools")',
 '.id("guide-entry-browser")','GUIDE_BROWSER_ARTWORK_SVG','this.open_files_page();','this.open_browser_page();',
 'self.select_terminal_tab(&key);','return key;','let menu_entries: [SidebarMenuEntry'
]
proof={n:[i for i,l in enumerate(nl,1) if n in l][:30] for n in needles}
# extract concise numbered excerpts around relevant areas
ranges=[(16452,16475,'guide-container'),(16662,16735,'files-card'),(16736,16770,'terminal-card'),(16771,16820,'more-card-start'),(16821,16882,'more-menu-and-tail'),(14178,14213,'open-dock-page'),(15868,15880,'browser-artwork-tab-icon-use'),(2310,2315,'browser-artwork-constant')]
out=[]
for a,b,label in ranges:
    out.append(f'--- {label} exact candidate {NEW} {PATH}:{a}-{b} ---')
    for i in range(a,b+1): out.append(f'{i}: {nl[i-1]}')
(ART/'candidate-numbered-excerpts.txt').write_text('\n'.join(out)+'\n')
# oracle excerpts with line numbers from live oracle checkout (immutable commit recorded)
oracle_files=[
 'packages/client/ui-sidebar-right/src/client/tab-registry.ts',
 'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',
 'packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',
 'packages/client/ui-sidebar-files/src/client/definition.tsx',
 'packages/client/ui-sidebar-files/src/client/index.ts',
 'packages/client/ui-sidebar-files/src/client/locales.ts',
 'packages/client/ui-sidebar-terminal/src/client/index.ts',
 'packages/client/ui-sidebar-terminal/src/client/locales.ts',
 'packages/client/ui-sidebar-browser/src/client/definition.tsx',
 'packages/client/ui-sidebar-browser/src/client/locales.ts',
]
oracle_ex=[]
for f in oracle_files:
    p=pathlib.Path(ORACLE)/f
    ls=p.read_text().splitlines()
    if f.endswith('tab-registry.ts'): spans=[(407,412)]
    elif f.endswith('GuideBody.tsx'): spans=[(129,178)]
    elif f.endswith('GuideBody.module.css'): spans=[(1,105)]
    elif f.endswith('ui-sidebar-files/src/client/definition.tsx'): spans=[(25,40)]
    elif f.endswith('ui-sidebar-files/src/client/index.ts'): spans=[(130,139)]
    elif f.endswith('ui-sidebar-files/src/client/locales.ts'): spans=[(83,87)]
    elif f.endswith('ui-sidebar-terminal/src/client/index.ts'): spans=[(72,75)]
    elif f.endswith('ui-sidebar-terminal/src/client/locales.ts'): spans=[(34,38)]
    elif f.endswith('ui-sidebar-browser/src/client/definition.tsx'): spans=[(18,26)]
    elif f.endswith('ui-sidebar-browser/src/client/locales.ts'): spans=[(35,40)]
    for a,b in spans:
        oracle_ex.append(f'--- oracle {f}:{a}-{b} ---')
        oracle_ex += [f'{i}: {ls[i-1]}' for i in range(a,b+1)]
(ART/'oracle-excerpts.txt').write_text('\n'.join(oracle_ex)+'\n')
# browser locale availability in candidate
try:
    bloc=show(NEW,'rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs').splitlines()
    bloc_lines=[i for i,l in enumerate(bloc,1) if 'guide.title' in l or 'guide.description' in l]
except subprocess.CalledProcessError:
    bloc_lines=[]
# exact ordering inference: code appends files, terminal, more and has no browser append.
card_line_positions={
 'files': proof['.id("guide-entry-files-workspace")'][0] if proof['.id("guide-entry-files-workspace")'] else None,
 'terminal': proof['.id("terminal-guide-entry")'][0] if proof['.id("terminal-guide-entry")'] else None,
 'more_tools': proof['.id("guide-entry-more-tools")'][0] if proof['.id("guide-entry-more-tools")'] else None,
 'browser': proof['.id("guide-entry-browser")'][0] if proof['.id("guide-entry-browser")'] else None,
}
analysis={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'candidate_commit':NEW,'central_commit':CENTRAL,'prior_fleet45_candidate':OLD,
 'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'path':PATH,
 'regions':regions,
 'proof_lines':proof,
 'card_line_positions':card_line_positions,
 'candidate_card_order_static':['Workspace files','New terminal','More tools'],
 'oracle_card_order_static':['Workspace files','New terminal','Browser','More tools'],
 'browser_guide_card_present': bool(proof['.id("guide-entry-browser")']),
 'browser_copy_available_but_not_rendered': bloc_lines,
 'browser_artwork_lines': proof['GUIDE_BROWSER_ARTWORK_SVG'],
 'browser_artwork_use_is_tab_icon_not_guide': 15876 in proof['GUIDE_BROWSER_ARTWORK_SVG'],
 'open_browser_references':[i for i,l in enumerate(nl,1) if 'open_browser_page' in l][:20],
 'hardcoded_files_shortcut': {
   'macos_line': proof['vec!["⌥", "⌘", "P"]'][0] if proof['vec!["⌥", "⌘", "P"]'] else None,
   'non_macos_line': proof['vec!["Ctrl", "Alt", "P"]'][0] if proof['vec!["Ctrl", "Alt", "P"]'] else None,
   'oracle_desktop_macos_default':'primary KeyP (⌘P), packages/client/ui-sidebar-files/src/client/index.ts:133-138'
 },
 'geometry_static_rows':{
   'container': {'gap_px':14,'padding':'14px vertical / 24px horizontal','scroll':'overflow_y_scroll','centering':'plain justify_center (oracle safe center)'},
   'hero': {'size_px':56,'margin_bottom_px':16},
   'cards': {'width_px':380,'max_width':'full','min_height_px':56,'padding':'14px vertical / 20px horizontal','gap_px':14,'border_px':0.5,'icon_box_px':26},
   'trailing_lift':'10% collapsible relative height',
 },
 'more_menu_entries_empty_literal': bool(proof['let menu_entries: [SidebarMenuEntry']),
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False))
print(json.dumps(analysis,indent=2,ensure_ascii=False))
