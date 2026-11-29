#!/usr/bin/env python3
"""Runtime driver for the stats-pills-elapsed lane. Runtime state is /tmp-only."""
import hashlib, json, os, pathlib, signal, subprocess, sys, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/stats-pills-elapsed')
GUI=ART/'driver/macgui.py'
ROOT=pathlib.Path('/tmp/dsh40-stats-pills-runtime')
HOME=ROOT/'home'; INSTANCE=ROOT/'instance'; USERDATA=ROOT/'user-data'; WORKSPACE=ROOT/'workspace'
STATE=ROOT/'state.json'
ACTIONS=ART/'logs/runtime-actions.jsonl'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')
LOCK=pathlib.Path('/tmp/dsh40-ui-lock')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def acquire():
    while True:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(f'stats-pills-elapsed {os.getpid()} {utc()}')
            log('ui_lock_acquired')
            return
        except FileExistsError:
            time.sleep(.5)
def release():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir(); log('ui_lock_released')
    except FileNotFoundError: pass
def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def save(d): STATE.write_text(json.dumps(d,indent=2,sort_keys=True))
def pid(): return int(state()['pid'])
def verify():
    m=json.loads(MANIFEST.read_text())
    rec=m['binaries']['dsh-gpui']; p=pathlib.Path(rec['path'])
    data=p.read_bytes(); sha=hashlib.sha256(data).hexdigest()
    st=p.stat(); out={'central_commit':m['central_commit'],'binary':str(p),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size_bytes':st.st_size,'size_matches':st.st_size==rec['size_bytes'],'mtime_ns':st.st_mtime_ns,'manifest_mtime_utc':rec['mtime_utc'],'binary_built_at':m['binary_built_at'],'verified_at':utc()}
    (ART/'logs').mkdir(exist_ok=True)
    (ART/'logs/binary-verification.json').write_text(json.dumps(out,indent=2))
    if m['central_commit']!='b94d86436aaa20a324f00ddacd43788c1bc2ffb0' or not out['sha256_matches'] or not out['size_matches']:
        raise SystemExit('fresh binary verification failed')
    return p,m
def launch():
    binary,manifest=verify()
    acquire()
    try:
        stdout=(ROOT/'dsh-gpui.stdout.log').open('wb'); stderr=(ROOT/'dsh-gpui.stderr.log').open('wb')
        env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA)})
        p=subprocess.Popen([str(binary)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        launched=utc(); save({'pid':p.pid,'launched_at':launched,'binary':str(binary),'manifest_central_commit':manifest['central_commit'],'binary_built_at':manifest['binary_built_at']})
        log('launch',pid=p.pid,binary=str(binary),launched_at=launched)
        time.sleep(1)
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+35; ready=False
        while time.time()<deadline:
            text=(ROOT/'dsh-gpui.stderr.log').read_text(errors='replace') if (ROOT/'dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if p.poll() is not None: break
            time.sleep(.25)
        save({**state(),'ready':ready,'backend_ready_at':utc()})
        log('backend_ready',ready=ready,exit=p.poll())
        time.sleep(1)
        shot_path=ART/'screenshots/00-launch-ready.png'; shot_path.parent.mkdir(parents=True,exist_ok=True)
        gui('shot',shot_path); data=shot_path.read_bytes()
        log('screenshot',file=str(shot_path.relative_to(ART)),sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),captured_at=utc())
        print(json.dumps({'pid':p.pid,'ready':ready,'exit':p.poll()}))
    finally: release()
def metrics():
    vals=tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid()).strip().strip('()').split(','))
    d=state(); d['window']=dict(zip(('x','y','w','h'),vals)); save(d); return vals
def rel(rx,ry):
    x,y,w,h=metrics(); return round(x+w*rx),round(y+h*ry)
def shot(name):
    acquire()
    try:
        try: gui('activate',pid())
        except Exception: pass
        p=ART/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
        gui('shot',p); data=p.read_bytes()
        log('screenshot',file=str(p.relative_to(ART)),sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),captured_at=utc())
        print(str(p))
    finally: release()
def clickrel(rx,ry,name):
    acquire()
    try:
        gui('activate',pid()); x,y=rel(rx,ry); log('click',name=name,rx=rx,ry=ry,x=x,y=y); gui('click',x,y); time.sleep(.25)
    finally: release()
def key(code,*mods):
    acquire()
    try:
        gui('activate',pid()); log('key',code=code,mods=list(mods)); gui('key',code,*mods); time.sleep(.2)
    finally: release()
def finish():
    acquire()
    try:
        d=state(); root=int(d['pid'])
        try: gui('activate',root); gui('key',12,'command down')
        except Exception as e: log('quit_key_error',error=str(e))
        deadline=time.time()+5
        while time.time()<deadline:
            if run(['ps','-p',str(root)]).returncode: break
            time.sleep(.2)
        if run(['ps','-p',str(root)]).returncode==0:
            try: os.killpg(root,signal.SIGTERM)
            except ProcessLookupError: pass
        log('finish',pid=root,exit_check=run(['ps','-p',str(root)]).returncode)
    finally: release()
if __name__=='__main__':
    cmd=sys.argv[1]
    if cmd=='launch': launch()
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='clickrel': clickrel(float(sys.argv[2]),float(sys.argv[3]),sys.argv[4])
    elif cmd=='key': key(int(sys.argv[2]),*sys.argv[3:])
    elif cmd=='finish': finish()
    elif cmd=='metrics': print(metrics())
    else: raise SystemExit('unknown')
