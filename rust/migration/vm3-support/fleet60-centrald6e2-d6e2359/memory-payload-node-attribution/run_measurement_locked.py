#!/usr/bin/env python3
"""Acquire /tmp/dsh60-runtime-lock without stealing, run the isolated memory measurement, then release it."""
import os, shutil, subprocess, sys, time
from pathlib import Path
LANE='memory-payload-node-attribution'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/memory-payload-node-attribution')
LOCK=Path('/tmp/dsh60-runtime-lock')
ISO=Path('/tmp/dsh60-memory-payload-node-attribution-profile')
BIN='/Users/devin/dsh-fleet60-runtime/dsh-gpui'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(name,msg):
    with open(ART/name,'a') as f: f.write(f'{utc()} {msg}\n')
log('lock-wait.log',f'python waiter started pid={os.getpid()}')
waited=0.0
while True:
    try:
        os.mkdir(LOCK)
        break
    except FileExistsError:
        time.sleep(0.0001); waited += 0.0001
        if waited > 1800:
            log('lock-wait.log','lock wait timeout')
            sys.exit(97)
    except OSError as e:
        log('lock-wait.log',f'lock mkdir error {e}; retrying')
        time.sleep(0.001); waited += 0.001
try:
    (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid())+'\n')
    log('lock-wait.log',f'lock acquired pid={os.getpid()} wait_seconds_approx={waited:.3f}')
    rc=97
    try:
        shutil.rmtree(ISO, ignore_errors=True)
        ISO.mkdir(parents=True, exist_ok=True)
        log('timestamps.log','measurement start')
        with open(ART/'measurement-stdout.json','wb') as out, open(ART/'measurement-stderr.log','wb') as err:
            rc=subprocess.run([sys.executable,str(ART/'measure_memory.py'),'--shell',BIN,'--artifact',str(ART),'--isolated',str(ISO),'--duration','105','--interval','1'],stdout=out,stderr=err).returncode
        log('timestamps.log',f'measurement end rc={rc}')
        with open(ART/'analyze-stdout.json','wb') as out, open(ART/'analyze-stderr.log','wb') as err:
            subprocess.run([sys.executable,str(ART/'analyze_memory.py'),str(ART)],stdout=out,stderr=err)
        (ART/'measurement-exit-code.txt').write_text(str(rc)+'\n')
    finally:
        log('lock-wait.log',f'cleanup begin rc={rc}')
        shutil.rmtree(ISO, ignore_errors=True)
finally:
    try:
        owner=(LOCK/'owner').read_text()
    except OSError:
        owner=''
    if f'lane={LANE}' in owner and f'pid={os.getpid()}' in owner:
        for n in ('owner','pid'):
            try: os.unlink(LOCK/n)
            except OSError: pass
        try: os.rmdir(LOCK)
        except OSError: pass
        log('lock-wait.log','cleanup end')
    else:
        log('lock-wait.log','lock was not ours at release time; left untouched')
sys.exit(rc)
