#!/usr/bin/env python3
import json, hashlib, os, sys, datetime
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light')
RUNTIME=Path('/Users/devin/dsh-fleet50-runtime')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'

def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):
            h.update(chunk)
    return h.hexdigest()

def iso_mtime(path):
    return datetime.datetime.fromtimestamp(os.path.getmtime(path), datetime.timezone.utc).isoformat()

def main():
    mp=RUNTIME/'build-manifest.json'
    out={'checked_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'manifest_path':str(mp),'candidate_commit':COMMIT,'valid':False,'errors':[],'binaries':{}}
    if not mp.exists():
        out['errors'].append('manifest absent')
    else:
        try:
            manifest=json.loads(mp.read_text())
            (ART/'build-manifest.snapshot.json').write_text(json.dumps(manifest,indent=2,sort_keys=True))
            out['manifest']=manifest
            if manifest.get('candidate_commit')!=COMMIT:
                out['errors'].append(f"manifest candidate_commit {manifest.get('candidate_commit')!r} != exact candidate")
            if manifest.get('validation_head') not in (None,COMMIT):
                out['errors'].append(f"manifest validation_head {manifest.get('validation_head')!r} != exact candidate")
            for name in ('dsh','dsh-gpui'):
                p=RUNTIME/name
                entry={'path':str(p),'exists':p.exists()}
                if p.exists():
                    entry.update({'sha256':sha256(p),'mtime_utc':iso_mtime(p),'size':p.stat().st_size})
                    exp=(manifest.get('binaries') or {}).get(name) or {}
                    entry['expected_sha256']=exp.get('sha256')
                    entry['manifest_mtime']=exp.get('mtime')
                    entry['matches_manifest']=(entry['sha256']==exp.get('sha256') and entry['size']==exp.get('size'))
                    if not entry['matches_manifest']:
                        out['errors'].append(f'{name} sha256/size mismatch')
                else:
                    out['errors'].append(f'{name} missing')
                out['binaries'][name]=entry
            out['binary_built_at']=manifest.get('built_at','')
        except Exception as exc:
            out['errors'].append(f'manifest parse/verification error: {exc}')
    out['valid']=not out['errors']
    (ART/'binary-verification.json').write_text(json.dumps(out,indent=1,sort_keys=True))
    print(json.dumps(out,indent=1,sort_keys=True))
    return 0 if out['valid'] else 1
if __name__=='__main__': sys.exit(main())
