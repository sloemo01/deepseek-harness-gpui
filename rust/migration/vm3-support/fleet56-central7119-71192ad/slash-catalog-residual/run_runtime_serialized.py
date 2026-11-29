#!/usr/bin/env python3
"""Acquire /tmp/dsh56-runtime-lock before running the lane runtime probe."""
import json, os, pathlib, subprocess, sys
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/slash-catalog-residual')
LOCK=pathlib.Path('/tmp/dsh56-runtime-lock')
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def main():
    try:
        os.mkdir(LOCK)
    except FileExistsError:
        try: owner=(LOCK/'owner').read_text()
        except Exception as e: owner='unreadable: '+repr(e)
        (ART/'runtime-lock-acquired.json').write_text(json.dumps({'acquired':False,'path':str(LOCK),'at':utc(),'owner':owner},indent=2)+'\n')
        (ART/'runtime-summary.json').write_text(json.dumps({'status':'blocked-lock','at':utc(),'owner':owner},indent=2)+'\n')
        return 3
    (LOCK/'owner').write_text(f'lane=slash-catalog-residual\npid={os.getpid()}\nacquired_at={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid()))
    (ART/'runtime-lock-acquired.json').write_text(json.dumps({'acquired':True,'path':str(LOCK),'pid':os.getpid(),'at':utc()},indent=2)+'\n')
    try:
        p=subprocess.run([sys.executable,str(ART/'validate_runtime.py')],cwd=str(ART))
        return p.returncode
    finally:
        try: (LOCK/'owner').unlink()
        except FileNotFoundError: pass
        try: (LOCK/'pid').unlink()
        except FileNotFoundError: pass
        try: LOCK.rmdir()
        except FileNotFoundError: pass
if __name__=='__main__': sys.exit(main())
