#!/usr/bin/env python3
# INNER PROBE ONLY: outer_run.py holds the mandated /tmp/dsh57-runtime-lock for the whole serialized interaction; this copy uses a private inert lock path only because the original probe script expects a lock object.
"""Short serialized exact-binary probe for the unobstructed guide More menu and delayed Cmd-T terminal."""
import hashlib,json,os,pathlib,shutil,signal,subprocess,time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/right-sidebar-panels-residual')
SHOTS=ART/'screenshots'; LOGS=ART/'logs'; DRIVER=ART/'driver'
TMP=pathlib.Path('/tmp/dsh57-right-sidebar-panels-quick-runtime')
LOCK=pathlib.Path('/tmp/dsh57-runtime-lock-inner-quick-rsp')
GUI=DRIVER/'macgui.py'; GUI_BIN=pathlib.Path('/Users/devin/dsh-fleet57-runtime/dsh-gpui'); HOST_BIN=pathlib.Path('/Users/devin/dsh-fleet57-runtime/dsh')
ACTIONS=LOGS/'runtime-actions-quick.jsonl'; SUMMARY=ART/'runtime-quick-summary.json'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
 with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
 r=run(['python3',str(GUI),*map(str,args)])
 if r.returncode: raise RuntimeError('gui {}: {}'.format(args,r.stderr.strip()))
 return r.stdout.strip()
def shot(name):
 p=SHOTS/name; gui('shot',p); data=p.read_bytes(); e={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc()}; log('screenshot',**e); return e
def crop_sig(png_path,x0,y0,x1,y1):
 out=pathlib.Path(str(png_path)+'.sig.png')
 subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(png_path),'-vf',f'crop={int(x1-x0)}:{int(y1-y0)}:{int(x0)}:{int(y0)},scale=16:16',str(out)],check=True)
 data=out.read_bytes(); out.unlink(missing_ok=True); return hashlib.sha256(data).hexdigest()
def metrics(pid): return tuple(int(float(v.strip().strip('()'))) for v in gui('metrics',pid).strip().strip('()').split(','))
def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
def click(x,y,name): log('click',name=name,x=round(float(x),1),y=round(float(y),1)); gui('click',x,y)
def prep():
 shutil.rmtree(TMP,ignore_errors=True)
 for rel in ['project/desktop-backend/workspace/records','home','instance','user-data','workspace']: (TMP/rel).mkdir(parents=True,exist_ok=True)
 shutil.copy2(DRIVER/'seed-settings.json',TMP/'project/desktop-backend/settings.json')
 wid='22222222-3333-4333-8444-666666666666'; now=utc(); workspace=(TMP/'workspace').resolve()
 (TMP/'project/desktop-backend/workspace/records'/(wid+'.json')).write_text(json.dumps({'path':str(workspace),'title':'right-sidebar-panels-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
 (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
 shared=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
 if (shared/'.dsh-payload-complete.json').exists():
  ph=TMP/'home/legacy-plugin-payload'; ph.mkdir(parents=True,exist_ok=True); os.symlink(shared,ph/shared.name)
  tools=shared.parent/'.build-tools'
  if tools.exists(): os.symlink(tools,ph/'.build-tools')
def cleanup(proc):
 if proc and proc.poll() is None:
  try: os.killpg(os.getpgid(proc.pid),signal.SIGTERM)
  except Exception: pass
  time.sleep(1.0)
 if proc and proc.poll() is None:
  try: os.killpg(os.getpgid(proc.pid),signal.SIGKILL)
  except Exception: pass
def main():
 if ACTIONS.exists(): ACTIONS.unlink()
 prep(); acquired=False; start=time.time(); last=0
 while not acquired and time.time()-start<900:
  try: LOCK.mkdir(); acquired=True; break
  except FileExistsError:
   if time.time()-start-last>=30:
    try: owner=(LOCK/'owner').read_text().replace('\n','; ')
    except Exception: owner='unreadable'
    log('ui_lock_waiting',elapsed_seconds=round(time.time()-start,1),owner=owner); last=time.time()-start
   time.sleep(.01)
 if not acquired: raise SystemExit('runtime blocked: lock timeout')
 (LOCK/'owner').write_text(f'lane=right-sidebar-panels-residual-quick\npid={os.getpid()}\nacquired_at={utc()}\n'); (LOCK/'pid').write_text(str(os.getpid()))
 log('ui_lock_acquired',wait_seconds=round(time.time()-start,2))
 env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.pop('DSH_RUNTIME_DIR',None)
 env.update({'HOME':str(TMP/'home'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_HOST':str(HOST_BIN),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
 out=(LOGS/'dsh-gpui-quick.stdout.log').open('wb'); errp=LOGS/'dsh-gpui-quick.stderr.log'; err=errp.open('wb')
 proc=subprocess.Popen([str(GUI_BIN)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=out,stderr=err,start_new_session=True)
 summary={'lane':'right-sidebar-panels-residual-quick','central_commit':'4265dcaee0524760e053106a80a1dab890e3831f','binary':str(GUI_BIN),'launched_at':utc(),'pid':proc.pid,'lock':{'path':str(LOCK),'owner_pid':os.getpid()}}
 shots=[]
 try:
  log('launch',pid=proc.pid)
  deadline=time.time()+60; ready=False
  while time.time()<deadline:
   if 'backend Ready' in (errp.read_text(errors='replace') if errp.exists() else ''): ready=True; break
   if proc.poll() is not None: break
   time.sleep(.3)
  summary['backend_ready']=ready; log('backend_ready',ready=ready,exit=proc.poll())
  gui('activate',proc.pid)
  time.sleep(5)
  x,y,w,h=metrics(proc.pid); summary['window_metrics']={'x':x,'y':y,'width':w,'height':h}
  before=TMP/'before.png'; after=TMP/'after.png'; opened=False
  for attempt in range(1,7):
   gui('shot',before); bs=crop_sig(before,x+w-576,y,x+w,y+h)
   key(38,'command down'); time.sleep(1.5); gui('shot',after); asig=crop_sig(after,x+w-576,y,x+w,y+h)
   log('dock_probe',attempt=attempt,changed=bs!=asig)
   if bs!=asig:
    shutil.copy2(after,SHOTS/'10-quick-start-guide.png'); data=(SHOTS/'10-quick-start-guide.png').read_bytes(); e={'file':'screenshots/10-quick-start-guide.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(),'attempt':attempt}; shots.append(e); log('screenshot',**e); opened=True; break
   time.sleep(2)
  for p in [before,after]:
   try:p.unlink()
   except FileNotFoundError:pass
  summary['guide_opened']=opened
  if opened:
   click(x+w-150,y+h*.62,'more-tools-card-unobstructed'); time.sleep(.9); shots.append(shot('11-quick-more-tools-menu.png'))
   click(x+w-650,y+350,'outside-menu-dismiss'); time.sleep(.4)
   key(50,'control down'); time.sleep(1.5); shots.append(shot('12-quick-first-terminal.png'))
   key(17,'command down'); time.sleep(5.0); shots.append(shot('13-quick-cmd-t-after-5s.png'))
  summary['screenshots']=shots
 except Exception as exc:
  summary['drive_error']=str(exc); log('drive_error',error=str(exc))
 finally:
  if proc and proc.poll() is None:
   try: gui('activate',proc.pid); gui('key',12,'command down'); time.sleep(1)
   except Exception: pass
  cleanup(proc)
  try: out.close(); err.close()
  except Exception: pass
  shutil.rmtree(TMP,ignore_errors=True)
  try:
   for n in ['owner','pid']:
    try:(LOCK/n).unlink()
    except FileNotFoundError:pass
   LOCK.rmdir(); summary['lock_released_at']=utc(); log('ui_lock_released')
  except Exception as exc: summary['lock_release_error']=str(exc)
  summary['finished_at']=utc(); summary['process_exit']=proc.poll() if proc else None; summary['runtime_state_removed']=not TMP.exists(); SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
  log('finish',exit=summary['process_exit'],runtime_state_removed=summary['runtime_state_removed'])
 print(json.dumps({'done':True,'guide_opened':summary.get('guide_opened'),'backend_ready':summary.get('backend_ready')},sort_keys=True))
if __name__=='__main__': main()
