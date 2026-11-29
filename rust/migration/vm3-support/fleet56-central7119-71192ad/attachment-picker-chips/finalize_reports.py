#!/usr/bin/env python3
import json,hashlib,pathlib,datetime,os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/attachment-picker-chips')
COMMIT='71192adb8480ad4c6102f808a241edc620829e61'
def sha(p):
 h=hashlib.sha256()
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
 return h.hexdigest()
def main():
 defects=json.loads((ART/'defects.json').read_text())
 binary=json.loads((ART/'binary-verification.json').read_text()) if (ART/'binary-verification.json').exists() else {}
 runtime=json.loads((ART/'runtime-results.json').read_text()) if (ART/'runtime-results.json').exists() else {'runtime_status':'pending-or-not-run'}
 mech=json.loads((ART/'mechanical-comparison.json').read_text())
 inventory={}
 for p in sorted(ART.rglob('*')):
  if p.is_file():
   rel=str(p.relative_to(ART))
   inventory[rel]={'sha256':sha(p),'size':p.stat().st_size}
 (ART/'artifact-inventory.json').write_text(json.dumps(inventory,indent=2,sort_keys=True)+'\n')
 # include inventory itself after writing
 p=ART/'artifact-inventory.json'; inventory['artifact-inventory.json']={'sha256':sha(p),'size':p.stat().st_size}
 (ART/'artifact-inventory.json').write_text(json.dumps(inventory,indent=2,sort_keys=True)+'\n')
 result={
  'lane':'attachment-picker-chips','status':'fail','central_commit':COMMIT,'candidate_commit':COMMIT,
  'artifact_dir':str(ART),'generated_utc':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
  'defect_count':len(defects['defects']),'fixed_revalidated_count':len(defects.get('fixed_revalidated',[])),
  'fleet45_overlap':{'fixed':len(defects.get('fixed_revalidated',[])),'residual':len(defects['defects']),'new':0,'stale':0},
  'binary_built_at':binary.get('binary_built_at',''),'binary_sha256':binary.get('sha256',''),
  'binary_verified':all(binary.get(k) for k in ['candidate_commit_matches','sha256_matches','size_matches','mtime_matches']),
  'runtime_status':runtime.get('runtime_status'),'runtime_launch':runtime.get('launch'), 'runtime_finished_utc':runtime.get('finished_utc'),
  'static_staleness':{'blocks_changed':[k for k,v in mech['block_identity'].items() if not v['byte_identical']], 'files_changed':[x['path'] for x in mech['file_identity'] if not x.get('byte_identical')]},
  'defect_ids':[x['id'] for x in defects['defects']],
  'summary':'Fail: all 11 fleet55 attachment picker/chip/upload-admission defects remain residual at exact 71192adb. Lane-relevant GPUI blocks and InputBarFacts are byte-identical to fleet55; fleet56 diffs are unrelated question-reply/settings/request-context changes plus one debug selector. No File picker row/binding, pathful files upload rather than become references, directories vanish, removal does not cancel, refusal/access/concurrency/admission gates remain incorrect.',
  'artifacts_index':'artifact-inventory.json'
 }
 (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
 print(json.dumps({'result':str(ART/'result.json'),'inventory_entries':len(inventory),'runtime_status':result['runtime_status']},indent=2))
if __name__=='__main__': main()
