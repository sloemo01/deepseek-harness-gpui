#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/right-sidebar-start-cards-residual')
RUN=ART/'runtime'; LOG=RUN/'actions2.jsonl'
GUI=RUN/'macgui.py'
GUI_BIN='/Users/devin/dsh-fleet54-runtime/dsh-gpui'
HOST_BIN='/Users/devin/dsh-fleet54-runtime/dsh'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
    with LOG.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    log('gui',args=list(map(str,args)),returncode=r.returncode,stderr=r.stderr.strip()[:200])
    if r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def shot(name):
    p=RUN/name; gui('shot',p); return p.read_bytes()
def dismiss_notice(rounds=2):
    for _ in range(rounds):
        gui('key',48); time.sleep(.35); gui('key',36); time.sleep(.7)
def metrics(pid):
    out=gui('metrics',pid)
    return tuple(int(float(x.strip().strip('()'))) for x in out.strip().strip('()').split(','))
def crop_sig(png_bytes, x0,y0,x1,y1):
    # signature of a screen region using ffmpeg crop+scale to tiny png then hash
    import tempfile
    with tempfile.NamedTemporaryFile(suffix='.png',delete=False) as t:
        t.write(png_bytes); tmp=t.name
    out=tmp+'.crop.png'
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',tmp,'-vf',f'crop={x1-x0}:{y1-y0}:{x0}:{y0},scale=16:16',out],check=True)
    data=pathlib.Path(out).read_bytes()
    os.unlink(tmp); os.unlink(out)
    return hashlib.sha256(data).hexdigest()

def main():
    for name in ['home','instance','user-data','workspace']:
        p=RUN/name
        if p.exists(): shutil.rmtree(p,ignore_errors=True)
        p.mkdir(parents=True)
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload/'.dsh-payload-complete.json').exists():
        payload_parent=RUN/'home'/'legacy-plugin-payload'
        payload_parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared_payload,payload_parent/shared_payload.name)
    lock=pathlib.Path('/tmp/dsh54-runtime-lock')
    acquired=False; waits=0
    while not acquired and waits<600000:
        try: lock.mkdir(); acquired=True
        except FileExistsError:
            waits+=1; time.sleep(0.001)
    if not acquired: raise SystemExit('lock timeout')
    (lock/'owner').write_text(f'lane=right-sidebar-start-cards-residual fleet54\npid={os.getpid()}\nacquired={utc()}\n')
    log('ui_lock_acquired',wait_seconds=waits)
    p=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(RUN/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_DESKTOP_HOST':HOST_BIN,'HOME':str(RUN/'home')})
        out=(RUN/'dsh-gpui.stdout2.log').open('wb'); err=(RUN/'dsh-gpui.stderr2.log').open('wb')
        launch_at=utc(); p=subprocess.Popen([GUI_BIN],cwd=str(RUN/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at)
        time.sleep(8)
        x,y,w,h=metrics(p.pid)
        gui('click',x+500,y+300); time.sleep(.5); gui('click',x+500,y+300); time.sleep(.8)
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        gui('key',48); time.sleep(.5); gui('key',36); time.sleep(2.0)
        dismiss_notice(2)
        # patient backend wait: up to 90s for connection, then click New Session
        time.sleep(20)
        shot('10-pre-session.png')
        session_opened=False
        for attempt in range(1,13):
            x,y,w,h=metrics(p.pid)
            dismiss_notice(1)
            gui('click',x+118,y+113); time.sleep(.4); gui('click',x+118,y+113)
            time.sleep(10)
            # probe right dock region signature before/after command-J
            before=shot('probe-before.png')
            sig_before=crop_sig(before, x+w-380, y, x+w, y+h)
            gui('key',38,'command down')
            time.sleep(1.6)
            after=shot('probe-after.png')
            sig_after=crop_sig(after, x+w-380, y, x+w, y+h)
            changed = sig_before != sig_after
            log('dock_probe',attempt=attempt,changed=changed)
            if changed:
                (RUN/'11-start-guide.png').write_bytes(after)
                log('screenshot',file='11-start-guide.png',sha256=hashlib.sha256(after).hexdigest(),bytes=len(after))
                session_opened=True
                break
            # also re-press command-J in case first toggled it open then closed
        for probe in [RUN/'probe-before.png',RUN/'probe-after.png']:
            try: probe.unlink()
            except FileNotFoundError: pass
        if not session_opened:
            shot('11-start-guide-unopened.png')
            log('dock_never_opened')
        else:
            x,y,w,h=metrics(p.pid); mx=x+w-150; my=round(y+h*0.62)
            gui('click',mx,my); time.sleep(.8); shot('12-more-click.png')
        log('runtime2_complete',opened=session_opened)
    finally:
        if p and p.poll() is None:
            try:
                gui('activate',p.pid); gui('key',12,'command down'); time.sleep(1.2)
            except Exception: pass
        if p and p.poll() is None:
            try: os.killpg(os.getpgid(p.pid),signal.SIGTERM); log('terminated')
            except Exception: pass
        try:
            try: (lock/'owner').unlink()
            except FileNotFoundError: pass
            lock.rmdir(); log('ui_lock_released')
        except Exception as e: log('lock_release_error',error=str(e))
        for name in ['home','instance','user-data','workspace']:
            try: shutil.rmtree(RUN/name)
            except Exception:
                time.sleep(2)
                try: shutil.rmtree(RUN/name)
                except Exception: pass
    print(json.dumps({'status':'done','opened':session_opened}))

if __name__=='__main__': main()
