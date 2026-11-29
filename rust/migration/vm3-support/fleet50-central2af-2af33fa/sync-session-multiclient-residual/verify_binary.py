#!/usr/bin/env python3
import hashlib,json,os,subprocess,sys,datetime,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/sync-session-multiclient-residual')
RUN=pathlib.Path('/Users/devin/dsh-fleet50-runtime')
MAN=RUN/'build-manifest.json'
EXPECTED='2af33fae601a4cfcadca2582fa313f4737286564'
def utc(): return datetime.datetime.now(datetime.timezone.utc).isoformat()
def sha(p):
 h=hashlib.sha256()
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
 return h.hexdigest()
if not MAN.exists():
 print('manifest missing',file=sys.stderr); sys.exit(2)
m=json.loads(MAN.read_text())
out={'verified_at':utc(),'manifest':m,'binaries':{},'candidate_commit_exact':m.get('candidate_commit')==EXPECTED}
for name in ['dsh','dsh-gpui']:
 p=RUN/name
 st=p.stat()
 digest=sha(p)
 mm=(m.get('binaries') or {}).get(name) or {}
 out['binaries'][name]={
  'path':str(p),'sha256':digest,'size':st.st_size,'mtime_epoch':st.st_mtime,
  'mtime_utc':datetime.datetime.fromtimestamp(st.st_mtime,datetime.timezone.utc).isoformat(),
  'sha256_matches_manifest':digest==mm.get('sha256'),
  'size_matches_manifest':st.st_size==mm.get('size'),
  'mtime_manifest':mm.get('mtime'),
 }
try:
 head=subprocess.check_output(['git','-C','/Users/devin/dsh-central-baea','rev-parse','HEAD'],text=True).strip()
except Exception as e: head='error:'+repr(e)
out['runtime_checkout_head']=head
out['runtime_checkout_exact']=head==EXPECTED
(ART/'binary-verification.json').write_text(json.dumps(out,indent=2))
(ART/'build-manifest.json').write_text(json.dumps(m,indent=2))
(ART/'runtime-checkout-head.txt').write_text(head+'\n')
with open(ART/'binary-sha256.txt','w') as f:
 for name in ['dsh','dsh-gpui']: f.write(f"{out['binaries'][name]['sha256']}  {out['binaries'][name]['path']}\n")
with open(ART/'binary-stat.txt','w') as f:
 for name in ['dsh','dsh-gpui']:
  b=out['binaries'][name]; f.write(f"{b['path']} size={b['size']} mtime_utc={b['mtime_utc']}\n")
print(json.dumps({'candidate_exact':out['candidate_commit_exact'],'runtime_exact':out['runtime_checkout_exact'],'hashes_match':all(x['sha256_matches_manifest'] and x['size_matches_manifest'] for x in out['binaries'].values())},indent=2))
sys.exit(0 if out['candidate_commit_exact'] and out['runtime_checkout_exact'] and all(x['sha256_matches_manifest'] and x['size_matches_manifest'] for x in out['binaries'].values()) else 1)
