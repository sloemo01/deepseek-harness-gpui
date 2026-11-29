#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/right-sidebar-start-cards-residual')
RUN=ART/'runtime'; LOG=RUN/'actions.jsonl'
GUI=RUN/'macgui.py'
CENTRAL='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
    RUN.mkdir(exist_ok=True)
    with LOG.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sh(args,**kw):
    log('command',argv=args)
    return subprocess.run(args,text=True,capture_output=True,**kw)
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    log('gui',args=list(map(str,args)),returncode=r.returncode,stdout=r.stdout.strip(),stderr=r.stderr.strip())
    if r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def shot(name):
    p=RUN/name; gui('shot',p); data=p.read_bytes(); log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data)); return p
def find_binary(obj,base):
    if isinstance(obj,dict):
        for k,v in obj.items():
            if isinstance(v,str) and pathlib.PurePath(v).name==base and pathlib.Path(v).exists(): return v
        for v in obj.values():
            got=find_binary(v,base)
            if got: return got
    if isinstance(obj,list):
        for v in obj:
            got=find_binary(v,base)
            if got: return got

def metrics(pid):
    out=gui('metrics',pid)
    vals=tuple(int(float(x.strip().strip('()'))) for x in out.strip().strip('()').split(','))
    log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3])
    return vals

def main():
    if not MANIFEST.exists(): raise SystemExit('manifest absent')
    m=json.loads(MANIFEST.read_text())
    (RUN/'manifest.snapshot.json').write_text(json.dumps(m,indent=2,sort_keys=True))
    if m.get('candidate_commit')!=CENTRAL and m.get('central_commit')!=CENTRAL: raise SystemExit(f"central commit mismatch: {m.get('central_commit')}")
    gui_bin=find_binary(m,'dsh-gpui')
    host_bin=find_binary(m,'dsh')
    if not gui_bin:
        # conventional fallback inside runtime dir
        for p in MANIFEST.parent.rglob('dsh-gpui'):
            if p.is_file() and os.access(p,os.X_OK): gui_bin=str(p); break
    if not host_bin:
        sibling=pathlib.Path(gui_bin or '').with_name('dsh')
        if sibling.exists(): host_bin=str(sibling)
    if not gui_bin or not host_bin: raise SystemExit(f'binaries not found gui={gui_bin} host={host_bin}')
    info={}
    for name,path in [('dsh-gpui',gui_bin),('dsh',host_bin)]:
        b=pathlib.Path(path).read_bytes(); st=pathlib.Path(path).stat()
        info[name]={'path':path,'sha256':hashlib.sha256(b).hexdigest(),'mtime':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(st.st_mtime)),'bytes':len(b)}
    mismatches=[]
    for name,path in [('dsh-gpui',gui_bin),('dsh',host_bin)]:
        expect=(m.get('binaries') or {}).get(name) or {}
        got=info[name]
        if expect.get('sha256') and expect.get('sha256') != got['sha256']: mismatches.append({'binary':name,'field':'sha256','expected':expect.get('sha256'),'actual':got['sha256']})
        exp_mt=(expect.get('mtime_utc') or '')[:19]
        if exp_mt and exp_mt != got['mtime'][:19]: mismatches.append({'binary':name,'field':'mtime_utc','expected':expect.get('mtime_utc'),'actual':got['mtime']})
    verification={'manifest_central_commit':m.get('central_commit'),'manifest_built_at':m.get('binary_built_at') or m.get('built_at') or m.get('build_finished_at') or '',**info,'mismatches':mismatches}
    (RUN/'binary-verification.json').write_text(json.dumps(verification,indent=2))
    if mismatches: raise SystemExit('binary mismatch: '+json.dumps(mismatches))
    log('binary_verified',**{k:v for k,v in info.items()})
    for name in ['home','instance','user-data','workspace']:
        p=RUN/name
        if p.exists() or p.is_symlink(): shutil.rmtree(p)
        p.mkdir(parents=True)
    # Reuse the already-materialized immutable desktop plugin payload through a
    # symlink. This is runtime code, not session state, and avoids duplicating a
    # ~720MB node_modules tree on the scarce shared disk. Session/profile data
    # itself remains isolated under this lane's runtime directory.
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload/'.dsh-payload-complete.json').exists():
        payload_parent=RUN/'home'/'legacy-plugin-payload'
        payload_parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared_payload,payload_parent/shared_payload.name)
        log('shared_payload_symlinked',path=str(shared_payload))
    # Serialize all GUI driving. Hold the mkdir lock only for launch+input+shots.
    lock=pathlib.Path('/tmp/dsh44-runtime-lock')
    acquired=False; waits=0
    while not acquired and waits<600:
        try: lock.mkdir(); acquired=True
        except FileExistsError:
            waits+=1; time.sleep(1)
    if not acquired: raise SystemExit('ui lock wait timed out')
    (lock/'owner').write_text(f'lane=right-sidebar-start-cards-residual\npid={os.getpid()}\nacquired={utc()}\n'); log('ui_lock_acquired',wait_seconds=waits)
    p=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(RUN/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(RUN/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(RUN/'user-data'),'DSH_DESKTOP_HOST':host_bin,'HOME':str(RUN/'home')})
        out=(RUN/'dsh-gpui.stdout.log').open('wb'); err=(RUN/'dsh-gpui.stderr.log').open('wb')
        launch_at=utc(); p=subprocess.Popen([gui_bin],cwd=str(RUN/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at,binary=gui_bin)
        time.sleep(7)
        x,y,w,h=metrics(p.pid)
        # Click the window body twice: the first click activates the non-focused
        # GPUI process, the second is delivered to the surface.
        gui('click',x+500,y+300); time.sleep(.5); gui('click',x+500,y+300); time.sleep(.8)
        try: gui('activate',p.pid)
        except Exception as e: log('activate_error',error=str(e))
        # Dismiss the first-run Preview Notice through its keyboard contract:
        # Tab moves title focus to Continue and scrolls it into view; Enter acknowledges.
        gui('key',48); time.sleep(.5); gui('key',36); time.sleep(2.0)
        metrics(p.pid)
        shot('01-after-launch.png')
        base=(RUN/'01-after-launch.png').read_bytes()
        opened=False
        # Backend cold start materializes the desktop profile payload. Retry the
        # visible New Session control, then probe whether command-J changes the
        # pixels. Exact before/after PNG equality is a no-op signal; a changed
        # image within this two-second interval means the key reached the app.
        for attempt in range(1,11):
            x,y,w,h=metrics(p.pid)
            # New Session is in the left rail near the top of a fresh shell.
            gui('click',x+118,y+113); time.sleep(.35); gui('click',x+118,y+113)
            time.sleep(8 if attempt==1 else 12)
            probe_before=RUN/'probe-before.png'; probe_after=RUN/'probe-after.png'
            gui('shot',probe_before); before=probe_before.read_bytes()
            gui('key',38,'command down')
            time.sleep(1.4)
            gui('shot',probe_after); after=probe_after.read_bytes()
            log('open_probe',attempt=attempt,before_sha256=hashlib.sha256(before).hexdigest(),after_sha256=hashlib.sha256(after).hexdigest(),changed=before!=after)
            if before!=after:
                (RUN/'02-start-guide.png').write_bytes(after)
                log('screenshot',file='02-start-guide.png',sha256=hashlib.sha256(after).hexdigest(),bytes=len(after))
                opened=True
                break
        for probe in [RUN/'probe-before.png',RUN/'probe-after.png']:
            try: probe.unlink()
            except FileNotFoundError: pass
        if not opened:
            # Preserve the final no-op probe as evidence and do not click blindly.
            shot('02-start-guide-unopened.png')
            raise RuntimeError('right dock did not open after New Session/command-J probes')
        metrics(p.pid)
        # Click the expected More-tools card center in a minimum-width right dock.
        # This click is evidence for interaction only; static geometry remains authoritative.
        x,y,w,h=metrics(p.pid); mx=x+w-150; my=round(y+h*0.62)
        gui('click',mx,my); time.sleep(.8); shot('03-more-click-candidate.png')
        log('runtime_capture_complete',pid=p.pid,exit=p.poll())
    finally:
        if p and p.poll() is None:
            try:
                gui('activate',p.pid); gui('key',12,'command down')
                time.sleep(1.2)
            except Exception as e: log('quit_key_error',error=str(e))
        if p and p.poll() is None:
            try: os.killpg(os.getpgid(p.pid),signal.SIGTERM); log('terminated_process_group',pid=p.pid)
            except Exception as e: log('terminate_error',error=str(e))
        try:
            try: (lock/'owner').unlink()
            except FileNotFoundError: pass
            lock.rmdir(); log('ui_lock_released')
        except Exception as e: log('ui_lock_release_error',error=str(e))
        # Disk-critical fleet correction: runtime state is not evidence. Keep only
        # screenshots/logs/JSON and remove isolated homes, instance data, and workspaces.
        for name in ['home','instance','user-data','workspace']:
            try:
                shutil.rmtree(RUN/name)
                log('runtime_state_removed',name=name)
            except FileNotFoundError:
                pass
            except Exception as e:
                log('runtime_state_remove_error',name=name,error=str(e))
                try:
                    time.sleep(2); shutil.rmtree(RUN/name); log('runtime_state_removed_retry',name=name)
                except Exception as e2:
                    log('runtime_state_remove_retry_error',name=name,error=str(e2))
    print(json.dumps({'status':'captured','pid':p.pid if p else None,'binary':gui_bin}))

if __name__=='__main__': main()
