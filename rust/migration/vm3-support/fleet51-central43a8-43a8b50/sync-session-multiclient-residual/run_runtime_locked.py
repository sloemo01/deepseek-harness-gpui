#!/usr/bin/env python3
"""Atomic fleet51 runtime-lock owner for this lane; never removes another owner."""
import os,sys,time,subprocess,datetime,shutil,signal
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/sync-session-multiclient-residual'
LOCK='/tmp/dsh51-runtime-lock'
def utc(): return datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
start=time.time(); acquired=False
status=open(ART+'/runtime-lock-status.txt','w')
while not acquired:
    try:
        os.mkdir(LOCK)
        acquired=True
        break
    except FileExistsError:
        if time.time()-start>=1200:
            status.write('runtime lock busy after 1200s at '+utc()+'\n')
            try: status.write(open(LOCK+'/owner').read())
            except Exception: pass
            status.close(); sys.exit(20)
        time.sleep(0.001)
    except Exception as e:
        status.write('runtime lock error '+repr(e)+' at '+utc()+'\n'); status.close(); sys.exit(21)
pid=os.getpid()
with open(LOCK+'/owner','w') as f: f.write(f'lane=sync-session-multiclient-residual\npid={pid}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(pid)+'\n')
status.write(f'acquired={utc()} pid={pid}\n'); status.flush()
code=1
try:
    with open(ART+'/runtime-driver.stdout','w') as out, open(ART+'/runtime-driver.stderr','w') as err:
        proc=subprocess.Popen([sys.executable,ART+'/runtime_validate.py'],stdout=out,stderr=err,start_new_session=True)
        code=proc.wait()
finally:
    status.write(f'released={utc()} exit={code}\n'); status.close()
    # Release only while this lane still owns the lock.
    try:
        owner=open(LOCK+'/owner').read()
    except Exception:
        owner=''
    if 'lane=sync-session-multiclient-residual' in owner and f'pid={pid}' in owner:
        shutil.rmtree(LOCK,ignore_errors=True)
sys.exit(code)
