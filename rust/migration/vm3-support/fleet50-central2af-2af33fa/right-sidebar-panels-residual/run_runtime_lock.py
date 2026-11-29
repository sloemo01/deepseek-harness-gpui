#!/usr/bin/env python3
"""Acquire /tmp/dsh50-runtime-lock without stealing, run the lane driver, then release."""
import datetime, os, pathlib, shutil, subprocess, sys, time
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/right-sidebar-panels-residual')
LOCK=pathlib.Path('/tmp/dsh50-runtime-lock')
LOG=OUT/'logs/ui-lock.log'
def utc(): return datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
def log(line):
    with LOG.open('a') as f: f.write(line+'\n')
pid=os.getpid(); start=time.time(); acquired=False
log(f'wait_begin={utc()} pid={pid} fast mkdir retry')
while time.time()-start < 900:
    try:
        os.mkdir(LOCK)
        acquired=True
        break
    except FileExistsError:
        time.sleep(0.001)
if not acquired:
    owner=''
    try: owner=(LOCK/'owner').read_text().replace('\n',';')
    except Exception: pass
    log(f'timeout={utc()} pid={pid} owner={owner}')
    sys.exit(90)
(LOCK/'owner').write_text(f'lane=right-sidebar-panels-residual\npid={pid}\nacquired_at={utc()}\n')
log(f'acquired={utc()} pid={pid}')
code=1
try:
    with (OUT/'logs/runtime-driver.stdout.json').open('w') as out, (OUT/'logs/runtime-driver.stderr.log').open('w') as err:
        code=subprocess.run([sys.executable,str(OUT/'driver/right_sidebar_runtime.py')],stdout=out,stderr=err).returncode
finally:
    log(f'driver_exit={code} finished={utc()} pid={pid}')
    try: owner=(LOCK/'owner').read_text()
    except Exception: owner=''
    if f'pid={pid}' in owner and 'lane=right-sidebar-panels-residual' in owner:
        shutil.rmtree(LOCK,ignore_errors=True)
        log(f'released={utc()} pid={pid}')
    else:
        log(f'not_owner_at_release={utc()} pid={pid}; left lock untouched')
sys.exit(code)
