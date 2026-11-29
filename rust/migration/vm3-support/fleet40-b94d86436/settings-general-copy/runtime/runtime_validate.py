#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/settings-general-copy')
RUN=ART/'runtime'; LOG=RUN/'actions.jsonl'
GUI=RUN/'macgui.py'
CENTRAL='b94d86436aaa20a324f00ddacd43788c1bc2ffb0'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
    with LOG.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    log('gui',args=list(map(str,args)),returncode=r.returncode,stdout=r.stdout.strip(),stderr=r.stderr.strip()[:300])
    if r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def shot(name):
    p=RUN/name; gui('shot',p); data=p.read_bytes()
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),at=utc())
    return p
def metrics(pid):
    out=gui('metrics',pid)
    return tuple(int(float(x.strip().strip('()'))) for x in out.strip().strip('()').split(','))

def main():
    m=json.loads(MANIFEST.read_text())
    if m.get('central_commit')!=CENTRAL: raise SystemExit('central commit mismatch')
    gui_bin=m['binaries']['dsh-gpui']['path']; host_bin=m['binaries']['dsh']['path']
    # verify sha256
    for name,path in [('dsh-gpui',gui_bin),('dsh',host_bin)]:
        digest=hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
        expect=m['binaries'][name]['sha256']
        log('binary_verify',binary=name,sha256=digest,match=(digest==expect))
        if digest!=expect: raise SystemExit(f'{name} sha mismatch')
    for name in ['home','instance','user-data','workspace']:
        p=RUN/name
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    lock=pathlib.Path('/tmp/dsh40-ui-lock')
    acquired=False; waits=0
    while not acquired and waits<900:
        try:
            lock.mkdir()
            (lock/'owner').write_text(f'settings-general-copy {os.getpid()} {utc()}')
            acquired=True
        except FileExistsError:
            waits+=1; time.sleep(1)
    if not acquired: raise SystemExit('ui lock wait timed out')
    log('ui_lock_acquired',wait_seconds=waits)
    p=None
    try:
        env=os.environ.copy()
        env.update({'DSH_HOME':str(RUN/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),
                    'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_DESKTOP_HOST':host_bin,'HOME':str(RUN/'home')})
        out=(RUN/'dsh-gpui.stdout.log').open('wb'); err=(RUN/'dsh-gpui.stderr.log').open('wb')
        launch_at=utc()
        p=subprocess.Popen([gui_bin],cwd=str(RUN/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at,binary=gui_bin)
        # wait for the backend to become ready (log line) before driving the UI
        ready=False
        for _ in range(120):
            try:
                if 'backend Ready' in (RUN/'dsh-gpui.stderr.log').read_text():
                    ready=True; break
            except Exception: pass
            if p.poll() is not None: break
            time.sleep(1)
        log('backend_ready',ready=ready,at=utc())
        time.sleep(8)
        # the preview notice auto-focuses its Continue button; Enter dismisses it.
        gui('activate',p.pid)
        time.sleep(0.5)
        gui('key',48)
        time.sleep(0.6)
        gui('key',36)
        time.sleep(1.5)
        gui('key',36)
        time.sleep(1.0)
        log('welcome_dismiss_attempt',at=utc())
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        log('window_metrics',value=metrics(p.pid))
        shot('01-after-launch.png')
        # Open settings: cmd+comma — macOS key code 43 is comma.
        gui('activate',p.pid)
        time.sleep(0.6)
        gui('key',43,'command down')
        time.sleep(1.5)
        log('window_metrics_after_settings_key',value=metrics(p.pid))
        shot('02-settings-general.png')
        # scroll the options pane down a bit to capture lower rows? capture as-is first.
        time.sleep(0.5)
        shot('03-settings-general-confirm.png')
        # scroll the options pane downward to capture lower rows
        x,y,w,h = metrics(p.pid)
        cx = x + int(w*0.55); cy = y + int(h*0.55)
        gui('scroll',cx,cy,-600)
        time.sleep(1.0)
        shot('04-settings-general-scrolled.png')
        gui('scroll',cx,cy,-600)
        time.sleep(1.0)
        shot('05-settings-general-scrolled2.png')
        log('runtime_capture_complete',pid=p.pid,exit=p.poll())
    finally:
        if p and p.poll() is None:
            try:
                gui('activate',p.pid); gui('key',12,'command down')  # cmd-q
                time.sleep(1.2)
            except Exception as e: log('quit_key_error',error=str(e))
        if p and p.poll() is None:
            try: os.killpg(os.getpgid(p.pid),signal.SIGTERM); log('terminated_process_group',pid=p.pid)
            except Exception as e: log('terminate_error',error=str(e))
        # clean isolated dirs (small state) — keep only logs/screenshots
        for name in ['home','instance','user-data','workspace']:
            shutil.rmtree(RUN/name, ignore_errors=True)
        try:
            for child in lock.iterdir(): child.unlink()
            lock.rmdir(); log('ui_lock_released')
        except Exception as e: log('ui_lock_release_error',error=str(e))
    print(json.dumps({'status':'captured'}))

if __name__=='__main__': main()
