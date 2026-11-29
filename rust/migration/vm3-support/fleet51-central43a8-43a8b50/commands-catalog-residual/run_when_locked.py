#!/usr/bin/env python3
"""Atomic fleet50 runtime-lock owner for commands-catalog-residual; never removes another owner."""
import os,sys,time,subprocess,datetime,shutil
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-catalog-residual'
LOCK='/tmp/dsh51-runtime-lock'
def utc(): return datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
start=time.time(); acquired=False
while not acquired:
    try:
        os.mkdir(LOCK); acquired=True; break
    except FileExistsError:
        if time.time()-start>=1200:
            with open(ART+'/runtime-lock-status.txt','w') as status:
                status.write('runtime lock busy after 1200s at '+utc()+'\n')
                try: status.write(open(LOCK+'/owner').read())
                except Exception as e: status.write('owner unreadable '+repr(e)+'\n')
            sys.exit(20)
        time.sleep(0.001)
pid=os.getpid()
with open(LOCK+'/owner','w') as f: f.write(f'lane=commands-catalog-residual\npid={pid}\nacquired={utc()}\n')
with open(LOCK+'/pid','w') as f: f.write(str(pid)+'\n')
with open(ART+'/lock.log','a') as log: log.write(f'{utc()} acquired runtime lock pid={pid}\n')
code=1
try:
    with open(ART+'/validate_runtime.stdout.log','w') as out, open(ART+'/validate_runtime.stderr.log','w') as err:
        proc=subprocess.Popen([sys.executable,ART+'/validate_runtime.py'],stdout=out,stderr=err,start_new_session=True)
        code=proc.wait()
finally:
    with open(ART+'/lock.log','a') as log: log.write(f'{utc()} validation rc={code}; releasing lock\n')
    try: owner=open(LOCK+'/owner').read()
    except Exception: owner=''
    if 'lane=commands-catalog-residual' in owner and f'pid={pid}' in owner:
        shutil.rmtree(LOCK,ignore_errors=True)
sys.exit(code)
