#!/usr/bin/env python3
"""Atomic serialized runtime-lock waiter for this lane; never removes a foreign lock."""
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

LANE='plugin-install-activate-residual'
LOCK=Path('/tmp/dsh57-runtime-lock')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-install-activate-residual')
LOG=ART/'runtime-lock-wait.log'
DEADLINE=time.time()+15*60

def utc():
    return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def log(message):
    with LOG.open('a') as f:
        f.write(message+'\n')

def owner_text():
    parts=[]
    for name in ('owner','owner.txt'):
        try: parts.append((LOCK/name).read_text().strip().replace('\n',' '))
        except Exception: pass
    return ' | '.join(parts)[:240]

log(f'python_waiter_start={utc()} lane={LANE} pid={os.getpid()} note=fast_atomic_mkdir_retry_no_foreign_removal')
acquired=False
last_log=0.0
try:
    while time.time()<DEADLINE:
        try:
            os.mkdir(LOCK)
            acquired=True
            break
        except FileExistsError:
            now=time.time()
            if now-last_log>=5:
                log(f'waiting_at={utc()} owner={owner_text()}')
                last_log=now
            time.sleep(0.001)
        except FileNotFoundError:
            time.sleep(0.001)
    if not acquired:
        log(f'wait_timeout_at={utc()}')
        sys.exit(23)
    token=str(time.time_ns())
    (LOCK/'owner.txt').write_text(f'lane={LANE}\npid={os.getpid()}\ntoken={token}\nacquired_at={utc()}\n')
    (LOCK/'owner').write_text(f'lane={LANE} pid={os.getpid()} token={token} acquired={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid()))
    log(f'acquired_at={utc()} pid={os.getpid()} token={token}')
    with (ART/'runtime-validation-stdout.log').open('ab') as out, (ART/'runtime-validation-stderr.log').open('ab') as err:
        proc=subprocess.run([sys.executable,str(ART/'run_runtime_validation.py')],stdout=out,stderr=err)
    log(f'validation_exit={proc.returncode} finished_at={utc()}')
    sys.exit(proc.returncode)
finally:
    if acquired:
        try: (LOCK/'owner.txt').write_text((LOCK/'owner.txt').read_text()+f'release_at={utc()}\n')
        except Exception: pass
        for name in ('owner.txt','owner','pid'):
            try: (LOCK/name).unlink()
            except FileNotFoundError: pass
            except Exception as error: log(f'cleanup_unlink_error={name}:{error!r}')
        try: LOCK.rmdir()
        except FileNotFoundError: pass
        except Exception as error: log(f'cleanup_rmdir_error={error!r}')
