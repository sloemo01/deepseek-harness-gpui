#!/usr/bin/env python3
import hashlib,json
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/choose-workspace-picker')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/choose-workspace-picker')
def sha(p):
 try:return hashlib.sha256(p.read_bytes()).hexdigest()
 except FileNotFoundError:return None
out=[]
for p in sorted(ART.glob('*.png')):
 b=BASE/p.name
 out.append({'file':p.name,'candidate_sha256':sha(p),'fleet58_sha256':sha(b),'identical_to_fleet58':sha(p)==sha(b) if sha(b) else None,'candidate_bytes':p.stat().st_size,'fleet58_bytes':b.stat().st_size if b.exists() else None})
(ART/'fleet58-visual-hash-comparison.json').write_text(json.dumps({'note':'Baseline comparison is supporting evidence only; exact candidate source and fresh runtime are authoritative.','rows':out},indent=2,sort_keys=True))
print(json.dumps({'compared':len(out),'identical':sum(1 for x in out if x['identical_to_fleet58'] is True)}))
