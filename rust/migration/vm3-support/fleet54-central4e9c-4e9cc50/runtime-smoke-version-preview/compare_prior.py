#!/usr/bin/env python3
"""Compare current capture hashes with the nearest prior fleet53 lane captures."""
import json,pathlib
ART=pathlib.Path(__file__).resolve().parent
PRIOR=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/runtime-smoke-version-preview/runtime-capture-analysis.json')
CUR=ART/'runtime-capture-analysis.json'
out={'prior':'fleet53-central6839-6839679','matches':{},'note':'Hash equality is corroborating evidence only; current-candidate screenshots/logs remain authoritative.'}
if CUR.exists() and PRIOR.exists():
 cur={x['file']:x for x in json.loads(CUR.read_text()).get('screenshots',[])}
 prior={x['file']:x for x in json.loads(PRIOR.read_text()).get('screenshots',[])}
 for name,a in sorted(cur.items()):
  b=prior.get(name)
  out['matches'][name]={'current_sha256':a.get('sha256'),'fleet53_sha256':b.get('sha256') if b else None,'byte_identical_to_fleet53':bool(b and a.get('sha256')==b.get('sha256'))}
(ART/'prior-capture-comparison.json').write_text(json.dumps(out,indent=2,sort_keys=True))
print(json.dumps(out,indent=2,sort_keys=True))
