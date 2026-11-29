#!/usr/bin/env python3
"""Patiently acquire the fleet57 runtime lock without stealing it, then run the probe."""
import json, os, pathlib, subprocess, sys, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/slash-catalog-residual')
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock')
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def owner():
    try: return (LOCK/'owner').read_text()
    except Exception as e: return 'unreadable: '+repr(e)
def main():
    deadline=time.time()+300
    attempts=0; last_owner=None; acquired=False
    while time.time()<deadline:
        attempts+=1
        try:
            os.mkdir(LOCK); acquired=True; break
        except FileExistsError:
            last_owner=owner(); time.sleep(0.02)
    if not acquired:
        data={'acquired':False,'path':str(LOCK),'at':utc(),'attempts':attempts,'last_owner':last_owner,'waited_seconds':300}
        (ART/'runtime-lock-acquired.json').write_text(json.dumps(data,indent=2)+'\n')
        (ART/'runtime-summary.json').write_text(json.dumps({'status':'blocked-lock','at':utc(),'attempts':attempts,'last_owner':last_owner,'waited_seconds':300},indent=2)+'\n')
        return 3
    (LOCK/'owner').write_text(f'lane=slash-catalog-residual\npid={os.getpid()}\nacquired_at={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid()))
    (ART/'runtime-lock-acquired.json').write_text(json.dumps({'acquired':True,'path':str(LOCK),'pid':os.getpid(),'at':utc(),'attempts':attempts},indent=2)+'\n')
    try:
        return subprocess.run([sys.executable,str(ART/'validate_runtime.py')],cwd=str(ART)).returncode
    finally:
        for leaf in ('owner','pid'):
            try: (LOCK/leaf).unlink()
            except FileNotFoundError: pass
        try: LOCK.rmdir()
        except FileNotFoundError: pass
if __name__=='__main__': sys.exit(main())
