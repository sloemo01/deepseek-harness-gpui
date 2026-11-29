#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/right-sidebar-start-cards-residual')
RUN=ART/'runtime'; LOG=RUN/'actions.jsonl'
GUI=RUN/'macgui.py'
GUI_BIN='/Users/devin/dsh-fleet46-runtime/dsh-gpui'
HOST_BIN='/Users/devin/dsh-fleet46-runtime/dsh'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet46-runtime/build-manifest.json')
EXPECTED_COMMIT='31fa71b4669701467269b310d760e99e69779a77'

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def sha256_path(p):
    h=hashlib.sha256()
    with open(p,'rb') as f:
        for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
    return h.hexdigest()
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
    import tempfile
    with tempfile.NamedTemporaryFile(suffix='.png',delete=False) as t:
        t.write(png_bytes); tmp=t.name
    out=tmp+'.crop.png'
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',tmp,'-vf',f'crop={x1-x0}:{y1-y0}:{x0}:{y0},scale=16:16',out],check=True)
    data=pathlib.Path(out).read_bytes()
    os.unlink(tmp); os.unlink(out)
    return hashlib.sha256(data).hexdigest()
def ffmpeg_crop(src,dst,x0,y0,w,h,scale=None):
    vf=f'crop={w}:{h}:{x0}:{y0}'
    if scale: vf += f',scale={scale}'
    subprocess.run(['ffmpeg','-y','-loglevel','error','-i',str(src),'-vf',vf,str(dst)],check=True)
def png_info(p):
    data=pathlib.Path(p).read_bytes()
    # PNG width/height are bytes 16:24
    return {'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'dimensions':[int.from_bytes(data[16:20],'big'),int.from_bytes(data[20:24],'big')]}

def verify_binaries():
    manifest=json.loads(MANIFEST.read_text())
    result={'verified_at':utc(),'manifest':str(MANIFEST),'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'built_at':manifest.get('built_at'),'binaries':{},'mismatches':[]}
    if manifest.get('candidate_commit') != EXPECTED_COMMIT:
        result['mismatches'].append(f"candidate_commit {manifest.get('candidate_commit')} != {EXPECTED_COMMIT}")
    for name,path in [('dsh',HOST_BIN),('dsh-gpui',GUI_BIN)]:
        st=os.stat(path); actual={'path':path,'sha256':sha256_path(path),'size':st.st_size,'mtime_utc':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(st.st_mtime))}
        expect=manifest.get('binaries',{}).get(name,{})
        actual['manifest_sha256']=expect.get('sha256'); actual['manifest_size']=expect.get('size'); actual['manifest_mtime']=expect.get('mtime')
        for key in ['sha256','size']:
            if actual[key] != expect.get(key): result['mismatches'].append(f'{name}.{key}: {actual[key]} != {expect.get(key)}')
        result['binaries'][name]=actual
    result['fresh']=not result['mismatches']
    (RUN/'binary-verification.json').write_text(json.dumps(result,indent=2))
    if result['mismatches']: raise SystemExit('stale or mismatched runtime binaries: '+json.dumps(result['mismatches']))
    return result

def main():
    RUN.mkdir(parents=True,exist_ok=True)
    verification=verify_binaries()
    for name in ['home','instance','user-data','workspace']:
        p=RUN/name
        if p.exists(): shutil.rmtree(p,ignore_errors=True)
        p.mkdir(parents=True)
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload/'.dsh-payload-complete.json').exists():
        payload_parent=RUN/'home'/'legacy-plugin-payload'
        payload_parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared_payload,payload_parent/shared_payload.name)
    lock=pathlib.Path('/tmp/dsh46-runtime-lock')
    acquired=False; waited=0.0; maxwait=1500.0
    while not acquired and waited<maxwait:
        try:
            lock.mkdir(); acquired=True
        except FileExistsError:
            time.sleep(0.02); waited+=0.02
    if not acquired: raise SystemExit('lock timeout; another lane retained /tmp/dsh46-runtime-lock')
    lock_acquired=utc()
    (lock/'owner').write_text(f'lane=right-sidebar-start-cards-residual\npid={os.getpid()}\nacquired={lock_acquired}\n')
    log('ui_lock_acquired',wait_seconds=waited)
    p=None; session_opened=False; launch_at=None; start_shot_at=None; more_shot_at=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(RUN/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_DESKTOP_HOST':HOST_BIN,'HOME':str(RUN/'home')})
        out=(RUN/'dsh-gpui.stdout.log').open('wb'); err=(RUN/'dsh-gpui.stderr.log').open('wb')
        launch_at=utc(); p=subprocess.Popen([GUI_BIN],cwd=str(RUN/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at)
        time.sleep(8)
        x,y,w,h=metrics(p.pid)
        gui('click',x+500,y+300); time.sleep(.5); gui('click',x+500,y+300); time.sleep(.8)
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        gui('key',48); time.sleep(.5); gui('key',36); time.sleep(2.0)
        dismiss_notice(2)
        time.sleep(20)
        pre=shot('10-pre-session.png'); log('screenshot',file='10-pre-session.png',sha256=hashlib.sha256(pre).hexdigest(),bytes=len(pre))
        for attempt in range(1,13):
            x,y,w,h=metrics(p.pid)
            dismiss_notice(1)
            gui('click',x+118,y+113); time.sleep(.4); gui('click',x+118,y+113)
            time.sleep(10)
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
                start_shot_at=utc()
                log('screenshot',file='11-start-guide.png',sha256=hashlib.sha256(after).hexdigest(),bytes=len(after),screenshot_at=start_shot_at)
                session_opened=True
                break
        for probe in [RUN/'probe-before.png',RUN/'probe-after.png']:
            try: probe.unlink()
            except FileNotFoundError: pass
        if not session_opened:
            fail=shot('11-start-guide-unopened.png')
            log('dock_never_opened')
        else:
            x,y,w,h=metrics(p.pid); mx=x+w-150; my=round(y+h*0.62)
            gui('click',mx,my); time.sleep(.8)
            more=shot('12-more-click.png')
            more_shot_at=utc(); log('screenshot',file='12-more-click.png',sha256=hashlib.sha256(more).hexdigest(),bytes=len(more),screenshot_at=more_shot_at)
            # Crop right-dock evidence. Coordinates are screen pixels, not window-relative; capture display is 1600 wide here.
            sx,sy,sw,sh=x,y,w,h
            try:
                ffmpeg_crop(RUN/'11-start-guide.png',RUN/'11-start-guide-rightcrop540.png',sx+sw-540,sy,540,sh)
                ffmpeg_crop(RUN/'11-start-guide.png',RUN/'11-cards-zoom.png',sx+sw-455,sy+285,430,330,'860:660')
                ffmpeg_crop(RUN/'11-start-guide.png',RUN/'11-files-chip-zoom.png',sx+sw-455,sy+300,440,96,'880:192')
            except Exception as e: log('crop_error',error=str(e))
        log('runtime_complete',opened=session_opened)
    finally:
        if p and p.poll() is None:
            try:
                gui('activate',p.pid); gui('key',12,'command down'); time.sleep(1.2)
            except Exception: pass
        if p and p.poll() is None:
            try: os.killpg(os.getpgid(p.pid),signal.SIGTERM); log('terminated')
            except Exception: pass
        released=utc()
        try:
            try: (lock/'owner').unlink()
            except FileNotFoundError: pass
            lock.rmdir(); log('ui_lock_released',released_at=released)
        except Exception as e: log('lock_release_error',error=str(e))
        for name in ['home','instance','user-data','workspace']:
            try: shutil.rmtree(RUN/name)
            except Exception:
                time.sleep(2)
                try: shutil.rmtree(RUN/name)
                except Exception: pass
    shots={}
    for p2 in sorted(RUN.glob('*.png')): shots[p2.name]=png_info(p2)
    backend='unknown'
    try:
        stderr=(RUN/'dsh-gpui.stderr.log').read_text(errors='replace')
        backend='ready' if ('Ready' in stderr or 'ready' in stderr) else 'no explicit ready marker found'
    except FileNotFoundError: pass
    summary={'generated_at':utc(),'binary':GUI_BIN,'binary_built_at':verification['built_at'],'binary_sha256':verification['binaries']['dsh-gpui']['sha256'],'manifest_candidate_commit':verification['candidate_commit'],'lock':{'path':'/tmp/dsh46-runtime-lock','acquired_at':lock_acquired,'released_at':released,'owner_pid':os.getpid(),'wait_seconds':waited},'launch_at':launch_at,'process_id':p.pid if p else None,'backend':backend,'start_guide_screenshot_at':start_shot_at,'more_click_screenshot_at':more_shot_at,'session_opened':session_opened,'screenshots':shots}
    (RUN/'runtime-summary.json').write_text(json.dumps(summary,indent=2))
    print(json.dumps({'status':'done','opened':session_opened,'summary':str(RUN/'runtime-summary.json')}))

if __name__=='__main__': main()
