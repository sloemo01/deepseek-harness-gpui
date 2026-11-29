#!/usr/bin/env python3
import json, subprocess, hashlib, difflib
from pathlib import Path
R=Path('/Users/devin/repos/deepseek-harness-gpui')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-catalog-residual')
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
paths=[
'rust/apps/web/src/backend.rs',
'rust/apps/dsh/src/desktop.rs',
'rust/apps/dsh/src/desktop_remote.rs',
'rust/apps/dsh-gpui/src/main.rs',
'rust/crates/interaction/commands/src/units/u007c/runtime.rs',
'rust/crates/interaction/commands/src/units/u007c/types.rs',
'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',
'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
'rust/crates/boot/app-boot/src/units/u093a/presets.rs',
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
'rust/crates/boot/app-boot/src/units/u093a/agent_plane_bridge.rs',
'rust/crates/cordis/src/js_bridge/node_worker.rs',
'rust/crates/host/src/rpc.rs',
'rust/crates/bundle/base/oracle/cordis.patch.yml',
'rust/crates/bundle/web-app/oracle/cordis.patch.yml',
'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',
]
def blob(commit,path):
 try:return subprocess.check_output(['git','-C',str(R),'show',f'{commit}:{path}'])
 except subprocess.CalledProcessError:return None
rows=[]
for p in paths:
 a,b=blob(OLD,p),blob(NEW,p)
 rows.append({'path':p,'fleet58_present':a is not None,'candidate_present':b is not None,'fleet58_sha256':hashlib.sha256(a).hexdigest() if a is not None else None,'candidate_sha256':hashlib.sha256(b).hexdigest() if b is not None else None,'byte_identical_to_fleet58':a is not None and a==b,'fleet58_bytes':len(a) if a is not None else None,'candidate_bytes':len(b) if b is not None else None})
(OUT/'fleet58-to-fleet60-relevant-file-comparison.json').write_text(json.dumps({'old_commit':OLD,'candidate_commit':NEW,'rows':rows},indent=2)+'\n')
# Unified diff limited to relevant files, as machine evidence of whether changes touch command seams.
diff=subprocess.check_output(['git','-C',str(R),'diff','--unified=5',OLD,NEW,'--']+paths,text=True,errors='replace')
(OUT/'fleet58-to-fleet60-relevant.diff').write_text(diff)
print(json.dumps({'rows':len(rows),'unchanged':sum(r['byte_identical_to_fleet58'] for r in rows),'changed':sum(not r['byte_identical_to_fleet58'] for r in rows),'diff_bytes':len(diff.encode())},indent=2))
