#!/usr/bin/env python3
import hashlib,json,os,pathlib,shutil,signal,subprocess,time
from datetime import datetime,timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/right-sidebar-panels-residual')
TMP=pathlib.Path('/tmp/dsh52-right-sidebar-panels-runtime')
GUI=OUT/'driver/macgui.py'; ACTIONS=OUT/'logs/runtime-actions.jsonl'; SUMMARY=OUT/'runtime-summary.json'
LOCK=pathlib.Path('/tmp/dsh52-runtime-lock')
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    log('gui',args=list(map(str,args)),returncode=r.returncode,stderr=r.stderr.strip()[:300])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('()')
    vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
    log('window_metrics',x=vals[0],y=vals[1],width=vals[2],height=vals[3])
    return vals
def shot(name,pid=None):
    path=OUT/'screenshots'/name; path.parent.mkdir(parents=True,exist_ok=True)
    wid=''
    if pid:
        found=run(['swift',str(OUT/'driver/find-window.swift'),str(pid)],timeout=10)
        wid=(found.stdout.split('|') or [''])[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(path)],check=True)
    else: gui('shot',path)
    data=path.read_bytes(); entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window_id':wid}
    log('screenshot',**entry); return entry
def verify():
    m=json.loads(pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json').read_text())
    out={}; ok=m.get('candidate_commit')=='c9ff5b7565c004d124b2c523119c712b01256938'
    for name in ('dsh','dsh-gpui'):
        p=pathlib.Path('/Users/devin/dsh-fleet52-runtime')/name; data=p.read_bytes(); sha=hashlib.sha256(data).hexdigest()
        exp=m['files'][name]; good=sha==exp['sha256'] and len(data)==exp['size']; ok=ok and good
        out[name]={'path':str(p),'sha256':sha,'size':len(data),'manifest_sha256':exp['sha256'],'manifest_size':exp['size'],'verified':good}
    return m,out,ok
def prepare():
    if TMP.exists(): shutil.rmtree(TMP,ignore_errors=True)
    for d in ('home','instance','user-data','workspace','project/desktop-backend/workspace/records','runtime'): (TMP/d).mkdir(parents=True,exist_ok=True)
    shared=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    used=False
    if (shared/'.dsh-payload-complete.json').exists():
        parent=TMP/'home/legacy-plugin-payload'; parent.mkdir(parents=True,exist_ok=True); os.symlink(shared,parent/shared.name); used=True
    shutil.copy2(OUT/'driver/seed-settings.json',TMP/'project/desktop-backend/settings.json')
    wid='22222222-3333-4333-8444-666666666666'; now=utc()
    (TMP/'project/desktop-backend/workspace/records'/f'{wid}.json').write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'right-sidebar-panels-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
    return used
def cleanup(root):
    try: os.killpg(os.getpgid(root),signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    ps=run(['ps','-axo','pid=,args=']).stdout.splitlines(); needle=str(TMP)
    for line in ps:
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    m,ver,ok=verify(); summary={'candidate_commit':m.get('candidate_commit'),'binary_built_at':m.get('built_at'),'binary_verification':ver,'verified':ok,'static_only':False}
    if not ok: raise SystemExit('binary verification failed')
    acquired=False; wait0=time.time()
    while time.time()-wait0<900:
        try: LOCK.mkdir(); acquired=True; break
        except FileExistsError: time.sleep(0.01)
    if not acquired:
        summary['runtime_status']='blocked_lock_timeout'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); raise SystemExit(90)
    (LOCK/'owner').write_text(f'lane=right-sidebar-panels-residual\npid={os.getpid()}\nacquired={utc()}\n')
    log('ui_lock_acquired',wait_seconds=round(time.time()-wait0,3))
    payload=prepare(); proc=None; shots=[]
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_HOST':'/Users/devin/dsh-fleet52-runtime/dsh','HOME':str(TMP/'home')})
        if payload:
            env.pop('DSH_RUNTIME_DIR',None)
        else:
            (TMP/'runtime/package.json').write_text('{"name":"dsh52-right-sidebar-runtime-probe","private":true,"dependencies":{}}\n')
            env['DSH_RUNTIME_DIR']=str(TMP/'runtime')
        out=(OUT/'logs/dsh-gpui.stdout.log').open('wb'); err=(OUT/'logs/dsh-gpui.stderr.log').open('wb')
        launch_at=utc(); proc=subprocess.Popen(['/Users/devin/dsh-fleet52-runtime/dsh-gpui'],cwd=str(TMP/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        summary.update({'launched_at':launch_at,'pid':proc.pid,'shared_legacy_payload_cache':payload})
        log('launch',pid=proc.pid,binary='/Users/devin/dsh-fleet52-runtime/dsh-gpui',binary_built_at=m.get('built_at'))
        time.sleep(8)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        # Dismiss first-run notice if present and open the seeded/new session.
        for _ in range(2): gui('key',48); time.sleep(.3); gui('key',36); time.sleep(.5)
        time.sleep(12); x,y,w,h=metrics(proc.pid)
        gui('click',x+118,y+113); time.sleep(.4); gui('click',x+118,y+113); time.sleep(7)
        shots.append(shot('01-session-before-guide.png',proc.pid))
        gui('key',38,'command down'); time.sleep(1.6)
        shots.append(shot('02-start-guide.png',proc.pid))
        x,y,w,h=metrics(proc.pid)
        # Shell chevron at the right end of the New terminal card title row.
        gui('click',x+w-166,round(y+h*.522)); time.sleep(1.2)
        shots.append(shot('03-shell-menu.png',proc.pid))
        # Direct terminal.new shortcut. Wait long enough for a fresh owner attachment to become writable.
        gui('key',50,'control down'); time.sleep(5)
        shots.append(shot('04-terminal-after-owner-wait.png',proc.pid))
        x,y,w,h=metrics(proc.pid); gui('click',x+w-300,y+95); time.sleep(.2)
        log('type',text='echo RSP52_SHELL_OK')
        gui('type','echo RSP52_SHELL_OK'); gui('key',36); time.sleep(1.4)
        shots.append(shot('05-shell-prompt-echo.png',proc.pid))
        summary['screenshots']=shots; summary['runtime_status']='completed'
    except Exception as e:
        summary['runtime_status']='drive_error'; summary['drive_error']=str(e); log('drive_error',error=str(e))
    finally:
        if proc:
            try: gui('activate',proc.pid); gui('key',12,'command down')
            except Exception: pass
            time.sleep(1.2)
            if proc.poll() is None: cleanup(proc.pid)
        for p in (OUT/'logs/dsh-gpui.stdout.log',OUT/'logs/dsh-gpui.stderr.log'):
            if p.exists() and p.stat().st_size>180000: p.write_bytes(b'[truncated]\n'+p.read_bytes()[-180000:])
        shutil.rmtree(TMP,ignore_errors=True)
        summary['finished_at']=utc(); summary['process_exit']=proc.poll() if proc else None; summary['runtime_state_removed']=not TMP.exists(); summary['screenshots']=shots
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        try: (LOCK/'owner').unlink()
        except FileNotFoundError: pass
        try: LOCK.rmdir(); log('ui_lock_released')
        except Exception as e: log('lock_release_error',error=str(e))
    print(json.dumps(summary,sort_keys=True))
if __name__=='__main__': main()
