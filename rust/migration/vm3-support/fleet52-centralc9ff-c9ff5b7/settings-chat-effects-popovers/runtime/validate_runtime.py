#!/usr/bin/env python3
import json, os, pathlib, subprocess, time, shutil, hashlib, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/settings-chat-effects-popovers')
RUN=ART/'runtime'; TMP=pathlib.Path('/tmp/dsh52-settings-chat-effects-runtime'); LOG=RUN/'actions.jsonl'
GUI_SWIFT=RUN/'ui-driver.swift'
CANDIDATE='c9ff5b7565c004d124b2c523119c712b01256938'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json')
TARGET=pathlib.Path('/Users/devin/dsh-fleet52-runtime')
LOCK=pathlib.Path('/tmp/dsh52-runtime-lock')

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def log(action,**kw):
    with LOG.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sh(cmd,check=True):
    r=subprocess.run(cmd,text=True,capture_output=True)
    log('cmd',cmd=cmd,returncode=r.returncode,stdout=r.stdout.strip()[-300:],stderr=r.stderr.strip()[-300:])
    if check and r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def gui(*args): return sh(['swift',str(GUI_SWIFT),*map(str,args)])
def osa(script): return sh(['osascript','-e',script])
def activate(pid): return osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')
def metrics(pid):
    script='''tell application "System Events"
tell (first process whose unix id is PID)
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''.replace('PID',str(pid))
    out=osa(script)
    return tuple(int(float(x)) for x in out.split(','))
def key(code,*mods):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    return osa(f'tell application "System Events" to key code {code}{using}')
def shot(name):
    p=RUN/name; sh(['/usr/sbin/screencapture','-x',str(p)])
    data=p.read_bytes(); log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),at=utc())
    return p

def scan_settings():
    hits=[]
    for base in [TMP/'home',TMP/'instance',TMP/'runtime-dir',TMP/'project',TMP/'user-data']:
        if not base.exists(): continue
        for p in base.rglob('*'):
            try:
                if not p.is_file() or p.stat().st_size>1024*1024: continue
                data=p.read_text(errors='ignore')
                keys=['defaultPreset','linkOpening','performanceUsage','transcriptView','collapseTiming','foldedReplies','welcomeNoticeVersion']
                if any(k in data for k in keys):
                    excerpt=[]
                    for line in data.splitlines():
                        if any(k in line for k in keys+['revision']): excerpt.append(line[:500])
                    hits.append({'path':str(p.relative_to(TMP)),'size':p.stat().st_size,'excerpt':excerpt[:100]})
            except Exception: pass
    (RUN/'settings-persistence-scan.json').write_text(json.dumps({'utc':utc(),'hits':hits},indent=1))
    log('settings_persistence_scan',hits=len(hits))

def main():
    LOG.write_text('')
    m=json.loads(MANIFEST.read_text())
    if m.get('candidate_commit')!=CANDIDATE: raise SystemExit('candidate commit mismatch')
    verification={}
    for name in ['dsh','dsh-gpui']:
        path=TARGET/name; expected=m['files'][name]
        data=path.read_bytes(); digest=hashlib.sha256(data).hexdigest()
        verification[name]={'path':str(path),'sha256':digest,'sha256_match':digest==expected['sha256'],'size':len(data),'size_match':len(data)==expected['size'],'mtime':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime(path.stat().st_mtime))}
        log('binary_verify',binary=name,**verification[name])
        if digest!=expected['sha256'] or len(data)!=expected['size']: raise SystemExit(name+' binary mismatch')
    (RUN/'binary-verification.json').write_text(json.dumps({'manifest':m,'verified_at':utc(),'binaries':verification},indent=1))
    for name in ['home','instance','user-data','workspace','runtime-dir','project']:
        p=TMP/name
        if p.exists(): shutil.rmtree(p)
        p.mkdir(parents=True)
    (TMP/'runtime-dir'/'package.json').write_text('{"type":"module"}\n')
    backend_dir=TMP/'project'/'desktop-backend'
    backend_dir.mkdir(parents=True,exist_ok=True)
    (backend_dir/'settings.json').write_text(json.dumps({'ui-settings-general': {'value': {'welcomeNoticeVersion': '2026-09-28.1'}, 'revision': 1}},indent=1))
    acquired=False; started=time.time(); polls=0
    while not acquired and time.time()-started < 900:
        try:
            LOCK.mkdir()
            (LOCK/'owner').write_text(f'lane=settings-chat-effects-popovers\npid={os.getpid()}\nacquired={utc()}\n')
            acquired=True
        except FileExistsError:
            polls+=1
            if polls == 1 or polls % 600 == 0: log('runtime_lock_wait',poll=polls,at=utc())
            time.sleep(0.1)
    if not acquired:
        log('runtime_blocked',reason='runtime lock remained owned by other lanes',polls=polls)
        print(json.dumps({'status':'blocked','reason':'runtime-lock'})); return
    log('runtime_lock_acquired',wait_polls=polls)
    p=None
    try:
        env=os.environ.copy()
        env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),
                    'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_RUNTIME_DIR':str(TMP/'runtime-dir'),
                    'DSH_RUNTIME_DIR':str(TMP/'runtime-dir'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
                    'DSH_DESKTOP_HOST':str(TARGET/'dsh'),'HOME':str(TMP/'home')})
        out=(RUN/'dsh-gpui.stdout.log').open('wb'); err=(RUN/'dsh-gpui.stderr.log').open('wb')
        launch_at=utc(); p=subprocess.Popen([str(TARGET/'dsh-gpui')],cwd=str(TMP/'workspace'),env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=p.pid,launch_at=launch_at,binary=str(TARGET/'dsh-gpui'),binary_built_at=m.get('built_at'))
        ready=False
        for _ in range(60):
            try:
                txt=(RUN/'dsh-gpui.stderr.log').read_text(errors='ignore')
                if 'backend Ready' in txt: ready=True; break
                if 'backend Error' in txt: break
            except Exception: pass
            if p.poll() is not None: break
            time.sleep(1)
        log('backend_ready',ready=ready,at=utc())
        if not ready: raise RuntimeError('backend not ready')
        time.sleep(5)
        try: activate(p.pid)
        except Exception as e: log('activate_error',error=str(e))
        time.sleep(.5)
        key(43,'command down'); time.sleep(1.8)
        try: log('window_metrics',value=metrics(p.pid))
        except Exception as e: log('window_metrics_error',error=str(e))
        shot('01-settings-general.png')
        coordfile=RUN/'coordinates.json'
        deadline=time.time()+65
        while time.time()<deadline and not coordfile.exists(): time.sleep(1)
        coords={}
        if coordfile.exists():
            coords=json.loads(coordfile.read_text())
            log('coordinates_loaded',coords=coords)
        perm=coords.get('permission',[1115,346]); outside=coords.get('outside',[650,680]); full=coords.get('fullAccess',[1115,455]); ack=coords.get('riskAck',[626,604]); enable=coords.get('riskEnable',[935,710])
        gui('click',*perm); time.sleep(1.0)
        log('click',target='settings permission selector',x=perm[0],y=perm[1])
        shot('02-permission-menu-open.png')
        gui('click',*outside); time.sleep(.8)
        log('click',target='outside permission menu',x=outside[0],y=outside[1])
        shot('03-permission-menu-after-outside-click.png')
        gui('click',*perm); time.sleep(.7)
        gui('click',*full); time.sleep(1.0)
        log('click',target='Full access row',x=full[0],y=full[1])
        shot('04-full-access-confirmation.png')
        gui('click',*ack); time.sleep(.4)
        log('click',target='risk acknowledgement checkbox approximate',x=ack[0],y=ack[1])
        shot('05-risk-acknowledged.png')
        gui('click',*enable); time.sleep(1.2)
        log('click',target='risk enable approximate',x=enable[0],y=enable[1])
        shot('06-after-risk-enable.png')
        scan_settings()
        log('runtime_capture_complete',pid=p.pid,exit=p.poll())
    finally:
        if p and p.poll() is None:
            try: activate(p.pid); key(12,'command down'); time.sleep(1)
            except Exception as e: log('quit_key_error',error=str(e))
        if p and p.poll() is None:
            try: os.killpg(os.getpgid(p.pid),signal.SIGTERM); log('terminated_process_group',pid=p.pid)
            except Exception as e: log('terminate_error',error=str(e))
        scan_settings()
        for name in ['home','instance','user-data','workspace','runtime-dir','project']:
            shutil.rmtree(TMP/name, ignore_errors=True)
        try:
            for child in LOCK.iterdir(): child.unlink()
            LOCK.rmdir(); log('runtime_lock_released')
        except Exception as e: log('runtime_lock_release_error',error=str(e))
    print(json.dumps({'status':'captured'}))
if __name__=='__main__': main()
