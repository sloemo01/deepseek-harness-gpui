#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, shutil, hashlib, datetime, signal

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/composer-submit-draft')
TMP=pathlib.Path('/tmp/dsh40-composer-submit-draft-runtime')
GUI=ART/'macgui.py'
LOCK=pathlib.Path('/tmp/dsh40-ui-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet40-runtime/build-manifest.json')
COMMIT='b94d86436aaa20a324f00ddacd43788c1bc2ffb0'
ACTIONS=ART/'runtime-actions.jsonl'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action, **kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid): return tuple(int(x) for x in gui('metrics',pid).split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y)
def shot(pid,name,region=None):
    path=ART/name
    if region:
        x,y,w,h=metrics(pid)
        rx,ry,rw,rh=region
        gui('shotregion',path,x+w*rx,y+h*ry,w*rw,h*rh)
    else: gui('shot',path)
    data=path.read_bytes() if path.exists() else b''
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),region=region)
def key(code,*mods): log('key',code=code,mods=mods); gui('key',code,*mods)
def type_text(text,label):
    log('type',label=label,chars=len(text),text=text); gui('type',text)
def acquire_lock():
    deadline=time.time()+600
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(f'composer-submit-draft {os.getpid()} {utc()}')
            log('ui_lock_acquired')
            return
        except FileExistsError:
            time.sleep(2)
    raise RuntimeError('timed out waiting for /tmp/dsh40-ui-lock')
def release_lock():
    try: (LOCK/'owner').unlink(missing_ok=True); LOCK.rmdir(); log('ui_lock_released')
    except Exception as e: log('ui_lock_release_error',error=str(e))
def find_host_pid(root):
    r=subprocess.run(['ps','-axo','pid=,ppid=,args='],text=True,capture_output=True)
    matches=[]
    for line in r.stdout.splitlines():
        parts=line.strip().split(None,2)
        if len(parts)==3 and 'desktop-host' in parts[2] and str(root/'isolated-home') in parts[2]: matches.append(int(parts[0]))
    return matches[0] if matches else None
def summarize_sessions(root):
    sroot=root/'isolated-home/profiles/desktop/desktop-backend/sessions'
    files=sorted(sroot.glob('**/session.v4.jsonl*'),key=lambda p:p.stat().st_mtime) if sroot.exists() else []
    events=[]; source=''
    for src in files[-1:]:
        source=str(src)
        try:
            if src.suffix=='.zstd':
                z=subprocess.run(['zstd','-d','-c',str(src)],capture_output=True)
                data=z.stdout.decode(errors='replace')
            else: data=src.read_text(errors='replace')
            for line in data.splitlines():
                try: events.append(json.loads(line))
                except Exception: pass
        except Exception as e: log('session_read_error',error=str(e),source=source)
    counts={}; user=[]; errors=[]
    for e in events:
        t=e.get('type','?'); counts[t]=counts.get(t,0)+1
        d=e.get('data') or {}
        if t=='agent/inbox/spliced':
            for row in d.get('inserted') or []:
                if row.get('role')=='user': user.append(''.join(c.get('text','') for c in row.get('content',[]) if c.get('type')=='text'))
    summary={'source_in_temporary_profile':source,'event_count':len(events),'event_counts':counts,'user_texts':user,'copied_raw':False}
    raw='\n'.join(json.dumps(e,separators=(',',':')) for e in events)
    if len(raw)<300000:
        (ART/'runtime-session-events.jsonl').write_text(raw+'\n')
        summary['copied_raw']=True
    (ART/'runtime-session-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True))
    log('session_summary',**summary)

def main():
    manifest=json.loads(MANIFEST.read_text())
    pre={'checked_utc':utc(),'manifest':str(MANIFEST),'central_commit_matches':manifest.get('central_commit')==COMMIT,'binaries':{}}
    if not pre['central_commit_matches']: raise SystemExit('manifest central_commit mismatch')
    for name,entry in manifest['binaries'].items():
        p=pathlib.Path(entry['path']); actual=sha(p)
        pre['binaries'][name]={'path':str(p),'sha256':actual,'sha256_matches':actual==entry['sha256'],'size_bytes':p.stat().st_size,'mtime_epoch':p.stat().st_mtime,'manifest_mtime_utc':entry['mtime_utc']}
        if actual!=entry['sha256']: raise SystemExit(f'{name} sha256 mismatch')
    (ART/'runtime-preflight.json').write_text(json.dumps(pre,indent=2,sort_keys=True))
    if TMP.exists(): shutil.rmtree(TMP)
    (TMP/'isolated-home/profiles/desktop/desktop-backend').mkdir(parents=True)
    (TMP/'instance').mkdir(); (TMP/'user-data').mkdir()
    shutil.copy2(ART/'seed-settings.json',TMP/'isolated-home/profiles/desktop/desktop-backend/settings.json')
    result={'started_utc':utc(),'binary_built_at':manifest.get('binary_built_at'),'launch_timestamp':'','screenshots':[],'steps':{},'lock':'not-acquired'}
    acquire_lock(); result['lock']='acquired'
    proc=None
    try:
        env=os.environ.copy()
        env.update({'DSH_HOME':str(TMP/'isolated-home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_DESKTOP_HOST':'/Users/devin/dsh-fleet40-runtime/bin/dsh'})
        out=(ART/'dsh-gpui.stdout.log').open('wb'); err=(ART/'dsh-gpui.stderr.log').open('wb')
        launch_utc=utc(); result['launch_timestamp']=launch_utc
        proc=subprocess.Popen(['/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui'],cwd='/tmp',env=env,stdout=out,stderr=err,start_new_session=True)
        log('launch',pid=proc.pid,launch_utc=launch_utc,binary='/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui')
        deadline=time.time()+35; ready=False
        while time.time()<deadline:
            try: text=(ART/'dsh-gpui.stderr.log').read_text(errors='replace')
            except FileNotFoundError: text=''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.25)
        result['steps']['backend_ready']=ready; result['steps']['process_exit_after_boot']=proc.poll()
        time.sleep(1.5); gui('activate',proc.pid)
        shot(proc.pid,'01-connected-hero.png'); shot(proc.pid,'01z-hero-composer.png',(.25,.35,.5,.32))
        # Happy-path text submission: exact nonempty draft should clear after host admission.
        click_rel(proc.pid,.47,.50,'hero-composer')
        type_text('FLEET40 happy composer probe','happy-draft')
        shot(proc.pid,'02-happy-before-enter.png',(.25,.35,.5,.35))
        key(36)
        time.sleep(.25); shot(proc.pid,'03-happy-250ms-after-enter.png')
        time.sleep(1.5); shot(proc.pid,'04-happy-1750ms-after-enter.png'); shot(proc.pid,'04z-happy-composer.png',(.20,.72,.60,.26))
        # Best-effort in-flight mutation probe. The same AppleScript calls submit then type drift with minimal intervening latency.
        click_rel(proc.pid,.47,.86,'session-composer')
        type_text('FLEET40 freeze probe','freeze-draft')
        log('freeze_probe_submit_then_type')
        subprocess.run(['osascript','-e','tell application "System Events" to key code 36','-e','tell application "System Events" to keystroke "DRIFT"'],check=False)
        time.sleep(.18); shot(proc.pid,'05-freeze-180ms-after-enter.png'); shot(proc.pid,'05z-freeze-composer.png',(.20,.72,.60,.26))
        time.sleep(1.2); shot(proc.pid,'06-freeze-1380ms-after-enter.png'); shot(proc.pid,'06z-freeze-composer.png',(.20,.72,.60,.26))
        # Remove any probe draft without submitting it.
        key(0,'command down'); key(51)
        time.sleep(.2)
        # Failure preservation probe: kill the supervised host after typing, then submit before disconnect chrome can settle.
        click_rel(proc.pid,.47,.86,'session-composer-failure')
        type_text('FLEET40 failure preservation probe','failure-draft')
        hostpid=find_host_pid(TMP); log('failure_probe_host_lookup',pid=hostpid)
        if hostpid:
            os.kill(hostpid,signal.SIGKILL)
        key(36)
        time.sleep(.35); shot(proc.pid,'07-failure-350ms-after-enter.png'); shot(proc.pid,'07z-failure-composer.png',(.20,.72,.60,.26))
        time.sleep(1.4); shot(proc.pid,'08-failure-1750ms-after-enter.png'); shot(proc.pid,'08z-failure-composer.png',(.20,.72,.60,.26))
        summarize_sessions(TMP)
        result['steps']['completed_actions']=True
        try:
            gui('activate',proc.pid); key(12,'command down')
        except Exception as e: log('quit_key_error',error=str(e))
        deadline=time.time()+8
        while time.time()<deadline and proc.poll() is None: time.sleep(.25)
        result['steps']['exit_after_quit']=proc.poll()
        if proc.poll() is None:
            proc.terminate(); time.sleep(1)
        if proc.poll() is None: proc.kill()
        result['finished_utc']=utc()
    finally:
        if proc is not None and proc.poll() is None:
            proc.kill()
        release_lock()
        # Keep only screenshots/logs/JSON in the artifact. The isolated profile is temporary runtime state.
        shutil.rmtree(TMP,ignore_errors=True)
        (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True))
    print(json.dumps(result))

if __name__=='__main__':
    try: main()
    except Exception as e:
        log('fatal',error=str(e))
        raise
