#!/usr/bin/env python3
import os, subprocess, time, sys, shutil
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/memory-base-light'
LOCK='/tmp/dsh55-runtime-lock'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(msg):
    with open(ART+'/lock-wait.log','a') as f: f.write(f'{utc()} {msg}\n')
    with open(ART+'/timestamps.log','a') as f: f.write(f'{utc()} {msg}\n')
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        pass
    except OSError:
        time.sleep(0.01)
with open(LOCK+'/owner','w') as f: f.write(f'lane=memory-base-light\npid={os.getpid()}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(os.getpid())+'\n')
log(f'lock acquired pid={os.getpid()}')
rc=97
try:
    os.chdir('/Users/devin/dsh-central-baea')
    rc=subprocess.run(['bash',ART+'/run-validation.sh']).returncode
finally:
    # release only if still our lock
    try:
        owner=open(LOCK+'/owner').read()
    except OSError:
        owner=''
    if 'lane=memory-base-light' in owner:
        for n in ('owner','pid'):
            try: os.unlink(LOCK+'/'+n)
            except OSError: pass
        try: os.rmdir(LOCK)
        except OSError: pass
        log(f'lock released rc={rc}')
    else:
        log(f'lock was not ours at release time; left untouched rc={rc}')
sys.exit(rc)
