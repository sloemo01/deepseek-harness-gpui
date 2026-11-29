#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/right-sidebar-start-cards-residual')
RUN=ART/'runtime'; LOG=RUN/'actions.jsonl'
GUI=RUN/'macgui.py'
GUI_BIN='/Users/devin/dsh-fleet47-runtime/dsh-gpui'
HOST_BIN='/Users/devin/dsh-fleet47-runtime/dsh'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet47-runtime/build-manifest.json')
EXPECTED_COMMIT='a70f8725f89a66a9ba425bb05e98adaf4003fe28'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def log(action,**kw):
    with LOG.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    log('gui',args=list(map(str,args)),returncode=r.returncode,stderr=r.stderr.strip()[:300])
    if r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def shot(name):
    p=RUN/name; gui('shot',p); return p.read_bytes()
def metrics(pid):
    out=gui('metrics',pid)
    return tuple(int(float(x.strip().strip('()'))) for x in out.strip().strip('()').split(','))
def crop_sig(png_bytes, x0,y0,x1,y1):
    import tempfile
    with tempfile.NamedTemporaryFile(suffix='.png',delete=False) as t:
        t.write(png_bytes); tmp=t.name
    out=tmp+'.crop.png'
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',tmp,'-vf',f'crop={x1-x0}:{y1-y0}:{x0}:{y0},scale=16:16',out],check=True)
    data=pathlib.Path(out).read_bytes()
    os.unlink(tmp); os.unlink(out)
    return hashlib.sha256(data).hexdigest()
def crop_file(src,name,x0,y0,x1,y1):
    out=RUN/name
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(src),'-vf',f'crop={x1-x0}:{y1-y0}:{x0}:{y0}',str(out)],check=True)
    return out

def dismiss_notice(pid):
    # The preview notice's Continue button is inside its scrollable card. Focus it
    # by keyboard first, then also scroll the card down and click its lower-right.
    try:
        x,y,w,h=metrics(pid)
        gui('activate',pid)
        # Give focus to the dialog, scroll its content to the end, click where Continue lands.
        cx=x+w//2; cy=y+h//2
        gui('click',cx,cy); time.sleep(.2)
        for _ in range(5):
            gui('scroll',cx,cy,-12); time.sleep(.12)
        time.sleep(.5)
        gui('click',cx+220,cy+118); time.sleep(.8)
        # Keyboard fallback: notice title is tabbable and Continue is the next tab stop.
        for _ in range(3):
            gui('key',48); time.sleep(.2)
        gui('key',36); time.sleep(.8)
        log('notice_dismiss_attempted',window={'x':x,'y':y,'width':w,'height':h})
    except Exception as e:
        log('notice_dismiss_error',error=str(e))

def verify_binary():
    man=json.loads(MANIFEST.read_text())
    st=os.stat(GUI_BIN); sth=os.stat(HOST_BIN)
    rec={
      'verified_at':utc(), 'manifest':str(MANIFEST), 'manifest_candidate_commit':man.get('candidate_commit'),
      'manifest_built_at':man.get('built_at'),
      'dsh-gpui':{'path':GUI_BIN,'sha256':sha(GUI_BIN),'size':st.st_size,'mtime_utc':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(st.st_mtime)),'manifest':man['binaries']['dsh-gpui']},
      'dsh':{'path':HOST_BIN,'sha256':sha(HOST_BIN),'size':sth.st_size,'mtime_utc':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(sth.st_mtime)),'manifest':man['binaries']['dsh']},
    }
    rec['mismatches']=[]
    if man.get('candidate_commit')!=EXPECTED_COMMIT: rec['mismatches'].append('candidate_commit')
    for key,path in [('dsh-gpui',GUI_BIN),('dsh',HOST_BIN)]:
      m=man['binaries'][key]; a=rec[key]
      if a['sha256']!=m['sha256']: rec['mismatches'].append(key+' sha256')
      if a['size']!=m['size']: rec['mismatches'].append(key+' size')
    rec['fresh']=not rec['mismatches']
    (RUN/'binary-verification.json').write_text(json.dumps(rec,indent=2))
    return rec

def main():
    RUN.mkdir(parents=True,exist_ok=True)
    verification=verify_binary()
    if not verification['fresh']:
        raise SystemExit('runtime binary manifest mismatch: '+json.dumps(verification['mismatches']))
    for name in ['home','instance','user-data','workspace']:
        p=RUN/name
        if p.exists(): shutil.rmtree(p,ignore_errors=True)
        p.mkdir(parents=True)
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload/'.dsh-payload-complete.json').exists():
        payload_parent=RUN/'home'/'legacy-plugin-payload'
        payload_parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared_payload,payload_parent/shared_payload.name)
    lock=pathlib.Path('/tmp/dsh47-runtime-lock')
    acquired=False; waited=0.0; start=time.time(); last_wait_log=-1.0
    while not acquired and time.time()-start<1500:
        try:
            lock.mkdir(); acquired=True
        except FileExistsError:
            elapsed=time.time()-start
            if last_wait_log < 0 or elapsed-last_wait_log >= 30:
                owner='unreadable'
                try: owner=(lock/'owner').read_text().replace('\n','; ')
                except Exception: pass
                log('ui_lock_wait',elapsed_seconds=round(elapsed,3),owner=owner)
                last_wait_log=elapsed
            time.sleep(0.01); waited+=0.01
    if not acquired: raise SystemExit('lock timeout; runtime blocked')
    (lock/'owner').write_text(f'lane=right-sidebar-start-cards-residual\npid={os.getpid()}\nacquired={utc()}\n')
    lock_acquired_at=utc()
    log('ui_lock_acquired',wait_seconds=round(time.time()-start,3))
    p=None; session_opened=False; launch_at=None; shot_at=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(RUN/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_DESKTOP_HOST':HOST_BIN,'HOME':str(RUN/'home')})
        out=(RUN/'dsh-gpui.stdout.log').open('wb'); err=(RUN/'dsh-gpui.stderr.log').open('wb')
        launch_at=utc(); p=subprocess.Popen([GUI_BIN],cwd=str(RUN/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at)
        time.sleep(10)
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        dismiss_notice(p.pid)
        shot('01-after-notice-dismiss.png')
        # patient backend wait, then create/select a session as in fleet45.
        time.sleep(18)
        shot('10-pre-session.png')
        for attempt in range(1,13):
            x,y,w,h=metrics(p.pid)
            if attempt > 1: dismiss_notice(p.pid)
            gui('click',x+118,y+113); time.sleep(.4); gui('click',x+118,y+113)
            time.sleep(8)
            # Session creation can remount the first-run notice; dismiss that
            # instance as well so the measured guide is unobscured.
            dismiss_notice(p.pid)
            before=shot('probe-before.png')
            sig_before=crop_sig(before, x+w-380, y, x+w, y+h)
            gui('key',38,'command down')
            time.sleep(1.8)
            after=shot('probe-after.png')
            sig_after=crop_sig(after, x+w-380, y, x+w, y+h)
            changed = sig_before != sig_after
            log('dock_probe',attempt=attempt,changed=changed)
            if changed:
                (RUN/'11-start-guide.png').write_bytes(after)
                shot_at=utc()
                log('screenshot',file='11-start-guide.png',sha256=hashlib.sha256(after).hexdigest(),bytes=len(after),screenshot_at=shot_at)
                session_opened=True
                break
        for probe in [RUN/'probe-before.png',RUN/'probe-after.png']:
            try: probe.unlink()
            except FileNotFoundError: pass
        if not session_opened:
            shot('11-start-guide-unopened.png')
            log('dock_never_opened')
        else:
            x,y,w,h=metrics(p.pid)
            # Crop the right dock exactly as displayed in the full screenshot coordinates.
            sx0=max(0,x+w-540); sy0=max(0,y); sx1=x+w; sy1=y+h
            crop_file(RUN/'11-start-guide.png','11-start-guide-rightcrop540.png',sx0,sy0,sx1,sy1)
            crop_file(RUN/'11-start-guide.png','11-cards-zoom.png',x+w-500,y+round(h*.36),x+w-20,y+round(h*.78))
            # Click low in the column where the third visible More tools card is located at this geometry.
            mx=x+w-150; my=round(y+h*0.62)
            gui('click',mx,my); time.sleep(1.0); shot('12-more-click.png')
            log('more_click',x=mx,y=my)
        summary={
          'generated_at':utc(),'binary':GUI_BIN,'binary_built_at':verification['manifest_built_at'],
          'binary_sha256':verification['dsh-gpui']['sha256'],'manifest_candidate_commit':verification['manifest_candidate_commit'],
          'lock':{'path':str(lock),'acquired_at':lock_acquired_at,'owner_pid':os.getpid()},
          'launch_at':launch_at,'process_id':p.pid if p else None,'start_guide_screenshot_at':shot_at,'session_opened':session_opened,
        }
        (RUN/'runtime-summary.json').write_text(json.dumps(summary,indent=2))
        log('runtime_complete',opened=session_opened)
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
            lock.rmdir(); log('ui_lock_released',released_at=utc())
        except Exception as e: log('lock_release_error',error=str(e))
        for name in ['home','instance','user-data','workspace']:
            try: shutil.rmtree(RUN/name)
            except Exception:
                time.sleep(2)
                try: shutil.rmtree(RUN/name)
                except Exception: pass
    print(json.dumps({'status':'done','opened':session_opened}))

if __name__=='__main__': main()
