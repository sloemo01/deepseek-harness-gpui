#!/usr/bin/env python3
import json, sys
from pathlib import Path
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-db354115/lane-results/ui-edge-residual-inventory-db354')
ART=BASE/'ui-edge-residual-inventory-db354.json'
ROOTS={'oracle':Path('/Users/devin/repos/deepseek-harness'),'rust':Path('/Users/devin/dsh16-lane-ui-edge-residual-inventory-db354')}
data=json.loads(ART.read_text())
errors=[]
for item in data['inventory']:
    for section in ('oracle_refs','rust_refs'):
        for r in item.get(section,[]):
            root=ROOTS[r['root']]
            p=root/r['path']
            if not p.exists():
                errors.append(f"{item['id']} missing file {p}")
                continue
            lines=p.read_text(errors='replace').splitlines()
            a=max(1,int(r['line_start'])); b=min(len(lines),int(r['line_end']))
            if a>b:
                errors.append(f"{item['id']} bad range {r['path']}:{a}-{b} len={len(lines)}")
                continue
            text='\n'.join(lines[a-1:b])
            exps=r.get('expect_any',[])
            if isinstance(exps,str): exps=[exps]
            if exps and not any(e in text for e in exps):
                errors.append(f"{item['id']} expect missing {r['root']}:{r['path']}:{a}-{b} expect={exps!r}")
ids=[x['id'] for x in data['inventory']]
if len(ids)!=len(set(ids)): errors.append('duplicate ids')
order={'P0':0,'P1':1,'P2':2}
seq=[order[x['priority']] for x in data['inventory']]
if seq != sorted(seq): errors.append('inventory is not ordered P0/P1/P2')
print(json.dumps({'ok':not errors,'errors':errors,'items':len(ids),'counts':data['counts']},indent=2))
sys.exit(1 if errors else 0)
