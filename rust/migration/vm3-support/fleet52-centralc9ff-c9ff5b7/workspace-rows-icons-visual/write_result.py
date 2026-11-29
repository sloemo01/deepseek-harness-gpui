#!/usr/bin/env python3
import json, pathlib, datetime, re
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-rows-icons-visual')
static=json.loads((art/'static-auto-checks.json').read_text())
manifest=json.loads(pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json').read_text())
cap=(art/'logs/runtime-capture.log')
orch=(art/'logs/runtime-orchestrator.log')
captext=cap.read_text(errors='replace') if cap.exists() else ''
orchtext=orch.read_text(errors='replace') if orch.exists() else ''
shots=sorted(p.name for p in (art/'screenshots').glob('*.png'))
launch=re.search(r'^launch_timestamp=(.*)$',captext,re.M)
launched=bool(launch)
defects=[c['id'] for c in static['checks'] if c['status']=='fail']
passfail=[]
for c in static['checks']:
    d=dict(c)
    passfail.append(d)
owner_lines=[line[len('lock_owner='):] for line in orchtext.splitlines() if line.startswith('lock_owner=')]
owners=[]
cur=[]
for x in owner_lines:
    if x.startswith('lane=') and cur:
        owners.append(' '.join(cur)); cur=[]
    cur.append(x)
if cur: owners.append(' '.join(cur))
compact=[]
for x in owners:
    if not compact or compact[-1]!=x: compact.append(x)
runtime={
 'attempted': True,
 'launched': launched,
 'launch_timestamp': launch.group(1) if launch else '',
 'screenshot_timestamps': re.findall(r'^(screenshot[^\n=]*timestamp)=([^\n]+)$',captext,re.M),
 'screenshots': shots,
 'lock_observations': compact[-12:],
 'static_failure_independent_of_runtime': True,
}
if not launched:
    runtime['blocked_reason']='/tmp/dsh52-runtime-lock continuously owned by other fleet52 lanes during serialized polling; lock never stolen'
else:
    runtime['blocked_reason']=''
summary=(
 'Exact candidate c9ff5b75 static/mechanical revalidation fails: all 9 fleet45 row-parity defects remain residual, 4 prior pass surfaces remain passing, and the workspace hover chevron/action surface changed from pass to fail because direct central mounts chevrons/actions with display:none and only visibility-only hover refinement. Generated icons are byte-identical; u165c differs from fleet45 by 89 insertions/107 deletions in the relevant hover hunk plus an unrelated search-input mount hunk. Fresh manifest binaries match sha256. '
 + (f'Runtime GUI capture launched at {launch.group(1)}.' if launched else 'Runtime GUI capture remained serialized-lock blocked; static failures are independent of runtime.')
)
result={
 'lane':'workspace-rows-icons-visual',
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(art),
 'defect_count':len(defects),
 'central_commit':'c9ff5b7565c004d124b2c523119c712b01256938',
 'oracle_commit':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'binary_built_at':manifest['built_at'],
 'binary':{
   'manifest':'/Users/devin/dsh-fleet52-runtime/build-manifest.json',
   'manifest_candidate_commit_match':manifest.get('candidate_commit')=='c9ff5b7565c004d124b2c523119c712b01256938',
   'dsh_sha256':manifest['files']['dsh']['sha256'],
   'dsh_gpui_sha256':manifest['files']['dsh-gpui']['sha256'],
   'hash_verified_at':'2026-11-29T10:02:45Z',
   'stale_binary_used_as_evidence':False,
 },
 'runtime':runtime,
 'candidate_source_freshness':{
   'exact_git_show_used':True,
   'u165c_diff_from_fleet45':'89 insertions, 107 deletions; relevant workspace hover ownership changed',
   'icons_diff_from_fleet45_lines':0,
   'integration_evidence':'integration-evidence.txt',
 },
 'counts':{'pass':static['pass'],'fail':static['fail'],'partial':0},
 'pass_fail_matrix':passfail,
 'defects':defects,
 'evidence_files':sorted(p.name for p in art.iterdir() if p.name not in {'screenshots','logs','oracle'})+['screenshots/','logs/','oracle/'],
 'generated_at':datetime.datetime.now(datetime.UTC).replace(microsecond=0).isoformat().replace('+00:00','Z'),
}
(art/'result.json').write_text(json.dumps(result,indent=2)+'\n')
result['evidence_files']=sorted(p.name for p in art.iterdir() if p.name not in {'screenshots','logs','oracle'})+['screenshots/','logs/','oracle/']
(art/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':result['status'],'defect_count':result['defect_count'],'launched':launched,'shots':shots},indent=2))
