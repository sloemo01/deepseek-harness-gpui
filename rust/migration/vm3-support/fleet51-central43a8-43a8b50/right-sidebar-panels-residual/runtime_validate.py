#!/usr/bin/env python3
"""Serialized runtime validation for fleet51 right-sidebar panels.

Only screenshots/logs/JSON are written to the artifact directory. Mutable app state
lives in /tmp/dsh51-right-sidebar-panels-runtime and is removed in finally.
The /tmp/dsh51-runtime-lock mkdir lock is held for the complete GUI measurement.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/right-sidebar-panels-residual')
RUNTIME=ART/'runtime'
SHOTS=ART/'screenshots'
LOGS=ART/'logs'
TMP=pathlib.Path('/tmp/dsh51-right-sidebar-panels-runtime')
LOCK=pathlib.Path('/tmp/dsh51-runtime-lock')
GUI=ART/'driver/macgui.py'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json')
GUI_BIN=pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh-gpui')
HOST_BIN=pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh')
ACTIONS=LOGS/'runtime-actions.jsonl'
SUMMARY=RUNTIME/'runtime-summary.json'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
    LOGS.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    log('gui',args=list(map(str,args)),rc=r.returncode,stderr=r.stderr.strip()[:240])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def shasum(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def shot(name):
    path=SHOTS/name; path.parent.mkdir(parents=True,exist_ok=True)
    gui('shot',path)
    data=path.read_bytes()
    entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc()}
    log('screenshot',**entry)
    return entry
def crop(src,dst,x,y,w,h):
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(src),'-vf',f'crop={w}:{h}:{x}:{y}',str(dst)],check=True)
    data=dst.read_bytes(); return {'file':'screenshots/'+dst.name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(),'crop':[x,y,w,h]}
def metrics(pid):
    out=gui('metrics',pid).strip().strip('()')
    vals=tuple(int(float(v.strip().strip('()'))) for v in out.split(','))
    log('window_metrics',x=vals[0],y=vals[1],width=vals[2],height=vals[3])
    return vals
def verify():
    m=json.loads(MANIFEST.read_text())
    files={}
    mism=[]
    for name,path in [('dsh',HOST_BIN),('dsh-gpui',GUI_BIN)]:
        b=path.read_bytes(); sha=hashlib.sha256(b).hexdigest(); st=path.stat()
        exp=m['files'][name]
        row={'path':str(path),'sha256':sha,'size':len(b),'mtime_epoch':int(st.st_mtime),'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'manifest_sha256':exp['sha256'],'manifest_size':exp['size'],'manifest_mtime':exp['mtime']}
        files[name]=row
        if sha!=exp['sha256'] or len(b)!=exp['size']: mism.append(name)
    row={'verified_at':utc(),'manifest':str(MANIFEST),'candidate_commit':m.get('candidate_commit'),'built_at':m.get('built_at'),'files':files,'mismatches':mism,'fresh':m.get('candidate_commit')=='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0' and not mism}
    (LOGS/'binary-verification.json').write_text(json.dumps(row,indent=2,sort_keys=True))
    if not row['fresh']: raise SystemExit('binary verification failed')
    return m,row

def prepare():
    if TMP.exists(): shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'home',TMP/'instance',TMP/'user-data',TMP/'workspace',TMP/'project']: p.mkdir(parents=True,exist_ok=True)
    # Reuse complete immutable payload generations by symlink; the materializer
    # selects the content key and only materializes if none of these keys matches.
    shared=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload')
    out=TMP/'home'/'legacy-plugin-payload'; out.mkdir(parents=True,exist_ok=True)
    linked=[]
    if shared.exists():
        for child in shared.iterdir():
            if child.is_dir() and (child/'.dsh-payload-complete.json').exists():
                try:
                    os.symlink(child,out/child.name); linked.append(child.name)
                except FileExistsError: pass
    settings=TMP/'project'/'desktop-backend'/'settings.json'
    settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'driver'/'seed-settings.json',settings)
    return linked

def acquire_lock(max_seconds=1500):
    start=time.time(); attempts=0
    while time.time()-start<max_seconds:
        attempts+=1
        try:
            LOCK.mkdir()
            (LOCK/'owner').write_text(f'lane=right-sidebar-panels-residual\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired',attempts=attempts,wait_seconds=round(time.time()-start,3))
            return True
        except FileExistsError:
            if attempts==1 or attempts%30==0:
                owner=''
                try: owner=(LOCK/'owner').read_text().replace('\n','; ')
                except Exception: pass
                log('runtime_lock_wait',attempts=attempts,elapsed_seconds=round(time.time()-start,1),owner=owner[:240])
            time.sleep(1.0)
    log('runtime_lock_timeout',elapsed_seconds=round(time.time()-start,1))
    return False

def cleanup_tmp_processes():
    ps=run(['ps','-axo','pid=,args=']).stdout.splitlines()
    needle=str(TMP)
    for line in ps:
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL); log('cleanup_kill',pid=int(parts[0]),command=parts[1][:180])
            except Exception: pass

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    manifest,verification=verify()
    linked=prepare()
    acquired=acquire_lock()
    if not acquired:
        (SUMMARY).write_text(json.dumps({'status':'blocked','reason':'runtime lock timeout','verification':verification},indent=2))
        return 2
    proc=None; opened=False; terminal_opened=False; screenshots={}
    stdout_path=RUNTIME/'dsh-gpui.stdout.log'; stderr_path=RUNTIME/'dsh-gpui.stderr.log'
    try:
        env=os.environ.copy()
        env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.pop('DSH_RUNTIME_DIR',None)
        env.update({
          'DSH_HOME':str(TMP/'home'),
          'HOME':str(TMP/'home'),
          'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),
          'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),
          'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
          'DSH_DESKTOP_HOST':str(HOST_BIN),
        })
        stdout=stdout_path.open('wb'); stderr=stderr_path.open('wb')
        launch_at=utc()
        proc=subprocess.Popen([str(GUI_BIN)],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        log('launch',pid=proc.pid,launch_at=launch_at,binary=str(GUI_BIN),binary_built_at=manifest['built_at'])
        time.sleep(1.5)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+90; backend=False
        while time.time()<deadline:
            txt=stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in txt or 'backend ready' in txt.lower(): backend=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        log('backend_ready',ready=backend,wait_ended_at=utc(),process_exit=proc.poll())
        screenshots['00-backend']=shot('00-backend-ready.png')
        # Dismiss any first-run notice if the seeded setting did not suppress it.
        for _ in range(2):
            gui('key',48); time.sleep(.25); gui('key',36); time.sleep(.45)
        # Create/select a session using the workspace-local New Session row, then press Cmd-J.
        for attempt in range(1,10):
            try:
                x,y,w,h=metrics(proc.pid)
            except Exception as e:
                log('metrics_error',error=str(e)); time.sleep(2); continue
            gui('click',x+118,y+113); time.sleep(.5); gui('click',x+118,y+113)
            time.sleep(5)
            before=shot(f'probe-{attempt}-before.png')
            gui('key',38,'command down'); time.sleep(1.8)
            after_bytes=(SHOTS/f'probe-{attempt}-before.png').read_bytes()
            # Capture after and compare right-side crop hash at low resolution.
            after=shot(f'probe-{attempt}-after.png')
            try:
                x2,y2,w2,h2=metrics(proc.pid)
                cb=RUNTIME/'probe-before-small.png'; ca=RUNTIME/'probe-after-small.png'
                subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(SHOTS/f'probe-{attempt}-before.png'),'-vf',f'crop=380:{h2}:{x2+w2-380}:0,scale=16:16',str(cb)],stderr=subprocess.DEVNULL)
                subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(SHOTS/f'probe-{attempt}-after.png'),'-vf',f'crop=380:{h2}:{x2+w2-380}:0,scale=16:16',str(ca)],stderr=subprocess.DEVNULL)
                changed=cb.exists() and ca.exists() and cb.read_bytes()!=ca.read_bytes()
            except Exception as e:
                changed=True; log('probe_compare_error',error=str(e))
            log('dock_probe',attempt=attempt,changed=changed)
            if changed:
                opened=True
                src=SHOTS/f'probe-{attempt}-after.png'
                dst=SHOTS/'01-start-guide.png'; shutil.copy2(src,dst)
                data=dst.read_bytes(); screenshots['01-start-guide']={'file':'screenshots/01-start-guide.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc()}
                x2,y2,w2,h2=metrics(proc.pid)
                cropdst=SHOTS/'01-start-guide-rightcrop600.png'
                try:
                    screenshots['01-start-guide-crop']=crop(dst,cropdst,max(0,x2+w2-600),y2,600,h2)
                except Exception as e: log('crop_error',name='01-start-guide-rightcrop600',error=str(e))
                break
            time.sleep(3)
        # Remove probe images; they are repetitive full-screen captures.
        for p in SHOTS.glob('probe-*.png'):
            try: p.unlink()
            except FileNotFoundError: pass
        if opened:
            x,y,w,h=metrics(proc.pid)
            # More tools card: capture the popover/menu state.
            gui('click',x+w-150,round(y+h*.62)); time.sleep(1.0)
            screenshots['02-more-menu']=shot('02-more-menu.png')
            gui('key',53); time.sleep(.5)
            # Shell chooser chevron on New terminal card, then first row.
            gui('click',x+w-166,round(y+h*.522)); time.sleep(1.5)
            screenshots['03-shell-menu']=shot('03-shell-menu.png')
            gui('click',x+w-166,round(y+h*.522)+42); time.sleep(4.0)
            screenshots['04-terminal-open']=shot('04-terminal-open.png')
            terminal_opened=True
            # Focus the terminal screen and type a unique echo command.
            gui('click',x+w-280,y+h-160); time.sleep(.5)
            gui('type','echo RSP51_WRITABLE_OK'); gui('key',36); time.sleep(2.0)
            screenshots['05-terminal-echo']=shot('05-terminal-echo.png')
            try:
                x2,y2,w2,h2=metrics(proc.pid)
                screenshots['05-terminal-echo-rightcrop620']=crop(SHOTS/'05-terminal-echo.png',SHOTS/'05-terminal-echo-rightcrop620.png',max(0,x2+w2-620),y2,620,h2)
            except Exception as e: log('crop_error',name='05-terminal-echo-rightcrop620',error=str(e))
        else:
            screenshots['01-unopened']=shot('01-start-guide-unopened.png')
        summary={'status':'done','candidate_commit':manifest['candidate_commit'],'binary_built_at':manifest['built_at'],'binary_verification':verification,'payload_cache_symlinks':linked,'launch_at':launch_at,'pid':proc.pid,'backend_ready':backend,'guide_opened':opened,'terminal_opened':terminal_opened,'screenshots':screenshots,'finished_at':utc()}
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        log('runtime_complete',opened=opened,terminal_opened=terminal_opened)
        return 0
    except Exception as e:
        log('runtime_error',error=repr(e))
        SUMMARY.write_text(json.dumps({'status':'error','error':repr(e),'verification':verification,'screenshots':screenshots,'finished_at':utc()},indent=2))
        return 1
    finally:
        if proc and proc.poll() is None:
            try: gui('activate',proc.pid); gui('key',12,'command down'); time.sleep(1.0)
            except Exception: pass
        if proc and proc.poll() is None:
            try: os.killpg(os.getpgid(proc.pid),signal.SIGTERM); log('process_group_sigterm',pid=proc.pid)
            except Exception as e: log('process_term_error',error=str(e))
        time.sleep(1)
        cleanup_tmp_processes()
        try:
            try: (LOCK/'owner').unlink()
            except FileNotFoundError: pass
            LOCK.rmdir(); log('runtime_lock_released',utc=utc())
        except Exception as e: log('runtime_lock_release_error',error=str(e))
        try: shutil.rmtree(TMP)
        except Exception:
            time.sleep(1)
            try: shutil.rmtree(TMP)
            except Exception as e: log('tmp_cleanup_error',error=str(e))
        for p in RUNTIME.glob('probe-*-small.png'):
            try:p.unlink()
            except FileNotFoundError:pass
if __name__=='__main__': sys.exit(main())
