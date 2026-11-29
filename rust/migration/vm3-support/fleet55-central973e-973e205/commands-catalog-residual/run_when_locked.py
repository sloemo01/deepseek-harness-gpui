#!/usr/bin/env python3
import os,subprocess,time,sys,shutil
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-catalog-residual')
LOCK=Path('/tmp/dsh55-runtime-lock')
token=f'{os.getpid()}-commands-catalog'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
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
