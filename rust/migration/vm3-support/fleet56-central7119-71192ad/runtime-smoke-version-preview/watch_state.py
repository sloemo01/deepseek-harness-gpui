#!/usr/bin/env python3
"""Collect only small lane-runtime JSON/text state excerpts; never payload/cache/binary data."""
import json,pathlib,time,hashlib,os
TMP=pathlib.Path('/tmp/dsh56-runtime-smoke-version-preview')
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/runtime-smoke-version-preview')
OUT=ART/'runtime-state-excerpts'; OUT.mkdir(exist_ok=True)
seen={}
start=time.time()
def small_text(p):
    try:
        if not p.is_file() or p.stat().st_size>200_000 or p.is_symlink(): return None
        b=p.read_bytes()
        if b'\0' in b[:200]: return None
        return b.decode('utf-8')
    except Exception: return None
while time.time()-start < 1800:
    if TMP.exists():
        rows=[]
        for p in TMP.rglob('*'):
            try:
                rel=str(p.relative_to(TMP))
                if 'legacy-plugin-payload' in rel or 'node_modules' in rel or '/cache/' in rel: continue
                if p.is_symlink():
                    rows.append({'path':rel,'type':'symlink','target':str(os.readlink(p))})
                elif p.is_file():
                    st=p.stat(); rows.append({'path':rel,'type':'file','size':st.st_size,'mtime':st.st_mtime})
                    # Durable settings/workspace metadata is small JSON and is the
                    # only product state needed by this lane.
                    if (('settings' in p.name or 'workspace' in rel or 'global.json'==p.name) and st.st_size<200_000):
                        txt=small_text(p)
                        if txt is not None:
                            key=rel; h=hashlib.sha256(txt.encode()).hexdigest()
                            if seen.get(key)!=h:
                                safe=rel.replace('/','__')
                                (OUT/(safe+'.txt')).write_text(txt)
                                seen[key]=h
                elif p.is_dir(): rows.append({'path':rel,'type':'dir'})
            except Exception: pass
        rows.sort(key=lambda x:x['path'])
        (OUT/'tree-metadata.json').write_text(json.dumps({'collected_at':time.time(),'entries':rows[-500:]},indent=2))
    if not TMP.exists() and seen:
        (OUT/'cleanup-observed.txt').write_text('lane temporary state removed after small excerpts were captured\n')
        break
    time.sleep(.5)
