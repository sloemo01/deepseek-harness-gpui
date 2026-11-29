#!/usr/bin/env python3
import os,sys,time,datetime,subprocess
LOCK='/tmp/dsh60-runtime-lock'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/terminal-basic-lifecycle-residual'
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        time.sleep(0.0005)
    except Exception:
        time.sleep(0.001)
now=datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')
with open(os.path.join(LOCK,'owner'),'w') as f:
    f.write(f'lane=terminal-basic-lifecycle-residual\npid={os.getpid()}\nacquired={now}\n')
env=dict(os.environ); env['LOCK_PREACQUIRED']='1'
rc=subprocess.call([os.path.join(ART,'run-runtime-validation.sh')],cwd=ART,env=env)
raise SystemExit(rc)
