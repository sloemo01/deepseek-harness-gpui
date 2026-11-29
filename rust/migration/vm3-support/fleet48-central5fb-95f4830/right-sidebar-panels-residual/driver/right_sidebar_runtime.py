#!/usr/bin/env python3
"""Evidence-only fleet48 right-sidebar runtime driver. Mutable state is /tmp-only."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time
from datetime import datetime, timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/right-sidebar-panels-residual')
TMP=pathlib.Path('/tmp/dsh48-right-sidebar-panels-runtime')
ROOT=pathlib.Path('/Users/devin/dsh-fleet48-runtime')
MANIFEST=ROOT/'build-manifest.json'
GUI=OUT/'driver/macgui.py'
ACTIONS=OUT/'logs/runtime-actions.jsonl'
SUMMARY=OUT/'runtime-summary.json'
COMMIT='95f4830e7a686e3877023d3e25579d64674e42f2'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def verify():
    m=json.loads(MANIFEST.read_text()); out={'candidate_commit':m.get('candidate_commit'),'central_commit':m.get('central_commit'),'built_at':m.get('built_at'),'binaries':{}}
    ok=m.get('candidate_commit')==COMMIT
    for name in ['dsh','dsh-gpui']:
        p=ROOT/name; h=hashlib.sha256()
        with p.open('rb') as f:
            for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
        st=p.stat(); exp=m['binaries'][name]
        rec={'path':str(p),'sha256':h.hexdigest(),'size':st.st_size,'mtime':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat(),'expected_sha256':exp['sha256'],'expected_size':exp['size'],'sha256_match':h.hexdigest()==exp['sha256'],'size_match':st.st_size==exp['size']}
        ok=ok and rec['sha256_match'] and rec['size_match']
        out['binaries'][name]=rec
    out['verified']=ok
    return m,out
def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'project',TMP/'home',TMP/'workspace',TMP/'instance',TMP/'runtime',TMP/'user-data']: p.mkdir(parents=True,exist_ok=True)
    shared=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    payload=False
    if (shared/'.dsh-payload-complete.json').exists():
        parent=TMP/'home'/'legacy-plugin-payload'; parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared,parent/shared.name); payload=True
    (TMP/'runtime/package.json').write_text('{"name":"dsh48-right-sidebar-panels-probe","private":true,"dependencies":{}}\n')
    settings=TMP/'project/desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'driver/seed-settings.json',settings)
    wid='22222222-3333-4333-8444-666666666666'; now=utc()
    records=TMP/'project/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    (records/f'{wid}.json').write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'right-sidebar-panels-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
    return payload
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('()')
    vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
    log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3])
    return vals
def find_window(pid):
    r=run(['swift',str(OUT/'driver/find-window.swift'),str(pid)],timeout=10)
    line=(r.stdout.strip().splitlines() or [''])[0]
    return line.split('|')[0] if '|' in line else ''
def shot(name,pid):
    path=OUT/'screenshots'/name; path.parent.mkdir(exist_ok=True)
    wid=find_window(pid)
    if wid: cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(path)],capture_output=True)
    else: cp=subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True)
    if cp.returncode: subprocess.run(['/usr/sbin/screencapture','-x',str(path)],check=True)
    data=path.read_bytes(); rec={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(),'window_id':wid}
    log('screenshot',**rec); return rec
def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
def click(x,y,name): log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y)
def dismiss():
    key(48); time.sleep(.3); key(36); time.sleep(.6)
def cleanup_tree(pid):
    try: os.killpg(os.getpgid(pid),signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    needle=str(TMP)
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def trim(path,keep=180000):
    if path.exists() and path.stat().st_size>keep:
        path.write_bytes(b'[truncated to final bytes by validation lane]\n'+path.read_bytes()[-keep:])
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    manifest,verification=verify()
    if not verification['verified']: raise SystemExit('binary verification failed')
    payload=prepare(); stdout_path=OUT/'logs/dsh-gpui.stdout.log'; stderr_path=OUT/'logs/dsh-gpui.stderr.log'
    stdout=stdout_path.open('wb'); stderr=stderr_path.open('wb')
    env=os.environ.copy(); env.update({'DSH_HOME':str(TMP/'home'),'HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_HOST':str(ROOT/'dsh'),'DSH_RUNTIME_DIR':str(TMP/'runtime')})
    launched_at=utc(); proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    shots=[]; summary={'candidate_commit':COMMIT,'central_commit':manifest.get('central_commit'),'binary_built_at':manifest.get('built_at'),'binary_verification':verification,'launched_at':launched_at,'pid':proc.pid,'shared_payload_symlinked':payload}
    log('launch',pid=proc.pid,launched_at=launched_at,binary=str(ROOT/'dsh-gpui'))
    try:
        time.sleep(3)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+60; ready=False
        while time.time()<deadline:
            txt=stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in txt or 'Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        summary['backend_ready']=ready; log('backend_ready',ready=ready,exit=proc.poll())
        shots.append(shot('00-backend-ready.png',proc.pid))
        try:
            # Settle first-run surface, create/select a blank session, then open the right dock.
            x,y,w,h=metrics(proc.pid)
            click(x+500,y+300,'settle-center'); time.sleep(.4); dismiss()
            key(45,'command down'); time.sleep(2.5); dismiss()
            # If a chooser is still present, use the same first-row New Session position as sibling lanes.
            x,y,w,h=metrics(proc.pid); click(x+118,y+113,'chooser-or-new-session'); time.sleep(4); dismiss()
            key(38,'command down'); time.sleep(1.5)
            shots.append(shot('01-start-guide.png',proc.pid))
            x,y,w,h=metrics(proc.pid)
            # More-tools card first: captures whether Browser is hidden in an empty menu.
            click(x+w-150,round(y+h*.62),'more-tools-card'); time.sleep(.9)
            shots.append(shot('02-more-menu.png',proc.pid))
            # Shell chooser chevron on the New-terminal card. Coordinates follow the oracle card geometry.
            click(x+w-166,round(y+h*.522),'terminal-shell-chevron'); time.sleep(1.2)
            shots.append(shot('03-shell-menu.png',proc.pid))
            click(x+w-166,round(y+h*.522)+42,'first-shell-row'); time.sleep(2.2)
            shots.append(shot('04-terminal-open.png',proc.pid))
            # Fallback oracle shortcut opens a terminal even if the row click missed.
            key(50,'control down'); time.sleep(1.5)
            shots.append(shot('05-terminal-after-shortcut.png',proc.pid))
            time.sleep(5)
            shots.append(shot('06-terminal-after-owner-wait.png',proc.pid))
            x,y,w,h=metrics(proc.pid)
            click(x+w-300,y+95,'terminal-screen-focus'); time.sleep(.2)
            log('type',text='echo RSP48_SHELL_OK')
            gui('type','echo RSP48_SHELL_OK'); key(36); time.sleep(1.4)
            shots.append(shot('07-shell-prompt-echo.png',proc.pid))
            # Final geometry evidence with the dock open.
            x,y,w,h=metrics(proc.pid); summary['final_window_metrics']={'x':x,'y':y,'w':w,'h':h}
            shots.append(shot('08-final-sidebar-geometry.png',proc.pid))
        except Exception as e:
            summary['drive_error']=str(e); log('drive_error',error=str(e))
    finally:
        log('finish_begin',pid=proc.pid)
        try: gui('activate',proc.pid); gui('key',12,'command down')
        except Exception: pass
        time.sleep(1.5)
        if proc.poll() is None: cleanup_tree(proc.pid)
        try: stdout.close(); stderr.close()
        except Exception: pass
        trim(stderr_path); trim(stdout_path)
        shutil.rmtree(TMP,ignore_errors=True)
        summary['finished_at']=utc(); summary['process_exit']=proc.poll(); summary['runtime_state_removed']=not TMP.exists(); summary['screenshots']=shots
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        log('finish',exit=proc.poll(),runtime_state_removed=not TMP.exists())
    print(json.dumps(summary,sort_keys=True))
if __name__=='__main__': main()
