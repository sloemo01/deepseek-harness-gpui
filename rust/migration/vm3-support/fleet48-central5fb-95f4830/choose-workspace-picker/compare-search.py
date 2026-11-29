import json,random,sys,subprocess,os,tempfile
random.seed(45)
# deterministic pool mixing camel humps, separators, compactness, and lengths
base=['alpha','beta','gamma','compact','transcript','plugin','manager','foo','bar','baz','release','workspace','script','copy','open']
titles=set()
for a in base:
  titles.add(a); titles.add(a.title())
for a in base[:8]:
  for b in base[8:]:
    titles.add(a+' '+b); titles.add(a+'-'+b); titles.add(a+b.title()); titles.add(a+'_'+b)
    titles.add(a+'xx'+b); titles.add(a+' x '+b)
titles=sorted(titles)[:180]
queries=[]
letters='abcfglmprstw'
for _ in range(160):
  q=''.join(random.choice(letters) for _ in range(random.choice([2,3])))
  queries.append(q)
queries += ['br','fb','cpt','plg','abc','fbb','amg','wsp','rel','plm']
queries=list(dict.fromkeys(queries))
# oracle input
case={'titles':titles,'queries':queries}
open('/tmp/search-cases.json','w').write(json.dumps(case))
# run oracle node/tsx
script='''import { TextSearchIndex } from '/Users/devin/repos/deepseek-harness/packages/util/text-search/src/index.ts'\nimport fs from 'node:fs'\nconst c=JSON.parse(fs.readFileSync('/tmp/search-cases.json','utf8'))\nconst idx=new TextSearchIndex(c.titles,(x:string)=>({fuzzy:[x],substring:[]}))\nconst out=Object.fromEntries(c.queries.map((q:string)=>[q,idx.search(q)]))\nconsole.log(JSON.stringify(out))\n'''
open('/tmp/eval-oracle-search.ts','w').write(script)
r=subprocess.run(['node','--import','tsx/esm','/tmp/eval-oracle-search.ts'],cwd='/Users/devin/repos/deepseek-harness',text=True,capture_output=True)
if r.returncode: print(r.stderr); sys.exit(1)
oracle=json.loads(r.stdout)
# rust exact-ish ascii implementation
def strip(s): return s
def fold(s): return s.lower()
def word_start(text,index):
    if index==0:return True
    ch=text[index]; prev=text[index-1]
    return (not prev.isalnum()) or (ch.isupper() and prev.islower())
def in_order(term,text):
    at=0
    for ch in term:
        p=text.find(ch,at)
        if p<0:return False
        at=p+1
    return True
def subsequence_score(term,name):
    ft=fold(term); stripped=strip(name); target=strip(name).lower()
    if not ft or not in_order(ft,target):return None
    first=ft[0];best=None
    for start,ch in enumerate(stripped):
        if ch.lower()!=first or not word_start(stripped,start):continue
        tail=stripped[start:]; positions=[]; at=0; ok=True
        for needle in ft:
            p=tail.find(needle,at)
            if p<0:ok=False;break
            positions.append(at+p);at+=p+1
        if not ok:continue
        span=positions[-1]+1-positions[0]
        density=len(ft)/max(span,1); brevity=len(ft)/max(len(tail),1)
        score=min(.72*density+.28*brevity,.99)
        best=score if best is None else max(best,score)
    return best
def rust_search(items,q):
    terms=[(strip(x),fold(x)) for x in q.split() if fold(x)]
    if not terms:return items[:]
    ranked=[]
    for index,item in enumerate(items):
        total=0; ok=True
        # prepared as in Rust: stripped discarded, folded passed to subsequence_score
        nf=strip(item).lower()
        for stripped,folded in terms:
            best=None
            if nf.startswith(folded):best=4
            elif folded in nf:best=3
            else:
                s=subsequence_score(stripped,nf)
                if s is not None:best=2+s
            if best is None:ok=False;break
            total+=best
        if ok:ranked.append((index,total))
    ranked.sort(key=lambda x:(-x[1],x[0]))
    return [items[i] for i,s in ranked]
membership=[]; ordering=[]
for q in queries:
    ro=oracle[q]; rr=rust_search(titles,q)
    if set(ro)!=set(rr): membership.append((q,[x for x in ro if x not in rr][:4],[x for x in rr if x not in ro][:4]))
    elif ro!=rr: ordering.append((q,ro[:8],rr[:8]))
print(json.dumps({'title_count':len(titles),'query_count':len(queries),'membership_mismatch_count':len(membership),'ordering_mismatch_count':len(ordering),'membership_examples':membership[:8],'ordering_examples':ordering[:8]},indent=2))
