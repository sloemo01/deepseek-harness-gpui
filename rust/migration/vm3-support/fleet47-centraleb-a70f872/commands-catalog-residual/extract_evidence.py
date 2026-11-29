#!/usr/bin/env python3
import json, subprocess, hashlib, difflib
from pathlib import Path
CAND='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
PREV='94dca89161d346718661593dcac0d0b06be36273'
RUST=Path('/Users/devin/repos/deepseek-harness-gpui')
TS=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/commands-catalog-residual')
def git(repo,*args): return subprocess.check_output(['git','-C',str(repo),*args],text=True)
def cf(commit,path): return git(RUST,'show',f'{commit}:rust/{path}')
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def numbered(path,text,centers,radius=7):
    lines=text.splitlines()
    out=[]
    for center in centers:
      a=max(1,center-radius); b=min(len(lines),center+radius)
      out.append(f'--- {path} lines {a}-{b} (center {center})')
      out.extend(f'{i}: {lines[i-1]}' for i in range(a,b+1))
    return '\n'.join(out)+'\n'
analysis=json.loads((ART/'static-analysis.json').read_text())
# Oracle excerpts: registration rows plus list/projection.
oreg=[]
for key,ref in analysis['oracle_references'].items():
    p=ref['file']; txt=(TS/p).read_text(); centers=sorted(set(ref['lines'].values()))
    oreg.append(numbered(p,txt,centers,8))
(ART/'oracle-source-excerpts.txt').write_text('\n'.join(oreg))
creg=[]
for key,ref in analysis['rust_references'].items():
    p=ref['file']
    assert p.startswith('rust/')
    txt=cf(CAND,p[len('rust/'):])
    centers=sorted(set(ref['lines'].values()))
    creg.append(numbered(p,txt,centers,8))
(ART/'candidate-source-excerpts.txt').write_text('\n'.join(creg))
paths=['apps/web/src/backend.rs','apps/web/src/command_handlers.rs','apps/dsh/src/desktop_remote.rs','crates/interaction/commands/src/units/u007c/runtime.rs','crates/interaction/commands/src/units/u007c/types.rs','crates/host/src/rpc.rs','apps/dsh-gpui/src/main.rs','apps/dsh-gpui/src/remote.rs']
comp={'candidate':CAND,'fleet45_candidate':PREV,'files':{},'all_relevant_backend_catalog_router_files_identical':True}
for p in paths:
    try:
      cur=cf(CAND,p); old=cf(PREV,p)
      same=cur==old
      comp['files']['rust/'+p]={'current_sha256':sha(cur),'fleet45_sha256':sha(old),'byte_identical_to_fleet45':same,'current_lines':len(cur.splitlines())}
    except subprocess.CalledProcessError as e:
      comp['files']['rust/'+p]={'error':str(e)}
      same=False
    if p!='apps/dsh-gpui/src/main.rs' and not same:
      comp['all_relevant_backend_catalog_router_files_identical']=False
# Compare gpui commands/list caller neighborhood independent of whole-file drift.
def snippet(txt):
    ls=txt.splitlines()
    idx=next(i for i,l in enumerate(ls) if '"commands/list"' in l)
    return '\n'.join(ls[max(0,idx-40):min(len(ls),idx+40)])
cur=cf(CAND,'apps/dsh-gpui/src/main.rs'); old=cf(PREV,'apps/dsh-gpui/src/main.rs')
cs,osn=snippet(cur),snippet(old)
comp['gpui_commands_list_80line_neighborhood']={'byte_identical_to_fleet45':cs==osn,'current_sha256':hashlib.sha256(cs.encode()).hexdigest(),'fleet45_sha256':hashlib.sha256(osn.encode()).hexdigest()}
(ART/'fleet45-relevant-blob-comparison.json').write_text(json.dumps(comp,indent=2)+'\n')
(ART/'gpui-commands-list-snippet-diff.txt').write_text('IDENTICAL\n' if cs==osn else '\n'.join(difflib.unified_diff(osn.splitlines(),cs.splitlines(),fromfile='fleet45',tofile='fleet47'))+'\n')
print(json.dumps({'wrote_excerpts':True,'all_backend_identical':comp['all_relevant_backend_catalog_router_files_identical'],'gpui_neighborhood_identical':cs==osn},indent=2))
