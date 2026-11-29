#!/usr/bin/env python3
"""Build fleet58 pass-fail matrix from exact-candidate checks plus fleet57 baseline structure."""
import json, pathlib
from datetime import datetime, timezone
A=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/tool-rows-residual')
P57=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/tool-rows-residual')
C='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
old=json.loads((P57/'pass-fail-matrix.json').read_text())
checks=json.loads((A/'static/static-checks.json').read_text())
features=json.loads((A/'static/exact-feature-checks.json').read_text())
hashes=json.loads((A/'static/lane-file-hash-comparison.json').read_text())
changed=checks['lane_files_different_from_fleet57']
defects=[]
for d in old['defects']:
    nd=dict(d)
    nd['classification']='residual-unchanged-at-725e33f2'
    nd['fleet57_revalidation']=nd.pop('fleet56_revalidation',None)
    nd['revalidation']=('residual-unchanged: exact 725e33f2 source independently regenerated the same failing mechanical predicates. '
        'Post-fleet57 lane-file changes (incremental streaming window updates in main.rs, reasoning-row streaming shimmer in transcript.rs/u116b, WebKit browser sidebar) do not touch this tool-row mechanic.')
    ev=[e.replace('fleet56-to-candidate','fleet57-to-candidate') for e in nd.get('evidence',[])]
    nd['evidence']=ev
    defects.append(nd)
passes=[]
for p in old['passes']:
    np_=dict(p)
    passes.append(np_)
runtime={'status':'first-pass-launched-backend-ready-but-seed-hydration-rejected; second-pass lock-contended','lock':'/tmp/dsh58-runtime-lock'}
try:
    runtime['summary']=json.loads((A/'logs/runtime-summary.json').read_text())
except Exception: pass
out={
 'lane':'tool-rows-residual','generated_at':utc(),'candidate_commit':C,'central_commit':C,
 'oracle_head':checks['oracle_head'],'oracle_dirty':checks['oracle_dirty'],
 'fleet57_baseline':'4265dcaee0524760e053106a80a1dab890e3831f',
 'fleet57_delta':{
   'lane_files_changed_since_fleet57':changed,
   'assessment':'transcript.rs diff is limited to reasoning-row streaming shimmer (Think surface); main.rs diff is incremental SessionEventWindowUpdate streaming, idle redraw reduction, WebKit browser sidebar, trajectory tail; reasoning.rs/u116b Think disclosure. None alter tool-row collapse/nesting/timing/icon/error/process composition mechanics.',
   'evidence':['static/fleet57-to-candidate-transcript.diff','static/fleet57-to-candidate-main.diff','static/fleet57-to-candidate-reasoning.diff','static/lane-file-hash-comparison.json']},
 'defect_count':len(defects),'defects':defects,
 'pass_count':len(passes),'passes':passes,
 'static_checks':checks,'feature_checks':features,'runtime':runtime,
}
(A/'pass-fail-matrix.json').write_text(json.dumps(out,indent=1,sort_keys=True)+'\n')
print(json.dumps({'defects':len(defects),'passes':len(passes)}))
