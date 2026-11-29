#!/usr/bin/env python3
import json,os,subprocess,sys,time
from datetime import datetime,timezone
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/bash-jobs-lifecycle-residual')
LOCK=Path('/tmp/dsh58-runtime-lock')
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
pid=os.getpid(); acquired=False; started=time.time()
while time.time()-started<1800:
 try:
  os.mkdir(LOCK); acquired=True; break
 except FileExistsError: time.sleep(.2)
if not acquired:
 print(json.dumps({'status':'lock-timeout'})); sys.exit(2)
(LOCK/'owner').write_text(f'lane=bash-jobs-lifecycle-residual fleet58 desktop-rerun\npid={pid}\nacquired_at={utc()}\n')
times={'lock_acquired_at':utc(),'pid':pid}
try:
 times['desktop_probe_launch_at']=utc()
 cp=subprocess.run(['python3',str(ART/'desktop_lifecycle_probe.py')],capture_output=True,text=True,timeout=240)
 times['desktop_probe_exit_at']=utc(); times['desktop_probe_exit_code']=cp.returncode
 (ART/'desktop-rerun.stdout').write_text(cp.stdout); (ART/'desktop-rerun.stderr').write_text(cp.stderr)
 # re-run the analyzer from runtime_probe_runner against the fresh result
 ns={}
 exec((ART/'runtime_probe_runner.py').read_text().split("def main():")[0],ns)
 result=json.loads((ART/'desktop-lifecycle-result.json').read_text())
 ns['analyze_desktop'](result)
 status='completed' if cp.returncode==0 else 'error'
finally:
 times['lock_released_at']=utc()
 (ART/'desktop-only-run.json').write_text(json.dumps({'status':status,'times':times},indent=2)+'\n')
 try:
  owner=(LOCK/'owner').read_text()
  if f'pid={pid}' in owner:
   (LOCK/'owner').unlink(missing_ok=True); LOCK.rmdir()
 except Exception as e: (ART/'desktop-only-lock-error.txt').write_text(repr(e))
sys.exit(0 if status=='completed' else 1)
