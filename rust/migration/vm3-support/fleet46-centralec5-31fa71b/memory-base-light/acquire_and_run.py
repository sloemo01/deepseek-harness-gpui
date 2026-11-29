#!/usr/bin/env python3
"""Acquire /tmp/dsh46-runtime-lock without stealing and run the memory validation."""
import os, subprocess, time, datetime
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/memory-base-light')
LOCK = Path('/tmp/dsh46-runtime-lock')

def utc():
    return datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')

def log(message):
    line = f'{utc()} {message}\n'
    for name in ('lock-wait.log', 'timestamps.log'):
        with open(ART / name, 'a') as f:
            f.write(line)

log(f'python lock waiter started pid={os.getpid()}')
while True:
    try:
        os.mkdir(LOCK)
        (LOCK / 'owner').write_text(f'lane=memory-base-light\npid={os.getpid()}\nacquired={utc()}\n')
        (LOCK / 'pid').write_text(str(os.getpid()))
        time.sleep(0.05)
        if (LOCK / 'owner').read_text().startswith('lane=memory-base-light'):
            log(f'lock acquired pid={os.getpid()}')
            break
        log('lock vanished or ownership mismatch during verification; retrying')
    except FileExistsError:
        pass
    time.sleep(0.001)

rc = 97
try:
    proc = subprocess.run(['bash', str(ART / 'run-validation.sh')], cwd='/Users/devin/dsh41-integrated-build')
    rc = proc.returncode
finally:
    try:
        if (LOCK / 'owner').read_text().startswith('lane=memory-base-light'):
            (LOCK / 'owner').unlink(missing_ok=True)
            (LOCK / 'pid').unlink(missing_ok=True)
            try:
                LOCK.rmdir()
            except OSError:
                pass
            log(f'lock released rc={rc}')
        else:
            log(f'lock was not ours at release time; left untouched rc={rc}')
    except Exception as exc:
        log(f'lock release check failed rc={rc}: {exc}')
raise SystemExit(rc)
