#!/usr/bin/env python3
import os,pathlib,subprocess,time,sys
from datetime import datetime,timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/upload-gates-retry-residual')
LOCK=pathlib.Path('/tmp/dsh55-runtime-lock')
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(msg):
 with (ART/'lock-wait.log').open('a') as f: f.write(f'{utc()} {msg}\n')
end=time.time()+1500
last=0
while time.time()<end:
 try:
  os.mkdir(LOCK)
  (LOCK/'owner').write_text(f'lane=upload-gates-retry-residual\npid={os.getpid()}\nacquired={utc()}\n')
  (LOCK/'pid').write_text(str(os.getpid())+'\n')
  log('acquired atomic mkdir')
  env=os.environ.copy(); env['DSH55_LOCK_ALREADY_HELD']='1'
  cp=subprocess.run(['python3',str(ART/'driver/runtime_smoke.py')],stdout=(ART/'logs/runtime-wrapper.stdout.log').open('a'),stderr=(ART/'logs/runtime-wrapper.stderr.log').open('a'),env=env)
  (ART/'runtime-wrapper.exitcode').write_text(str(cp.returncode)+'\n')
  sys.exit(cp.returncode)
 except FileExistsError:
  if time.time()-last>=2:
   try: owner=(LOCK/'owner').read_text(errors='replace').replace('\n',' ')
   except Exception as e: owner=f'owner unreadable {e}'
   log('locked: '+owner); last=time.time()
  time.sleep(.05)
log('timed out waiting for lock')
(ART/'runtime-wrapper.exitcode').write_text('75\n')
sys.exit(75)
