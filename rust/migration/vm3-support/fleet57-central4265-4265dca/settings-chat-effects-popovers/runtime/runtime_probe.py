#!/usr/bin/env python3
"""Lightweight exact-binary GUI probe. Acquires /tmp/dsh57-runtime-lock with mkdir before launch and releases it after cleanup."""
import json, os, pathlib, subprocess, time, hashlib, shutil, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/settings-chat-effects-popovers')
RUN=pathlib.Path('/tmp/dsh57-settings-chat-effects-runtime')
BIN='/tmp/dshcentralrel-target/release/dsh-gpui'
MAC=ART/'runtime'/'macgui.py'
LOGD=ART/'logs'; SHOTD=ART/'screenshots'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock')
LANE='settings-chat-effects-popovers'

def acquire_lock(timeout_s=900):
    started=time.time(); attempts=0
    while True:
        attempts += 1
        try:
            LOCK.mkdir()
            (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired_at={utc()}\n')
            (LOCK/'pid').write_text(str(os.getpid()))
            return {'acquired':True,'attempts':attempts,'acquired_at':utc(),'waited_seconds':round(time.time()-started,3),'pid':os.getpid()}
        except FileExistsError:
            if time.time()-started >= timeout_s:
                owner=''
                try: owner=(LOCK/'owner').read_text(errors='replace')
                except Exception as e: owner=f'<unreadable: {e!r}>'
                return {'acquired':False,'attempts':attempts,'timed_out_at':utc(),'waited_seconds':round(time.time()-started,3),'owner':owner}
            time.sleep(1.0)

def release_lock():
    try:
        for name in ['owner','pid']:
            try: (LOCK/name).unlink()
            except FileNotFoundError: pass
        LOCK.rmdir(); return True
    except Exception:
        return False

def shasum(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def mac(*args):
 r=subprocess.run(['python3',str(MAC),*map(str,args)],text=True,capture_output=True)
 return {'args':list(map(str,args)),'returncode':r.returncode,'stdout':r.stdout.strip(),'stderr':r.stderr.strip()}
def shot(name):
 p=SHOTD/name
 r=mac('shot',p)
 return {'file':f'screenshots/{name}','time':utc(),'sha256':shasum(p) if p.exists() else None,'bytes':p.stat().st_size if p.exists() else 0,'capture':r}

def main():
 lockinfo=acquire_lock()
 (ART/'runtime'/'lock-acquisition.json').write_text(json.dumps(lockinfo,indent=1))
 if not lockinfo.get('acquired'):
  print(json.dumps({'status':'lock-blocked','lock':lockinfo})); return
 obs={'generated_at':utc(),'runtime_status':'started','lock':lockinfo,'binary':BIN,'binary_sha256':shasum(BIN),'interactions':[],'screenshots':[],'errors':[]}
 if RUN.exists(): shutil.rmtree(RUN)
 for d in ['home','instance','project','user-data','runtime','workspace']: (RUN/d).mkdir(parents=True,exist_ok=True)
 env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.pop('DSH_RUNTIME_DIR',None); env.update({
  'DSH_HOME':str(RUN/'home'),'HOME':str(RUN/'home'),
  'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(RUN/'project'),
  'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_RUNTIME_DIR':'/Users/devin/dsh-central-baea',
  'DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea',
 })
 LOGD.mkdir(exist_ok=True); SHOTD.mkdir(exist_ok=True)
 out=open(LOGD/'dsh-gpui.stdout.log','w'); err=open(LOGD/'dsh-gpui.stderr.log','w')
 launch_at=utc(); proc=subprocess.Popen([BIN],cwd=str(RUN/'workspace'),stdout=out,stderr=err,env=env,start_new_session=True)
 obs['launch_at']=launch_at; obs['pid']=proc.pid
 (ART/'runtime'/'launch.json').write_text(json.dumps({'launch_at':launch_at,'pid':proc.pid,'binary':BIN},indent=1))
 try:
  deadline=time.time()+15
  while time.time()<deadline:
   txt=(LOGD/'dsh-gpui.stderr.log').read_text(errors='replace') if (LOGD/'dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt or proc.poll() is not None:
    break
   time.sleep(.35)
  txt=(LOGD/'dsh-gpui.stderr.log').read_text(errors='replace') if (LOGD/'dsh-gpui.stderr.log').exists() else ''
  obs['backend_ready']='backend Ready' in txt
  obs['backend_wait_ended_at']=utc()
  obs['poll_after_backend_wait']=proc.poll()
  # exact-candidate settings/profile readiness trails backend Ready; give the shell a bounded settle window.
  time.sleep(5)
  for cmd in [('activate',proc.pid),('metrics',proc.pid)]:
   r=mac(*cmd); obs['interactions'].append(r)
   if cmd[0]=='metrics': obs['window_metrics']=r.get('stdout')
  (ART/'runtime'/'window-metrics.txt').write_text(str(obs.get('window_metrics','')))
  mac('click',800,600); time.sleep(.4)
  obs['screenshots'].append(shot('00-initial.png'))
  r=mac('key',43,'command down'); obs['interactions'].append(r); time.sleep(1.2)
  obs['screenshots'].append(shot('01-settings-open.png'))
  # Scroll through Settings General to corroborate grouping/order.
  for name in ['02-settings-scrolled.png','03-settings-scrolled-more.png']:
   r=mac('scroll',900,700,-120); obs['interactions'].append(r); time.sleep(.7)
   obs['screenshots'].append(shot(name))
  # Scroll once more; the candidate needs the lower interaction section in view for the Enter selector probe.
  r=mac('scroll',900,700,-160); obs['interactions'].append(r); time.sleep(.7)
  obs['screenshots'].append(shot('04-interaction-settings.png'))
  r=mac('click',1114,586); obs['interactions'].append(r); time.sleep(.7)
  obs['screenshots'].append(shot('05-enter-menu-open.png'))
  r=mac('key',125); obs['interactions'].append(r); time.sleep(.5)
  obs['screenshots'].append(shot('06-enter-menu-after-down.png'))
  r=mac('key',36); obs['interactions'].append(r); time.sleep(.6)
  obs['screenshots'].append(shot('07-enter-menu-after-enter.png'))
  if len(obs['screenshots'])>=7:
   a=obs['screenshots'][-3].get('sha256'); b=obs['screenshots'][-2].get('sha256')
   obs['enter_down_visual_change']=a!=b
  obs['runtime_status']='completed'
 except Exception as e:
  obs['runtime_status']='error'; obs['errors'].append(repr(e))
 finally:
  cleanup={'pid':proc.pid,'term_at':utc()}
  try:
   if proc.poll() is None:
    try: os.killpg(proc.pid, signal.SIGTERM)
    except Exception: proc.terminate()
    time.sleep(1.2)
   if proc.poll() is None:
    try: os.killpg(proc.pid, signal.SIGKILL)
    except Exception: proc.kill()
    time.sleep(.4)
   cleanup['final_poll']=proc.poll(); cleanup['process_terminated']=proc.poll() is not None
  except Exception as e:
   cleanup['error']=repr(e)
  try: shutil.rmtree(RUN); cleanup['temporary_profile_removed']=True
  except Exception as e: cleanup['temporary_profile_removed']=False; cleanup['cleanup_error']=repr(e)
  cleanup['finished_at']=utc(); cleanup['lock_released']=release_lock(); obs['cleanup']=cleanup
  (ART/'runtime'/'cleanup.json').write_text(json.dumps(cleanup,indent=1))
  out.close(); err.close()
  obs['generated_at']=utc()
  (ART/'runtime'/'runtime-observations.json').write_text(json.dumps(obs,indent=1))
  print(json.dumps({'status':obs['runtime_status'],'pid':proc.pid,'screenshots':len(obs['screenshots']),'cleanup':cleanup}))
if __name__=='__main__': main()
