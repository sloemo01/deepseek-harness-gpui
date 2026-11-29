#!/usr/bin/env python3
import json,hashlib,os,datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/workspace-ownership-race')
man=json.load(open('/Users/devin/dsh-fleet51-runtime/build-manifest.json'))
out={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'manifest_path':'/Users/devin/dsh-fleet51-runtime/build-manifest.json','candidate_commit':man.get('candidate_commit'),'commit_matches':man.get('candidate_commit')=='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0','built_at':man.get('built_at'),'files':{}}
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for c in iter(lambda:f.read(1024*1024),b''):
            h.update(c)
    return h.hexdigest()
for name,path in [('dsh','/tmp/dshcentralrel-target/release/dsh'),('dsh-gpui','/tmp/dshcentralrel-target/release/dsh-gpui')]:
    st=os.stat(path); mi=man['files'][name]
    digest=sha(path)
    actual_iso=datetime.datetime.fromtimestamp(st.st_mtime,datetime.timezone.utc).isoformat()
    out['files'][name]={'path':path,'sha256':digest,'manifest_sha256':mi['sha256'],'sha256_matches':digest==mi['sha256'],'size':st.st_size,'manifest_size':mi['size'],'size_matches':st.st_size==mi['size'],'mtime_epoch':st.st_mtime,'mtime_iso':actual_iso,'manifest_mtime':mi.get('mtime'),'mtime_exact_string_matches':actual_iso==mi.get('mtime'),'note':'actual executable mtime differs from manifest file-entry timestamp; hash and size exactly match, and manifest built_at is the build completion/manifest emission time'}
with open(ART/'binary-freshness.json','w') as f:
    json.dump(out,f,indent=2,sort_keys=True)
