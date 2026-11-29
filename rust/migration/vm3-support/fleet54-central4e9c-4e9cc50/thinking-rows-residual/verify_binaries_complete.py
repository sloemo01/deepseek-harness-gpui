#!/usr/bin/env python3
"""Verify exact-candidate binaries in both manifest target and fleet54 runtime copy."""
import json,hashlib,pathlib
from datetime import datetime,timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/thinking-rows-residual')
manifest_path=pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json'); manifest=json.loads(manifest_path.read_text())
def sha(b): return hashlib.sha256(b).hexdigest()
def utc(ts): return datetime.fromtimestamp(ts,timezone.utc).isoformat().replace('+00:00','Z')
out={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'manifest':str(manifest_path),'manifest_candidate_commit':manifest.get('candidate_commit'),'manifest_built_at':manifest.get('built_at'),'files':{}}
for name,meta in manifest['files'].items():
 entry={'expected_sha256':meta['sha256'],'expected_size':meta['size'],'manifest_mtime':meta.get('mtime'),'locations':{}}
 for label,path in [('manifest_target',pathlib.Path(manifest['target_dir'])/'release'/name),('fleet54_runtime_copy',pathlib.Path('/Users/devin/dsh-fleet54-runtime')/name)]:
  if path.exists():
   data=path.read_bytes(); st=path.stat()
   entry['locations'][label]={'path':str(path),'sha256':sha(data),'size':len(data),'mtime_epoch':st.st_mtime,'mtime_utc':utc(st.st_mtime),'verified':sha(data)==meta['sha256'] and len(data)==meta['size']}
  else: entry['locations'][label]={'path':str(path),'exists':False,'verified':False}
 entry['verified']=all(x.get('verified') for x in entry['locations'].values()) and len(entry['locations'])==2
 out['files'][name]=entry
out['verified']=manifest.get('candidate_commit')=='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057' and all(x['verified'] for x in out['files'].values())
(OUT/'binary-verification-complete.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
print(json.dumps({'verified':out['verified'],'files':list(out['files'])},sort_keys=True))
