#!/usr/bin/env python3
"""Atomic fleet50 runtime-lock acquisition for memory-base-light.

Uses in-process os.mkdir retries because external `mkdir` shell loops are too
slow to be fair against other serialized lanes. Never removes another owner.
"""
import datetime, os, subprocess, sys, time
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light')
LOCK=Path('/tmp/dsh50-runtime-lock')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'

def utc():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec='milliseconds').replace('+00:00','Z')

def log(line):
    with open(ART/'lock-wait.log','a') as f: f.write(f'{utc()} {line}\n')
    with open(ART/'timestamps.log','a') as f: f.write(f'{utc()} {line}\n')

def run(cmd, stdout=None, stderr=None):
    return subprocess.run(cmd, stdout=stdout, stderr=stderr).returncode

def verify(stage):
    with open(ART/f'validate-manifest-{stage}.stdout.json','w') as out, open(ART/f'validate-manifest-{stage}.stderr.log','w') as err:
        rc=run(['python3',str(ART/'validate_manifest.py')],out,err)
    if rc: raise RuntimeError(f'{stage} manifest verification failed rc={rc}')
    head=subprocess.check_output(['git','-C','/Users/devin/dsh-central-baea','rev-parse','HEAD'],text=True).strip()
    status=subprocess.check_output(['git','-C','/Users/devin/dsh-central-baea','status','--short'],text=True)
    (ART/'runtime-worktree-verification.txt').write_text(f'verified_head={head}\nstatus_short\n{status}')
    if head != COMMIT: raise RuntimeError(f'runtime source worktree head mismatch: {head}')

def owner_is_ours():
    try: return (LOCK/'owner').read_text().startswith('lane=memory-base-light')
    except OSError: return False

def main():
    (ART/'lock-wait.log').write_text('')
    verify('initial')
    acquired=False
    while not acquired:
        try:
            os.mkdir(LOCK)
            acquired=True
        except FileExistsError:
            time.sleep(0.0005)
        except OSError as exc:
            time.sleep(0.005)
    try:
        (LOCK/'owner').write_text(f'lane=memory-base-light\npid={os.getpid()}\nacquired={utc()}\n')
        (LOCK/'pid').write_text(str(os.getpid()))
        time.sleep(0.05)
        if not owner_is_ours():
            raise RuntimeError('lock ownership verification failed')
        log(f'lock acquired pid={os.getpid()}')
        verify('final')
        rc=subprocess.run(['bash',str(ART/'run-validation.sh')],cwd='/Users/devin/dsh-central-baea').returncode
    except BaseException as exc:
        log(f'acquire/run exception {exc!r}')
        rc=97
    finally:
        if owner_is_ours():
            try: (LOCK/'owner').unlink()
            except OSError: pass
            try: (LOCK/'pid').unlink()
            except OSError: pass
            try: LOCK.rmdir()
            except OSError: pass
            log(f'lock released rc={rc}')
        else:
            log(f'lock was not ours at release time; left untouched rc={rc}')
    return rc
if __name__=='__main__': sys.exit(main())
