#!/usr/bin/env python3
import hashlib,json,pathlib,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/right-sidebar-panels-residual')
entries=[]
for p in sorted(ART.rglob('*')):
    if p.is_file() and p.name != 'artifact-manifest.json':
        entries.append({'path':str(p.relative_to(ART)),'bytes':p.stat().st_size,'sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
(ART/'artifact-manifest.json').write_text(json.dumps({'generated_at':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'artifact_dir':str(ART),'files':entries},indent=2,sort_keys=True))
print(json.dumps({'files':len(entries)},sort_keys=True))
