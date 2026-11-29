#!/usr/bin/env python3
import os,subprocess,time,sys,shutil
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-catalog-residual')
LOCK=Path('/tmp/dsh58-runtime-lock')
token=f'{os.getpid()}-commands-catalog'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
wait_started=time.time()
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        if time.time()-wait_started > 900:
            with (ART/'lock.log').open('a') as f: f.write(f'{utc()} runtime lock still held after 900s; lane runtime blocked without stealing\\n')
            (ART/'runtime-summary.json').write_text(__import__('json').dumps({'status':'blocked','blocked_reason':'runtime lock held for 900s','at':utc(),'launched_process':False}, indent=2)+'\\n')
            sys.exit(3)
        time.sleep(0.0005)
owner=f'lane=commands-catalog-residual\npid={os.getpid()}\nacquired={utc()}\ntoken={token}\n'
(LOCK/'owner').write_text(owner)
with (ART/'lock.log').open('a') as f: f.write(f'{utc()} acquired runtime lock pid={os.getpid()}\n')
out=(ART/'validate_runtime.stdout.log').open('w')
err=(ART/'validate_runtime.stderr.log').open('w')
try:
    rc=subprocess.run([sys.executable,str(ART/'validate_runtime.py')],stdout=out,stderr=err).returncode
finally:
    out.close(); err.close()
with (ART/'lock.log').open('a') as f: f.write(f'{utc()} validation rc={rc}; releasing lock if still owned\n')
try:
    current=(LOCK/'owner').read_text()
except FileNotFoundError:
    current=''
if f'pid={os.getpid()}' in current and f'token={token}' in current:
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: (LOCK/'pid').unlink()
    except FileNotFoundError: pass
    try: os.rmdir(LOCK)
    except OSError: pass
else:
    with (ART/'lock.log').open('a') as f: f.write(f'{utc()} lock ownership changed externally; not removing current lock\n')
sys.exit(rc)
