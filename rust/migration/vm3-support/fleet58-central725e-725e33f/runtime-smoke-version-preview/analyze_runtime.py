#!/usr/bin/env python3
"""Post-process this lane's runtime-actions/runtime-summary into capture comparisons."""
import json, pathlib
from collections import defaultdict
ART=pathlib.Path(__file__).resolve().parent
actions=[]
p=ART/'logs/runtime-actions.jsonl'
if p.exists():
    for line in p.read_text().splitlines():
        try: actions.append(json.loads(line))
        except json.JSONDecodeError: pass
shots=[a for a in actions if a.get('action')=='screenshot']
byhash=defaultdict(list)
for s in shots: byhash[s.get('sha256')].append(s.get('file'))
summary=json.loads((ART/'runtime-summary.json').read_text()) if (ART/'runtime-summary.json').exists() else {}
out={
 'screenshot_count':len(shots),
 'screenshots':[{k:s.get(k) for k in ['file','utc','sha256','bytes','mode']} for s in shots],
 'identical_capture_groups':[v for v in byhash.values() if len(v)>1],
 'implicit_dismissal_static':all(
   any(s.get('file')==f'screenshots/{name}' and s.get('sha256')==next((x.get('sha256') for x in shots if x.get('file')=='screenshots/04w-03s-waiting-preview-modal.png'),None) for s in shots)
   for name in ['05-after-escape.png','06-after-backdrop-click.png']
 ),
 'cli_version':summary.get('cli_version'),
 'gui':{k:summary.get('gui',{}).get(k) for k in ['launched_at','pid','backend_ready','backend_wait_ended_at','window_metrics','process_alive_after_interactions','panic_in_stderr','final_exit']},
 'manifest':summary.get('manifest'),
 'binaries':summary.get('binaries'),
 'runtime_state_removed':summary.get('runtime_state_removed'),
 'finished_at':summary.get('finished_at'),
}
(ART/'runtime-capture-analysis.json').write_text(json.dumps(out,indent=2,sort_keys=True))
print(json.dumps(out,indent=2,sort_keys=True))
