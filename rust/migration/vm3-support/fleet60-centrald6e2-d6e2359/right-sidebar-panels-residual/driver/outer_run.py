#!/usr/bin/env python3
"""Hold the mandated fleet60 runtime lock across both right-sidebar probes."""
import json,os,pathlib,shutil,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-panels-residual')
D=ART/'driver'; LOGS=ART/'logs'; LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
OUTER=LOGS/'outer-lock.jsonl'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
 LOGS.mkdir(parents=True,exist_ok=True)
 with OUTER.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(script,stdout_name,stderr_name,exit_name):
 with (LOGS/stdout_name).open('wb') as out, (LOGS/stderr_name).open('wb') as err:
  r=subprocess.run(['python3',str(D/script)],stdout=out,stderr=err)
 (LOGS/exit_name).write_text(str(r.returncode)+'\n')
 log('inner_exit',script=script,exit=r.returncode)
 return r.returncode
if OUTER.exists(): OUTER.unlink()
acquired=False; start=time.time(); last=0
log('outer_lock_wait_begin')
while not acquired and time.time()-start<1500:
 try:
  LOCK.mkdir(); acquired=True; break
 except FileExistsError:
  # Cooperatively recover only a lock that is demonstrably stale: no owner file
  # plus a dead numeric pid, never a live lane's lock. Recovery is logged.
  try:
   pidtxt=(LOCK/'pid').read_text().strip() if (LOCK/'pid').exists() else ''
   has_owner=(LOCK/'owner').exists()
   alive=False
   if pidtxt.isdigit():
    try: os.kill(int(pidtxt),0); alive=True
    except OSError: alive=False
   if pidtxt.isdigit() and not alive and not has_owner:
    log('outer_dead_unowned_lock_recovery',pid=pidtxt)
    try:(LOCK/'pid').unlink()
    except FileNotFoundError:pass
    try: LOCK.rmdir()
    except FileNotFoundError:pass
    continue
  except Exception:
   pass
  elapsed=time.time()-start
  if elapsed-last>=30:
   try: owner=(LOCK/'owner').read_text().replace('\n','; ')
   except Exception: owner='unreadable'
   log('outer_lock_waiting',elapsed_seconds=round(elapsed,1),owner=owner); last=elapsed
  time.sleep(.001)
if not acquired:
 raise SystemExit('runtime blocked: /tmp/dsh60-runtime-lock timeout')
(LOCK/'owner').write_text(f'lane=right-sidebar-panels-residual\npid={os.getpid()}\nacquired_at={utc()}\n')
(LOCK/'pid').write_text(str(os.getpid()))
log('outer_lock_acquired',wait_seconds=round(time.time()-start,2))
summary={'lane':'right-sidebar-panels-residual-outer','lock':str(LOCK),'pid':os.getpid(),'acquired_at':utc()}
try:
 summary['full_exit']=run('runtime_validate_inner.py','runtime-driver.stdout.log','runtime-driver.stderr.log','runtime-driver.exitcode')
 if summary['full_exit']==0:
  r=subprocess.run(['python3',str(D/'postprocess_crops.py')],text=True,capture_output=True)
  (LOGS/'postprocess.stdout.log').write_text(r.stdout); (LOGS/'postprocess.stderr.log').write_text(r.stderr); (LOGS/'postprocess.exitcode').write_text(str(r.returncode)+'\n')
  summary['postprocess_exit']=r.returncode
 summary['quick_exit']=run('quick_more_terminal_probe_inner.py','runtime-quick.stdout.log','runtime-quick.stderr.log','runtime-quick.exitcode')
 if summary['quick_exit']==0:
  r=subprocess.run(['python3',str(D/'postprocess_quick_crops.py')],text=True,capture_output=True)
  (LOGS/'postprocess-quick.stdout.log').write_text(r.stdout); (LOGS/'postprocess-quick.stderr.log').write_text(r.stderr); (LOGS/'postprocess-quick.exitcode').write_text(str(r.returncode)+'\n')
  summary['postprocess_quick_exit']=r.returncode
finally:
 for inner in ['/tmp/dsh60-runtime-lock-inner-full-rsp','/tmp/dsh60-runtime-lock-inner-quick-rsp']:
  shutil.rmtree(inner,ignore_errors=True)
 try:
  for n in ['owner','pid']:
   try:(LOCK/n).unlink()
   except FileNotFoundError:pass
  LOCK.rmdir(); summary['lock_released_at']=utc(); log('outer_lock_released')
 except Exception as exc: summary['lock_release_error']=str(exc); log('outer_lock_release_error',error=str(exc))
 summary['finished_at']=utc(); (ART/'runtime-outer-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True))
print(json.dumps(summary,sort_keys=True))
