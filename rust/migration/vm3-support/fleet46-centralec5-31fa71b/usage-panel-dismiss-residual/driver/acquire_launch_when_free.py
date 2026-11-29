#!/usr/bin/env python3
import json, pathlib, subprocess, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/usage-panel-dismiss-residual')
CTL=ART/'driver/runtime_control.py'
LOG=ART/'logs/acquire-launch.log'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def note(s):
 with LOG.open('a') as f:f.write(json.dumps({'utc':utc(),'event':s})+'\n')
deadline=time.time()+1500
last_busy=None
while time.time()<deadline:
 r=subprocess.run(['python3',str(CTL),'acquire'],text=True,capture_output=True)
 if r.returncode==0:
  note('acquired:'+r.stdout.strip())
  r=subprocess.run(['python3',str(CTL),'launch'],text=True,capture_output=True)
  note('launch rc='+str(r.returncode)+' out='+r.stdout.strip()+' err='+r.stderr.strip())
  raise SystemExit(0 if r.returncode==0 else 2)
 busy=(r.stdout or r.stderr).strip()[:200]
 if busy != last_busy:
  note('busy:'+busy); last_busy=busy
 time.sleep(0.05)
note('timeout')
raise SystemExit(3)
