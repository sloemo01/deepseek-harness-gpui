#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, uuid
from datetime import datetime, timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/slash-enter-execution')
GUI=OUT/'driver/macgui.py'
STATE=OUT/'runtime-state/state.json'
ACTIONS=OUT/'logs/runtime-actions.jsonl'
HOME=OUT/'runtime-state/isolated-home'
INSTANCE=OUT/'runtime-state/instance'
USERDATA=OUT/'runtime-state/user-data'
WORKSPACE=OUT/'runtime-state/workspace-slash-enter'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def shot(name):
    p=OUT/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
    gui('shot',p); data=p.read_bytes()
    log('screenshot',file=str(p.relative_to(OUT)),sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),utc=utc())
    return p
def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def save(d): STATE.parent.mkdir(parents=True,exist_ok=True); STATE.write_text(json.dumps(d,indent=2,sort_keys=True))
def pid(): return int(state()['pid'])
def metrics():
    vals=tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid()).strip().strip('()').split(','))
    d=state(); d['window']=dict(zip(('x','y','w','h'),vals)); save(d); return vals
def rel(rx,ry):
    x,y,w,h=metrics(); return round(x+w*rx),round(y+h*ry)
def click_rel(rx,ry,name):
    x,y=rel(rx,ry); log('click',name=name,rx=rx,ry=ry,x=x,y=y); gui('click',x,y)
def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
def type_text(text): log('type',chars=len(text),text=text); gui('type',text)
def activate(): gui('activate',pid())
def prepare(binary):
    for p in [HOME,INSTANCE,USERDATA,WORKSPACE]:
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    settings=HOME/'profiles/desktop/desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'driver/seed-settings.json',settings)
    wid='11111111-2222-4333-8444-555555555555'
    records=HOME/'profiles/desktop/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(WORKSPACE),'title':'slash-enter-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (HOME/'profiles/desktop/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
def launch():
    manifest=json.loads(MANIFEST.read_text())
    # Builder is expected to publish both binaries; accept explicit keys or common layout.
    candidates=[]
    for key in ('dsh_gpui','gpui','app','binary','dshGpui'):
        v=manifest.get(key)
        if isinstance(v,str): candidates.append(pathlib.Path(v))
        elif isinstance(v,dict):
            for kk in ('path','binary','file'): 
                if isinstance(v.get(kk),str): candidates.append(pathlib.Path(v[kk]))
    candidates += [MANIFEST.parent/'dsh-gpui', MANIFEST.parent/'bin/dsh-gpui', pathlib.Path('/tmp/dsh40-target/release/dsh-gpui')]
    binary=next((p for p in candidates if p.exists()),None)
    if binary is None: raise SystemExit('dsh-gpui binary not found from manifest/common paths: '+','.join(map(str,candidates)))
    prepare(binary)
    stdout=(OUT/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(OUT/'logs/dsh-gpui.stderr.log').open('wb')
    env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA),'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b'})
    p=subprocess.Popen([str(binary)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    save({'pid':p.pid,'launched_at':utc(),'binary':str(binary),'manifest':str(MANIFEST)})
    log('launch',pid=p.pid,binary=str(binary),utc=utc())
    time.sleep(1.0)
    try: gui('activate',p.pid)
    except Exception as e: log('activate_error',error=str(e))
    deadline=time.time()+45; ready=False
    while time.time()<deadline:
        text=(OUT/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (OUT/'logs/dsh-gpui.stderr.log').exists() else ''
        if 'backend Ready' in text: ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    save({**state(),'ready':ready,'backend_ready_at':utc()})
    log('backend_ready',ready=ready,exit=p.poll())
    time.sleep(1.0); shot('00-launch-ready.png')
    print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll(),'binary':str(binary)}))
def launch_cached():
    binary=pathlib.Path('/tmp/dsh40-slash-enter-runtime/bin/dsh-gpui')
    stdout=(OUT/'logs/dsh-gpui-cached.stdout.log').open('wb'); stderr=(OUT/'logs/dsh-gpui-cached.stderr.log').open('wb')
    env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA),'DSH_BROWSER_MODEL':'nvidia/nemotron-3-ultra-550b-a55b'})
    p=subprocess.Popen([str(binary)],cwd=str(WORKSPACE),env=env,stdin=subprocess.PIPE,stdout=stdout,stderr=stderr,start_new_session=True)
    save({'pid':p.pid,'launched_at':utc(),'binary':str(binary),'manifest':str(MANIFEST),'cached_relaunch':True})
    log('launch',pid=p.pid,binary=str(binary),cached_relaunch=True,utc=utc())
    time.sleep(1.0)
    try: gui('activate',p.pid)
    except Exception as e: log('activate_error',error=str(e))
    deadline=time.time()+35; ready=False; errpath=OUT/'logs/dsh-gpui-cached.stderr.log'
    while time.time()<deadline:
        text=errpath.read_text(errors='replace') if errpath.exists() else ''
        if 'backend Ready' in text: ready=True; break
        if p.poll() is not None: break
        time.sleep(.25)
    save({**state(),'ready':ready,'backend_ready_at':utc()})
    log('backend_ready',ready=ready,exit=p.poll(),cached_relaunch=True)
    time.sleep(1.0); shot('00-cached-launch-ready.png')
    print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll(),'binary':str(binary)}), flush=True)
    # stdin_keepalive: desktop composition currently contains stdio EOF exit behavior;
    # keeping the inherited stdin pipe open is the shell-side oracle launch shape.
    while p.poll() is None:
        time.sleep(1.0)

def composer_click(): activate(); click_rel(.47,.50,'composer-input'); time.sleep(.15)
def select_all_delete():
    key(0,'command down'); time.sleep(.1); key(51); time.sleep(.15)
def run_actions():
    composer_click(); type_text('/'); time.sleep(.7); shot('01-slash-menu-catalog.png'); key(53); time.sleep(.2); key(51); time.sleep(.2)
    composer_click(); type_text('/goal typed positive probe'); time.sleep(.2); key(36); time.sleep(1.0); shot('02-after-typed-goal-enter.png')
    composer_click(); type_text('/go'); time.sleep(.5); shot('03-menu-go-before-enter.png'); key(36); time.sleep(.5); shot('04-after-menu-enter-claim.png')
    type_text('use /plan'); time.sleep(.5); shot('05-claimed-args-slash-menu.png'); key(36); time.sleep(.6); shot('06-after-claimed-arg-enter.png')
    key(53); time.sleep(.25); key(36); time.sleep(1.0); shot('07-after-escape-enter-goal-dispatch.png')
    composer_click(); type_text('/compact'); time.sleep(.5); shot('08-menu-compact-before-enter.png'); key(36); time.sleep(2.0); shot('09-after-compact-menu-enter.png')
def finish():
    try: activate(); key(12,'command down')
    except Exception as e: log('quit_error',error=str(e))
    deadline=time.time()+8; root=pid()
    while time.time()<deadline:
        if run(['ps','-p',str(root)]).returncode: break
        time.sleep(.3)
    log('finish',exit=run(['ps','-p',str(root)]).returncode)
if __name__=='__main__':
    cmds={'launch':launch,'launch_cached':launch_cached,'actions':run_actions,'finish':finish,'shot':lambda:shot(sys.argv[2]),'composer':composer_click,'select_all_delete':select_all_delete}
    cmds[sys.argv[1]]()
