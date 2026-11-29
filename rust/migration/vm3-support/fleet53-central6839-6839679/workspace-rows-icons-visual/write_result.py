#!/usr/bin/env python3
import json, pathlib, datetime, re, os
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/workspace-rows-icons-visual')
static=json.loads((art/'static-auto-checks.json').read_text())
manifest=json.loads(pathlib.Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json').read_text())
locktext=(art/'runtime-lock-observations.log').read_text(errors='replace') if (art/'runtime-lock-observations.log').exists() else ''
shots=sorted(p.name for p in (art/'screenshots').glob('*.png')) if (art/'screenshots').exists() else []
defects=[c['id'] for c in static['checks'] if c['status']=='fail']
owners=[]
lines=[]
for raw in locktext.splitlines():
    if raw.startswith('lock_owner='):
        lines.append(raw[len('lock_owner='):])
    elif raw.startswith('observed_at=') and lines:
        owners.append(' '.join(lines)); lines=[]
if lines: owners.append(' '.join(lines))
compact=[]
for x in owners:
    if not compact or compact[-1]!=x: compact.append(x)
runtime={
 'attempted': False,
 'launched': False,
 'launch_timestamp': '',
 'screenshot_timestamps': [],
 'screenshots': shots,
 'lock_observations': compact[-12:],
 'lock_observation_log':'runtime-lock-observations.log',
 'blocked_reason':'/tmp/dsh53-runtime-lock was owned by another fleet53 lane at observation time; lock never acquired or stolen, so no dsh/dsh-gpui process was launched',
 'static_failure_independent_of_runtime': True,
}
summary=(
 'Exact candidate 6839679c static/mechanical revalidation fails: 4 pass surfaces remain passing, all 9 fleet45 row-parity defects remain residual, and the workspace hover chevron/action regression first observed after fleet45 remains residual. The relevant native GPUI row implementation and generated icons are byte-identical to fleet52 (zero diff); against fleet45 u165c remains 89 insertions/107 deletions while icons are unchanged. Fresh fleet53 manifest binaries match sha256/size/mtime. Runtime GUI capture was not launched because the serialized runtime lock was owned by another lane; static failures are independent of runtime.'
)
result={
 'lane':'workspace-rows-icons-visual',
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(art),
 'defect_count':len(defects),
 'central_commit':'6839679c8d6163bd9a392e397c242a1b385b661f',
 'oracle_commit':(art/'oracle-commit.txt').read_text().strip(),
 'binary_built_at':manifest['built_at'],
 'binary':{
   'manifest':'/Users/devin/dsh-fleet53-runtime/build-manifest.json',
   'manifest_candidate_commit_match':manifest.get('candidate_commit')=='6839679c8d6163bd9a392e397c242a1b385b661f',
   'dsh_sha256':manifest['files']['dsh']['sha256'],
   'dsh_gpui_sha256':manifest['files']['dsh-gpui']['sha256'],
   'hash_verified_at':'2026-11-29T11:00:06Z',
   'mtime_verified_epoch':1795949816,
   'stale_binary_used_as_evidence':False,
   'binary_launched':False,
 },
 'runtime':runtime,
 'candidate_source_freshness':{
   'exact_git_show_used':True,
   'u165c_diff_from_fleet52_lines':sum(1 for _ in open(art/'u165c-diff-from-fleet52.txt')),
   'icons_diff_from_fleet52_lines':sum(1 for _ in open(art/'icons-diff-from-fleet52.txt')),
   'relevant_git_diff_stat_bytes':os.path.getsize(art/'relevant-git-diff-stat.txt'),
   'u165c_diff_from_fleet45_lines':sum(1 for _ in open(art/'u165c-diff-from-fleet45.txt')),
   'icons_diff_from_fleet45_lines':sum(1 for _ in open(art/'icons-diff-from-fleet45.txt')),
   'integration_evidence':'integration-evidence.txt',
 },
 'counts':{'pass':static['pass'],'fail':static['fail'],'partial':0},
 'pass_fail_matrix':static['checks'],
 'defects':defects,
 'evidence_files':[],
 'generated_at':datetime.datetime.now(datetime.UTC).replace(microsecond=0).isoformat().replace('+00:00','Z'),
}
result['evidence_files']=sorted(p.name for p in art.iterdir() if p.name not in {'screenshots','logs','oracle'})+['screenshots/','logs/','oracle/']
(art/'result.json').write_text(json.dumps(result,indent=2)+'\n')
# include result.json itself deterministically
result['evidence_files']=sorted(p.name for p in art.iterdir() if p.name not in {'screenshots','logs','oracle'})+['screenshots/','logs/','oracle/']
(art/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':result['status'],'defect_count':result['defect_count'],'pass':static['pass'],'fail':static['fail'],'runtime_launched':False},indent=2))
