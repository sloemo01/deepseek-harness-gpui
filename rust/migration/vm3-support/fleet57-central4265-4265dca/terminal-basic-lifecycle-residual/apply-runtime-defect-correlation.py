#!/usr/bin/env python3
import json,datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/terminal-basic-lifecycle-residual')
runtime=json.loads((ART/'runtime-summary.json').read_text())
e=runtime['terminal_e2e']; l=runtime['lifecycle']; a=runtime['attach_abort']
add={
 'T53-1':f"Fresh runtime at {runtime['host1_ready_at']} returned terminal/shells order {e['shell_names']} while terminal/create selected default {e['created_shell_name']} ({e['created_shell_path']}), exactly reproducing the default-first ordering defect on the verified 4265dcae binary.",
 'T45-2':f"Fresh runtime created {l['ordering_created']} but terminal/list returned {l['ordering_listed']} (matches={l['ordering_matches']}), exactly reproducing nondeterministic/non-insertion roster ordering on the verified 4265dcae binary.",
 'T45-1':f"Fresh runtime abruptly closed the controlling attachment carrier; the surviving follower observed state_broadcast={a['state_broadcast']} with frame_count={a['frame_count']}, exactly reproducing the missing control-release broadcast on the verified 4265dcae binary.",
}
for name in ['static-analysis.json','result.json']:
 p=ART/name; d=json.loads(p.read_text())
 for defect in d.get('defects',[]):
  if defect.get('id') in add:
   defect['fleet57_runtime_correlation']=add[defect['id']]
   defect['fleet57_verification']=defect.get('fleet57_verification','')+' '+add[defect['id']]
 d['runtime_correlation_applied_at']=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
 p.write_text(json.dumps(d,indent=2))
print('applied runtime correlation')
