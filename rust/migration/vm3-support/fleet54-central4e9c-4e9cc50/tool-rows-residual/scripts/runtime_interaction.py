#!/usr/bin/env python3
"""fleet54 exact-candidate runtime smoke; holds /tmp/dsh54-runtime-lock only while the app tree is alive."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/tool-rows-residual')
ROOT=pathlib.Path('/tmp/dsh54-tool-rows-runtime')
HOME=ROOT/'home'; INSTANCE=ROOT/'instance'; USERDATA=ROOT/'user-data'; WORKSPACE=ROOT/'workspace'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
LOCK=pathlib.Path('/tmp/dsh54-runtime-lock')
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
 p=ART/'logs/runtime-actions.jsonl'; p.parent.mkdir(parents=True,exist_ok=True)
 with p.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def verify():
 m=json.loads(MANIFEST.read_text()); rec=m['files']['dsh-gpui']; bin=pathlib.Path('/Users/devin/dsh-fleet54-runtime/dsh-gpui')
 if not bin.exists(): bin=pathlib.Path(m['target_dir'])/'dsh-gpui'
 data=bin.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=bin.stat()
 out={'candidate_commit':m.get('candidate_commit'),'candidate_commit_matches':m.get('candidate_commit')==COMMIT,'binary':str(bin),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size':st.st_size,'size_matches':st.st_size==rec['size'],'mtime':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat(),'manifest_mtime':rec.get('mtime'),'binary_built_at':m.get('built_at'),'verified_at':utc()}
 if not (out['candidate_commit_matches'] and out['sha256_matches'] and out['size_matches']): raise SystemExit('stale binary '+json.dumps(out))
 return m,bin,out
def acquire():
 start=time.time(); last_log=0.0; last_existing=None
 while True:
  if time.time()-start > 900:
   log('runtime_lock_timeout', waited_seconds=time.time()-start)
   raise SystemExit(2)
  try:
   os.mkdir(LOCK); owner=f'lane=tool-rows-residual\npid={os.getpid()}\nacquired={utc()}\n'; (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid())); log('runtime_lock_acquired',owner=owner); return
  except FileExistsError:
   try: existing=(LOCK/'owner').read_text()
   except Exception: existing='unreadable'
   now=time.time()
   if existing != last_existing or now-last_log >= 30:
    log('runtime_lock_wait',existing=existing); last_log=now; last_existing=existing
   time.sleep(.005)
def release():
 try: (LOCK/'pid').unlink()
 except FileNotFoundError: pass
 try: (LOCK/'owner').unlink()
 except FileNotFoundError: pass
 try: LOCK.rmdir(); log('runtime_lock_released')
 except Exception as e: log('runtime_lock_release_error',error=str(e))
def screenshot(name):
 p=ART/'screenshots'/name; subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True)
 log('screenshot',file=str(p.relative_to(ART)),sha256=hashlib.sha256(p.read_bytes()).hexdigest(),bytes=p.stat().st_size,captured_at=utc())
def main():
 if ROOT.exists(): shutil.rmtree(ROOT)
 for p in [HOME,INSTANCE,USERDATA,WORKSPACE]: p.mkdir(parents=True,exist_ok=True)
 seed=subprocess.run(['python3',str(ART/'scripts/seed_runtime.py')],text=True,capture_output=True)
 (ART/'logs/seed.stdout.log').write_text(seed.stdout); (ART/'logs/seed.stderr.log').write_text(seed.stderr)
 m,bin,ver=verify(); log('binary_verified',**ver)
 acquire(); proc=None
 try:
  env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA)})
  stdout=(ROOT/'dsh-gpui.stdout.log').open('wb'); stderr=(ROOT/'dsh-gpui.stderr.log').open('wb')
  launched=utc(); proc=subprocess.Popen([str(bin)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
  log('launch',pid=proc.pid,binary=str(bin),launched_at=launched,binary_built_at=m.get('built_at'))
  deadline=time.time()+35; ready=False
  while time.time()<deadline and proc.poll() is None:
   txt=(ROOT/'dsh-gpui.stderr.log').read_text(errors='replace') if (ROOT/'dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt: ready=True; break
   time.sleep(.25)
  time.sleep(1.5)
  log('backend_ready',ready=ready,exit=proc.poll(),observed_at=utc())
  try: subprocess.run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],capture_output=True,timeout=4)
  except Exception as e: log('activate_error',error=str(e))
  screenshot('00-launch.png')
  try:
   wid=subprocess.run(['swift',str(ART/'scripts/winid.swift'),str(proc.pid)],text=True,capture_output=True,timeout=8)
   (ART/'logs/window-ids.txt').write_text(wid.stdout+wid.stderr); log('window_ids',output=wid.stdout.strip())
  except Exception as e: log('window_ids_error',error=str(e))
  try:
   subprocess.run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],capture_output=True,timeout=4)
   metrics=subprocess.run(['python3',str(ART/'scripts/macgui.py'),'metrics',str(proc.pid)],text=True,capture_output=True,timeout=4)
   x,y,w,h=map(int,metrics.stdout.strip().strip('()').split(','))
   log('window_metrics',x=x,y=y,w=w,h=h)
   clicks=[('first-session-row',x+round(w*.105),y+round(h*.405)),('second-session-row',x+round(w*.105),y+round(h*.438))]
   for label,cx,cy in clicks:
    subprocess.run(['python3',str(ART/'scripts/macgui.py'),'click',str(cx),str(cy)],capture_output=True,timeout=4)
    log('click',label=label,x=cx,y=cy,rx=(cx-x)/w,ry=(cy-y)/h)
    time.sleep(4)
    screenshot('02-'+label+'.png')
  except Exception as e: log('interaction_error',error=repr(e))
  (ART/'logs/runtime-summary.json').write_text(json.dumps({'status':'launched-interaction-probe' if ready else 'launch-incomplete','binary_built_at':m.get('built_at'),'launched_at':launched,'backend_ready':ready,'exit':proc.poll(),'lock':str(LOCK),'note':'serialized launch plus seeded-session row clicks; transcript row verdicts remain static-mechanical unless screenshots document hydration','observed_at':utc()},indent=2))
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
  # remove bulky isolated runtime state after copying small logs; artifacts never receive it
  shutil.rmtree(ROOT,ignore_errors=True)
if __name__=='__main__': main()
