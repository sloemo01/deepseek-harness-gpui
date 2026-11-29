#!/usr/bin/env python3
"""Runtime probe for lane upload-gates-retry. Uses isolated /tmp state and
captures screenshots/logs only; isolated home/workspace are deleted by design."""
import json, os, pathlib, subprocess, sys, time, shutil, hashlib
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/upload-gates-retry')
TMP=pathlib.Path('/tmp/dsh40-upload-gates-retry-runtime')
LOCK=pathlib.Path('/tmp/dsh40-ui-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')
DRIVER_SRC=ART/'ui-driver.swift'
DRIVER_BIN=TMP/'ui-driver-bin'
STATE=ART/'runtime-state.json'
ACTIONS=ART/'runtime-actions.jsonl'
HOME=TMP/'home'; INSTANCE=TMP/'instance'; USERDATA=TMP/'userdata'; WORKSPACE=TMP/'workspace'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def osa(script):
    r=run(['osascript','-e',script])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def metrics(pid):
    script=f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return tuple(int(float(x)) for x in osa(script).split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def gui(*args):
    r=run([str(DRIVER_BIN),*map(str,args)])
    if r.returncode: raise RuntimeError('driver '+repr(args)+': '+r.stderr.strip())
    return r.stdout.strip()
def activate(pid):
    osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')
def click_rel(pid,rx,ry,name):
    x,y=rel(pid,rx,ry); log('click',name=name,rx=rx,ry=ry,x=x,y=y); gui('click',x,y)
def type_text(text):
    log('type',chars=len(text),text=text)
    osa('tell application "System Events" to keystroke '+json.dumps(text))
def key(code):
    log('key',code=code)
    osa(f'tell application "System Events" to key code {code}')
def shot(pid,name):
    activate(pid)
    p=ART/'screenshots'/name; p.parent.mkdir(exist_ok=True)
    subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True)
    data=p.read_bytes(); log('screenshot',file='screenshots/'+name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),screenshot_timestamp=utc())

def prepare():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [HOME,INSTANCE,USERDATA,WORKSPACE]: p.mkdir(parents=True)
    settings=HOME/'profiles/desktop/desktop-backend/settings.json'; settings.parent.mkdir(parents=True)
    shutil.copy2(ART/'seed-settings.json',settings)
    wid='21111111-2222-4333-8444-555555555555'
    records=HOME/'profiles/desktop/desktop-backend/workspace/records'; records.mkdir(parents=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(WORKSPACE),'title':'upload-gates-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (HOME/'profiles/desktop/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))

def main():
    manifest=json.loads(MANIFEST.read_text())
    binary=pathlib.Path(manifest['binaries']['dsh-gpui']['path'])
    if manifest.get('central_commit')!='b94d86436aaa20a324f00ddacd43788c1bc2ffb0': raise SystemExit('manifest commit mismatch')
    sha=hashlib.sha256(binary.read_bytes()).hexdigest()
    if sha!=manifest['binaries']['dsh-gpui']['sha256']: raise SystemExit('dsh-gpui sha mismatch')
    try: LOCK.mkdir()
    except FileExistsError:
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'unknown'
        (ART/'lock-failure.txt').write_text('lock busy: '+owner+' at '+utc()+'\n')
        return 3
    (LOCK/'owner').write_text('upload-gates-retry '+str(os.getpid())+' '+utc())
    proc=None
    try:
        prepare()
        compile_r=run(['swiftc',str(DRIVER_SRC),'-o',str(DRIVER_BIN)])
        if compile_r.returncode: raise RuntimeError('swiftc driver failed: '+compile_r.stderr[-1000:])
        stdout=(ART/'gpui-stdout.log').open('wb'); stderr=(ART/'gpui-stderr.log').open('wb')
        env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA),'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b'})
        launch_ts=utc()
        proc=subprocess.Popen([str(binary)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        STATE.write_text(json.dumps({'pid':proc.pid,'launch_timestamp':launch_ts,'binary':str(binary),'binary_built_at':manifest['binary_built_at'],'sha256':sha},indent=2))
        log('launch',pid=proc.pid,binary=str(binary),binary_built_at=manifest['binary_built_at'],sha256=sha,launch_timestamp=launch_ts)
        deadline=time.time()+35; ready=False
        while time.time()<deadline:
            txt=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.25)
        log('backend_ready',ready=ready,exit=proc.poll())
        time.sleep(1.0); shot(proc.pid,'00-hero-no-attachment-surface.png')
        # Create a session. New Session is in the left rail near the top.
        try: click_rel(proc.pid,.10,.12,'new-session')
        except Exception as e: log('click_error',name='new-session',error=str(e))
        time.sleep(2.0); shot(proc.pid,'01-session-composer.png')
        # Probe the oracle /file client action. Capture both menu and post-enter state.
        try: click_rel(proc.pid,.52,.50,'composer-input')
        except Exception as e: log('click_error',name='composer-input',error=str(e))
        time.sleep(.2); type_text('/file'); time.sleep(.9); shot(proc.pid,'02-file-command-menu.png')
        key(36); time.sleep(1.8); shot(proc.pid,'03-after-file-command-enter.png')
        # A direct paste/drop cannot be synthesized portably here; static integration evidence covers those routes.
        final={'pid':proc.pid,'ready':ready,'exit_before_finish':proc.poll(),'finished_at':utc()}
        STATE.write_text(json.dumps({**json.loads(STATE.read_text()),**final},indent=2))
        log('finish_probe',**final)
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try: proc.wait(timeout=5)
            except subprocess.TimeoutExpired: proc.kill(); proc.wait(timeout=3)
        try: shutil.rmtree(LOCK)
        except FileNotFoundError: pass
        log('lock_released',utc=utc())
        # Remove all isolated runtime state and the temporary helper binary. Keep only screenshots/logs/json in ART.
        shutil.rmtree(TMP,ignore_errors=True)
    return 0
if __name__=='__main__': sys.exit(main())
