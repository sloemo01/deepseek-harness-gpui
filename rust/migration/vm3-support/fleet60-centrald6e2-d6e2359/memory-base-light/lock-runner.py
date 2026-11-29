#!/usr/bin/env python3
import os, subprocess, time, sys
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/memory-base-light'
LOCK='/tmp/dsh60-runtime-lock'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(msg):
    for name in ('lock-wait.log','timestamps.log'):
        with open(ART+'/'+name,'a') as f: f.write(f'{utc()} {msg}\n')
waited=0
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        if int(waited) % 60 == 0 and waited - int(waited) < 0.0015: log(f'waiting for existing lock waited_s={waited}')
        time.sleep(0.001); waited += 0.001
        if waited > 1800:
            log('lock wait timeout')
            sys.exit(97)
    except OSError as e:
        log(f'lock mkdir error {e}; retrying')
        time.sleep(0.001); waited += 0.001
with open(LOCK+'/owner','w') as f: f.write(f'lane=memory-base-light\npid={os.getpid()}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(os.getpid())+'\n')
log(f'lock acquired pid={os.getpid()}')
rc=97
try:
    os.chdir('/Users/devin/dsh-central-baea')
    rc=subprocess.run(['bash',ART+'/run-validation.sh']).returncode
finally:
    try: owner=open(LOCK+'/owner').read()
    except OSError: owner=''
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
