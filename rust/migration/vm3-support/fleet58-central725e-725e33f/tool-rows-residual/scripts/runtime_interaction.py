#!/usr/bin/env python3
"""fleet58 exact-candidate runtime smoke; holds /tmp/dsh58-runtime-lock only while the app tree is alive."""
import hashlib, json, os, pathlib, re, shutil, signal, subprocess, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/tool-rows-residual')
ROOT=pathlib.Path('/tmp/dsh58-tool-rows-runtime')
HOME=ROOT/'home'; INSTANCE=ROOT/'instance'; USERDATA=ROOT/'user-data'; WORKSPACE=ROOT/'workspace'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet58-runtime/build-manifest.json')
LOCK=pathlib.Path('/tmp/dsh58-runtime-lock')
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
 p=ART/'logs/runtime-actions.jsonl'; p.parent.mkdir(parents=True,exist_ok=True)
 with p.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def gui(*args,check=False):
 r=subprocess.run(['python3',str(ART/'scripts/macgui.py'),*map(str,args)],text=True,capture_output=True)
 log('gui',args=list(map(str,args)),exit=r.returncode,stderr=r.stderr.strip()[:300])
 if check and r.returncode: raise RuntimeError(r.stderr.strip())
 return r.stdout.strip()
def verify():
 m=json.loads(MANIFEST.read_text()); rec=m['files']['dsh-gpui']; bin=pathlib.Path('/Users/devin/dsh-fleet58-runtime/dsh-gpui')
 data=bin.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=bin.stat()
 out={'candidate_commit':m.get('candidate_commit'),'candidate_commit_matches':m.get('candidate_commit')==COMMIT,'binary':str(bin),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size':st.st_size,'size_matches':st.st_size==rec['size'],'mtime':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat(),'manifest_mtime':rec.get('mtime'),'binary_built_at':m.get('built_at'),'verified_at':utc()}
 if not (out['candidate_commit_matches'] and out['sha256_matches'] and out['size_matches']): raise SystemExit('stale binary '+json.dumps(out))
 return m,bin,out
def acquire():
 start=time.time(); last=0
 while True:
  if time.time()-start > 900:
   log('runtime_lock_timeout', waited_seconds=time.time()-start); raise SystemExit(2)
  try:
   os.mkdir(LOCK); owner=f'lane=tool-rows-residual\npid={os.getpid()}\nacquired_at={utc()}\n'; (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid())); log('runtime_lock_acquired',owner=owner); return
  except FileExistsError:
   if time.time()-last>20:
    try: existing=(LOCK/'owner').read_text()
    except Exception: existing='unreadable'
    log('runtime_lock_wait',existing=existing); last=time.time()
   time.sleep(.2)
def release():
 for n in ['pid','owner']:
  try: (LOCK/n).unlink()
  except FileNotFoundError: pass
 try: LOCK.rmdir(); log('runtime_lock_released')
 except Exception as e: log('runtime_lock_release_error',error=str(e))
def window_id(pid):
 r=subprocess.run(['swift',str(ART/'scripts/winid.swift'),str(pid)],text=True,capture_output=True,timeout=8)
 (ART/'logs/window-ids.txt').write_text(r.stdout+r.stderr)
 line=(r.stdout.strip().splitlines() or [''])[0]
 m=re.match(r'(\d+)',line)
 return m.group(1) if m else ''
def screenshot(pid,name):
 p=ART/'screenshots'/name; wid=window_id(pid)
 if wid: subprocess.run(['/usr/sbin/screencapture','-x','-l',wid,str(p)],check=True)
 else: subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True)
 rec={'file':str(p.relative_to(ART)),'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'bytes':p.stat().st_size,'captured_at':utc(),'window_id':wid}
 log('screenshot',**rec); return rec
def metrics(pid):
 out=gui('metrics',pid,check=True).strip().strip('()')
 return tuple(int(float(x.strip())) for x in out.split(','))
def click_rel(pid,rx,ry,label,activation_pair=False):
 x,y,w,h=metrics(pid); cx=round(x+w*rx); cy=round(y+h*ry)
 log('click',label=label,x=cx,y=cy,rx=rx,ry=ry,activation_pair=activation_pair)
 gui('activate',pid)
 gui('click',cx,cy)
 if activation_pair:
  time.sleep(.25)
  gui('click',cx,cy)
def main():
 if ROOT.exists(): shutil.rmtree(ROOT)
 for p in [HOME,INSTANCE,USERDATA,WORKSPACE]: p.mkdir(parents=True,exist_ok=True)
 seed=subprocess.run(['python3',str(ART/'scripts/seed_runtime.py')],text=True,capture_output=True)
 (ART/'logs/seed.stdout.log').write_text(seed.stdout); (ART/'logs/seed.stderr.log').write_text(seed.stderr)
 m,bin,ver=verify(); log('binary_verified',**ver)
 acquire(); proc=None; shots=[]
 try:
  env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA)})
  stdout=(ROOT/'dsh-gpui.stdout.log').open('wb'); stderr=(ROOT/'dsh-gpui.stderr.log').open('wb')
  launched=utc(); proc=subprocess.Popen([str(bin)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
  log('launch',pid=proc.pid,binary=str(bin),launched_at=launched,binary_built_at=m.get('built_at'))
  deadline=time.time()+35; ready=False; ready_at=None
  while time.time()<deadline and proc.poll() is None:
   txt=(ROOT/'dsh-gpui.stderr.log').read_text(errors='replace') if (ROOT/'dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt: ready=True; ready_at=utc(); break
   time.sleep(.25)
  time.sleep(1.2)
  log('backend_ready',ready=ready,exit=proc.poll(),observed_at=ready_at or utc())
  gui('activate',proc.pid)
  shots.append(screenshot(proc.pid,'00-launch.png'))
  # Correct row coordinate established by fleet55 workspace-relaunch-autoselect: the nonblank row is at 45.8% height.
  click_rel(proc.pid,.105,.458,'seeded-session-row',activation_pair=True)
  time.sleep(6)
  shots.append(screenshot(proc.pid,'01-seeded-session-open.png'))
  # Completed-turn process row sits just above the composer in bottom-aligned transcript; open it.
  click_rel(proc.pid,.36,.755,'whole-turn-process-row')
  time.sleep(1.2)
  shots.append(screenshot(proc.pid,'02-after-turn-process-click.png'))
  # Probe a central row in the revealed activity area. This is corroborative visual interaction only;
  # exact-source checks own the parity verdicts.
  click_rel(proc.pid,.40,.57,'revealed-tool-row-probe')
  time.sleep(1.0)
  shots.append(screenshot(proc.pid,'03-after-tool-row-probe.png'))
  click_rel(proc.pid,.40,.66,'second-revealed-tool-row-probe')
  time.sleep(1.0)
  shots.append(screenshot(proc.pid,'04-after-second-tool-row-probe.png'))
  summary={'status':'launched-interaction-probe' if ready else 'launch-incomplete','binary_built_at':m.get('built_at'),'launched_at':launched,'backend_ready':ready,'backend_ready_at':ready_at,'exit':proc.poll(),'lock':str(LOCK),'screenshots':shots,'note':'fresh binary launch, seeded transcript open, process/tool row click probes; exact row verdicts remain static-mechanical where interaction hydration is ambiguous','observed_at':utc()}
  (ART/'logs/runtime-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
 finally:
  if proc:
   try: os.killpg(proc.pid,signal.SIGTERM)
   except ProcessLookupError: pass
   except Exception as e: log('sigterm_error',error=str(e))
   deadline=time.time()+5
   while time.time()<deadline and proc.poll() is None: time.sleep(.2)
   if proc.poll() is None:
    try: os.killpg(proc.pid,signal.SIGKILL)
    except Exception: pass
   log('process_tree_finished',pid=proc.pid,exit=proc.poll(),finished_at=utc())
  for name in ['dsh-gpui.stdout.log','dsh-gpui.stderr.log']:
   src=ROOT/name
   if src.exists(): shutil.copyfile(src,ART/'logs'/name)
  release()
  shutil.rmtree(ROOT,ignore_errors=True)
  log('temp_state_removed',path=str(ROOT))
if __name__=='__main__': main()
