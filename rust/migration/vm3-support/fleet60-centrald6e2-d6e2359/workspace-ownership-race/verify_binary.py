#!/usr/bin/env python3
import hashlib,json,os
from datetime import datetime,timezone
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-ownership-race'
MAN='/Users/devin/dsh-fleet60-runtime/build-manifest.json'
EXPECTED='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def sha(p):
 h=hashlib.sha256()
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1048576),b''): h.update(b)
 return h.hexdigest()
def iso_epoch(epoch): return datetime.fromtimestamp(epoch,timezone.utc).isoformat().replace('+00:00','Z')
manifest=json.load(open(MAN))
out={'verified_at':utc(),'manifest_path':MAN,'candidate_commit':manifest.get('candidate_commit'),'expected_commit':EXPECTED,'commit_matches':manifest.get('candidate_commit')==EXPECTED,'built_at':manifest.get('built_at'),'files':{},'note':'sha256, size, and fractional mtime are verified against the exact runtime copies named by the fleet60 manifest'}
all_identity=True; all_mtime=True
for name in ('dsh','dsh-gpui'):
 p='/Users/devin/dsh-fleet60-runtime/'+name
 st=os.stat(p); f=manifest.get('files',{}).get(name,{})
 digest=sha(p)
 item={'path':p,'sha256':digest,'manifest_sha256':f.get('sha256'),'sha256_matches':digest==f.get('sha256'),'size':st.st_size,'manifest_size':f.get('size'),'size_matches':st.st_size==f.get('size'),'mtime_epoch':st.st_mtime,'mtime_utc':iso_epoch(st.st_mtime),'manifest_mtime':f.get('mtime'),'mtime_matches':iso_epoch(st.st_mtime).replace('Z','+00:00')==f.get('mtime')}
 item['binary_identity_matches']=item['sha256_matches'] and item['size_matches']
 item['all_match']=item['binary_identity_matches'] and item['mtime_matches']
 out['files'][name]=item
 all_identity &= item['binary_identity_matches']; all_mtime &= item['mtime_matches']
out['all_sha256_size_match']=all_identity
out['all_sha256_size_mtime_match']=all_identity and all_mtime
out['initial_verified_at_before_launch']=out['verified_at']
with open(os.path.join(ART,'binary-verification.json'),'w') as f: json.dump(out,f,indent=2,sort_keys=True)
with open(os.path.join(ART,'binary-verification.txt'),'w') as f:
 for n,i in out['files'].items(): f.write(f"{n} sha256_match={i['sha256_matches']} size_match={i['size_matches']} actual_mtime={i['mtime_utc']} manifest_mtime={i['manifest_mtime']} mtime_match={i['mtime_matches']}\n")
print(json.dumps(out,indent=2,sort_keys=True))
