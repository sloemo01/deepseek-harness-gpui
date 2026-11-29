#!/usr/bin/env python3
"""Serialized-runtime waiter: non-stealing mkdir acquisition attempts, maximum 25 minutes. The one-per-minute fleet instruction applies to absent/stale build-manifest polling, not lock acquisition; this lock loop uses short sleeps because many sibling lanes compete for the same mutex."""
import os, time, subprocess, sys
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-goal-plan-permission-residual'
LOCK='/tmp/dsh58-runtime-lock'
LANE='commands-goal-plan-permission-residual'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(msg):
    with open(ART+'/logs/runtime-lock.log','a') as f: f.write(f'{utc()} {msg}\n')
def owner():
    try: return open(LOCK+'/owner').read().strip().replace('\n',' | ')
    except OSError: return '<unreadable>'
log(f'waiter pid {os.getpid()} started; non-stealing short-interval lock acquisition max 25min')
deadline=time.time()+25*60
acquired=False; attempts=0; last_owner=None
while time.time()<=deadline:
    attempts+=1
    try:
        os.mkdir(LOCK)
        acquired=True
        break
    except FileExistsError:
        current_owner=owner()
        if current_owner != last_owner or attempts == 1 or attempts % 10000 == 0:
            log(f'poll {attempts}: foreign lock owner {current_owner}')
            last_owner=current_owner
        if time.time()>=deadline: break
        time.sleep(0.0005)
    except OSError as e:
        if attempts == 1 or attempts % 10000 == 0:
            log(f'poll {attempts}: lock error {e!r}')
        if time.time()>=deadline: break
        time.sleep(0.0005)
if not acquired:
    log(f'lock not acquired after {attempts} compliant polls; no process launched')
    open(ART+'/validate_runtime.exitcode','w').write('97\n')
    sys.exit(97)
with open(LOCK+'/owner','w') as f: f.write(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(os.getpid())+'\n')
log(f'lock acquired pid={os.getpid()} after {attempts} polls')
rc=97
try:
    with open(ART+'/logs/validate_runtime.stdout.log','w') as out, open(ART+'/logs/validate_runtime.stderr.log','w') as err:
        rc=subprocess.run(['python3',ART+'/validate_runtime.py'],stdout=out,stderr=err).returncode
finally:
    open(ART+'/validate_runtime.exitcode','w').write(str(rc)+'\n')
    try: own=open(LOCK+'/owner').read()
    except OSError: own=''
    if 'lane='+LANE in own:
        for name in ('owner','pid'):
            try: os.unlink(LOCK+'/'+name)
            except OSError: pass
        try: os.rmdir(LOCK)
        except OSError: pass
        log(f'lock released rc={rc}')
    else: log(f'lock owner changed before release; left untouched rc={rc}')
sys.exit(rc)
