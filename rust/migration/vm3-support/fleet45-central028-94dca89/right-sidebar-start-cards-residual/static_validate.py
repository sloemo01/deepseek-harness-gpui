#!/usr/bin/env python3
import subprocess, pathlib, json, hashlib, re, time
REPO='/Users/devin/repos/deepseek-harness-gpui'
OLD='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
NEW='94dca89161d346718661593dcac0d0b06be36273'
PATH='rust/apps/dsh-gpui/src/main.rs'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/right-sidebar-start-cards-residual')
def show(commit):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{PATH}'],text=True)
def lines(text): return text.splitlines()
def find(lines, needle):
    for i,l in enumerate(lines,1):
        if needle in l: return i
    return -1
def slice_lines(ls,a,b): return '\n'.join(ls[a-1:b])+'\n'
def digest(s): return hashlib.sha256(s.encode()).hexdigest()
def region_guide(ls):
    a=find(ls,'let mut guide = div()')
    b=find(ls,'body = body.child(guide);')
    return a,b,slice_lines(ls,a,b)
def region_open(ls):
    a=find(ls,'fn open_dock_page(&mut self')
    b=find(ls,'fn open_files_page(&mut self)')-1
    return a,b,slice_lines(ls,a,b)
def region_more_tail(ls):
    a=find(ls,'guide = guide.child(more_card);')
    b=a+8
    return a,b,slice_lines(ls,a,b)
old=show(OLD); new=show(NEW); ol=lines(old); nl=lines(new)
regions={}
for name,fn in [('guide_composition',region_guide),('open_dock_page',region_open),('post_more_tail',region_more_tail)]:
    oa,ob,os=fn(ol); na,nb,ns=fn(nl)
    regions[name]={
        'fleet44_lines':[oa,ob], 'candidate_lines':[na,nb],
        'fleet44_sha256':digest(os), 'candidate_sha256':digest(ns),
        'byte_identical': os==ns,
    }
# Exact proof points in candidate.
needles=[
 '.justify_center()','.id("terminal-guide-scroll")','vec!["⌥", "⌘", "P"]','vec!["Ctrl", "Alt", "P"]',
 '.id("guide-entry-files-workspace")','.id("terminal-guide-entry")','.id("guide-entry-more-tools")',
 'this.open_files_page();','this.open_browser_page();','self.select_terminal_tab(&key);','return key;',
 'GUIDE_BROWSER_ARTWORK_SVG','browser:'
]
proof={n:[i for i,l in enumerate(nl,1) if n in l][:20] for n in needles}
analysis={
 'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),
 'candidate_commit':NEW,'prior_fleet44_candidate':OLD,'path':PATH,
 'regions':regions,
 'proof_lines':proof,
 'browser_guide_card_present': any('guide-entry-browser' in l for l in nl),
 'open_browser_references':[i for i,l in enumerate(nl,1) if 'open_browser_page' in l][:20],
 'guide_entry_ids':sorted(set(re.findall(r'\.id\("([^"]*guide[^"]*)"\)',new))),
 'diff_insertions_main_rs': subprocess.check_output(['git','-C',REPO,'diff','--shortstat',OLD,NEW,'--',PATH],text=True).strip(),
}
# Search catalog-ish ordering evidence: numeric orders absent from rust hardcoded cards.
analysis['rust_numeric_order_tokens']=[{'line':i,'text':l.strip()} for i,l in enumerate(nl,1) if 'order: 30' in l or 'order: 20' in l or 'order: 10' in l][:20]
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,ensure_ascii=False))
print(json.dumps(analysis,indent=2,ensure_ascii=False))
