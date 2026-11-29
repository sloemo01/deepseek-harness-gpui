#!/usr/bin/env python3
import os, time, subprocess, sys
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-compact-export-feedback-residual'
LOCK='/tmp/dsh57-runtime-lock'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(msg):
    with open(ART+'/lock.log','a') as f: f.write(f'{utc()} {msg}\n')
log(f'waiter pid {os.getpid()} started')
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        time.sleep(0.0005)
    except OSError:
        time.sleep(0.0005)
with open(LOCK+'/owner','w') as f: f.write(f'lane=commands-compact-export-feedback-residual\npid={os.getpid()}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(os.getpid())+'\n')
log(f'lock acquired pid={os.getpid()}')
rc=97
try:
    with open(ART+'/validate_runtime.stdout.log','w') as out, open(ART+'/validate_runtime.stderr.log','w') as err:
        rc=subprocess.run(['python3',ART+'/validate_runtime.py'],stdout=out,stderr=err).returncode
finally:
    with open(ART+'/validate_runtime.exitcode','w') as f: f.write(str(rc)+'\n')
    try: owner=open(LOCK+'/owner').read()
    except OSError: owner=''
    if 'lane=commands-compact-export-feedback-residual' in owner:
        for name in ('owner','pid'):
            try: os.unlink(LOCK+'/'+name)
            except OSError: pass
        try: os.rmdir(LOCK)
        except OSError: pass
        log(f'lock released rc={rc}')
    else:
        log(f'lock was not ours at release time; left untouched rc={rc}')
sys.exit(rc)
