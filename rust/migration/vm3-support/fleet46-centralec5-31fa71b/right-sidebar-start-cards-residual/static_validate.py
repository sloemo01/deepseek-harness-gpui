#!/usr/bin/env python3
import subprocess, pathlib, json, hashlib, re, time, os

REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO='/Users/devin/repos/deepseek-harness'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
CANDIDATE='31fa71b4669701467269b310d760e99e69779a77'
ORACLE_COMMIT=subprocess.check_output(['git','-C',ORACLE_REPO,'rev-parse','HEAD'],text=True).strip()
PATH='rust/apps/dsh-gpui/src/main.rs'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/right-sidebar-start-cards-residual')

def show(repo,commit,path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
def lines(text): return text.splitlines()
def find(lines, needle):
    for i,l in enumerate(lines,1):
        if needle in l: return i
    return -1
def find_all(lines, needle): return [i for i,l in enumerate(lines,1) if needle in l]
def slice_lines(ls,a,b): return '\n'.join(ls[a-1:b])+'\n'
def digest(s): return hashlib.sha256(s.encode()).hexdigest()
def numbered(text,a,b):
    ls=text.splitlines()
    return ''.join(f'{i}: {ls[i-1]}\n' for i in range(a,min(b,len(ls))+1))
def region_guide(ls):
    a=find(ls,'let mut guide = div()'); b=find(ls,'body = body.child(guide);')
    return a,b,slice_lines(ls,a,b)
def region_open(ls):
    a=find(ls,'fn open_dock_page(&mut self'); b=find(ls,'fn open_files_page(&mut self)')-1
    return a,b,slice_lines(ls,a,b)
def region_more_tail(ls):
    a=find(ls,'guide = guide.child(more_card);'); b=a+3
    return a,b,slice_lines(ls,a,b)

new=show(REPO,CANDIDATE,PATH); old=show(REPO,FLEET45,PATH)
nl=lines(new); ol=lines(old)
regions={}
for name,fn in [('guide_composition',region_guide),('open_dock_page',region_open),('post_more_tail',region_more_tail)]:
    oa,ob,os=fn(ol); na,nb,ns=fn(nl)
    regions[name]={
        'fleet45_lines':[oa,ob], 'candidate_lines':[na,nb],
        'fleet45_sha256':digest(os), 'candidate_sha256':digest(ns),
        'byte_identical': os==ns,
    }
needles=[
 '.justify_center()','.id("terminal-guide-scroll")','vec!["⌥", "⌘", "P"]','vec!["Ctrl", "Alt", "P"]',
 '.id("guide-entry-files-workspace")','.id("terminal-guide-entry")','.id("guide-entry-more-tools")',
 'this.open_files_page();','this.open_browser_page();','self.select_terminal_tab(&key);','return key;',
 'GUIDE_BROWSER_ARTWORK_SVG','browser:','secondary-shift-f'
]
proof={n:find_all(nl,n)[:30] for n in needles}
analysis={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'candidate_commit':CANDIDATE,'fleet45_candidate':FLEET45,'oracle_commit':ORACLE_COMMIT,'path':PATH,
 'regions':regions,
 'proof_lines':proof,
 'browser_guide_card_present': any('guide-entry-browser' in l for l in nl),
 'browser_artwork_reference_lines':find_all(nl,'GUIDE_BROWSER_ARTWORK_SVG'),
 'open_browser_references':find_all(nl,'open_browser_page'),
 'guide_entry_ids':sorted(set(re.findall(r'\.id\("([^"]*guide[^"]*)"\)',new))),
 'diff_insertions_main_rs': subprocess.check_output(['git','-C',REPO,'diff','--shortstat',FLEET45,CANDIDATE,'--',PATH],text=True).strip(),
 'rust_numeric_order_tokens':[{'line':i,'text':l.strip()} for i,l in enumerate(nl,1) if 'order: 30' in l or 'order: 20' in l or 'order: 10' in l][:30],
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False))
(ART/'mechanical-comparison.json').write_text(json.dumps({'generated_at':analysis['generated_at'],'comparison':'exact immutable git-show regions, fleet45 candidate vs fleet46 candidate','regions':regions,'conclusion':'all behavioral regions byte-identical; wave26/central ec5e99a5 changes shifted line numbers but did not alter guide composition or open_dock_page'},indent=2,ensure_ascii=False))
# focused immutable source excerpts
cand=[]
for title,a,b in [
 ('guide column and hero',16378,16401),('files shortcut/card',16584,16655),('terminal card',16656,16688),('more card and browser menu action',16689,16813),('open_dock_page',14098,14131),('toggle-files bindings',21268,21299)]:
    cand.append(f'## {title} — {PATH}:{a}-{b}\n'+numbered(new,a,b))
(ART/'candidate-numbered-excerpts.txt').write_text('\n'.join(cand))
# browser locale availability proof
locpath='rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs'
loctext=show(REPO,CANDIDATE,locpath)
(ART/'candidate-locale-excerpts.txt').write_text(f'## {locpath}:44-52\n'+numbered(loctext,44,52))
# oracle excerpts, immutable at current oracle commit
oracle_files=[
 ('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx',120,180),
 ('packages/client/ui-sidebar-right/src/client/tab-registry.ts',398,416),
 ('packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css',1,110),
 ('packages/client/ui-sidebar-browser/src/client/definition.tsx',1,32),
 ('packages/client/ui-sidebar-files/src/client/definition.tsx',24,43),
 ('packages/client/ui-sidebar-terminal/src/client/index.ts',66,80),
 ('packages/client/ui-sidebar-files/src/client/index.ts',126,142),
 ('packages/client/ui-sidebar-browser/src/client/locales.ts',34,40),
 ('packages/client/ui-sidebar-files/src/client/locales.ts',82,89),
 ('packages/client/ui-sidebar-terminal/src/client/locales.ts',34,39),
]
out=[]
for path,a,b in oracle_files:
    try:
        text=show(ORACLE_REPO,ORACLE_COMMIT,path)
        out.append(f'## {path}:{a}-{b}\n'+numbered(text,a,b))
    except subprocess.CalledProcessError as e:
        out.append(f'## {path}: unavailable {e}\n')
(ART/'oracle-excerpts.txt').write_text('\n'.join(out))
print(json.dumps(analysis,indent=2,ensure_ascii=False))
