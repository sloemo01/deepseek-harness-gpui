#!/usr/bin/env python3
"""Byte-compare lane-relevant TypeScript oracle files in exact candidate tree with oracle checkout."""
import subprocess,hashlib,json
from pathlib import Path
R='/Users/devin/repos/deepseek-harness-gpui'; O=Path('/Users/devin/repos/deepseek-harness')
C='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
paths=['packages/goal/goal/src/index.ts','packages/plan/plan-mode/src/index.ts','packages/interaction/commands/src/index.ts','packages/interaction/permission-presets/src/index.ts','packages/api/gateway/src/index.ts','packages/goal/command-goal/src/index.ts']
out={'candidate_commit':C,'oracle_commit':subprocess.check_output(['git','-C',str(O),'rev-parse','HEAD'],text=True).strip(),'comparisons':[]}
for p in paths:
 cb=subprocess.check_output(['git','-C',R,'show',f'{C}:{p}'])
 ob=(O/p).read_bytes()
 out['comparisons'].append({'path':p,'candidate_sha256':hashlib.sha256(cb).hexdigest(),'oracle_sha256':hashlib.sha256(ob).hexdigest(),'byte_equal':cb==ob,'candidate_bytes':len(cb),'oracle_bytes':len(ob)})
Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-goal-plan-permission-residual/src/typescript-oracle-equality.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps(out,indent=2))
