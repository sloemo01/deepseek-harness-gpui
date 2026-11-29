#!/usr/bin/env python3
import os,subprocess,sys,time,datetime,shutil
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-session-multiclient-residual'
LOCK='/tmp/dsh60-runtime-lock'; LANE='sync-session-multiclient-residual'
def utc(): return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
status=open(ART+'/runtime-lock-status.txt','a')
status.write(f'python_fast_wait_started={utc()} pid={os.getpid()}\n'); status.flush()
deadline=time.time()+1500; acquired=False; attempts=0
while time.time()<deadline:
    attempts+=1
    try:
        os.mkdir(LOCK)
        acquired=True
        break
    except FileExistsError:
        time.sleep(0.0002)
    except OSError:
        time.sleep(0.001)
if not acquired:
    status.write(f'not_acquired_timeout={utc()} attempts={attempts}\n'); status.close()
    open(ART+'/runtime-launch-invocation.txt','w').write('runtime lock not acquired within timeout\n')
    sys.exit(90)
owner=f'lane={LANE}\npid={os.getpid()}\nacquired_at={utc()}\nattempts={attempts}\n'
open(LOCK+'/owner','w').write(owner)
status.write(f'acquired={utc()} pid={os.getpid()} attempts={attempts}\n'); status.flush()
inv=open(ART+'/runtime-launch-invocation.txt','w')
inv.write(f'python3 {ART}/runtime_validate.py\nlaunch_started={utc()}\n'); inv.flush()
rc=1
try:
    with open(ART+'/runtime-validate.stdout','w') as out, open(ART+'/runtime-validate.stderr','w') as err:
        rc=subprocess.run(['python3',ART+'/runtime_validate.py'],stdout=out,stderr=err).returncode
finally:
    inv.write(f'runtime_validate_exit={rc} finished={utc()}\n'); inv.close()
    status.write(f'released={utc()} pid={os.getpid()}\n'); status.close()
    try: shutil.rmtree(LOCK)
    except FileNotFoundError: pass
sys.exit(rc)
