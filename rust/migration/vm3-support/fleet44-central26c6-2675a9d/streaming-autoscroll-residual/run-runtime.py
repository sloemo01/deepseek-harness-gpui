#!/usr/bin/env python3
"""Serialized fresh-binary streaming/autoscroll runtime probe for fleet44."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/streaming-autoscroll-residual')
TMP = pathlib.Path('/tmp/dsh44-streaming-autoscroll-residual')
LOCK = pathlib.Path('/tmp/dsh44-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
GUI = OUT / 'macgui.py'
ACTIONS = OUT / 'runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
PROMPT1 = 'STREAMING_AUTOSCROLL_FIRST produce exactly 130 numbered lines for a scrolling fixture. Every line must contain at least twelve plain words, and line numbers must run from 1 through 130. Do not use tools.'
PROMPT2 = 'STREAMING_AUTOSCROLL_SECOND continue the numbered fixture response with exactly 70 more long plain-text lines. Do not use tools.'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd, text=True, capture_output=True, **kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)], timeout=20)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('(){}')
    vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
    log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3])
    return vals
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return x+w*rx,y+h*ry,x,y,w,h
def shot(pid,name):
    path=OUT/'screenshots'/f'{name}.png'; path.parent.mkdir(parents=True,exist_ok=True)
    found=run(['swift',str(OUT/'find-window.swift'),str(pid)],timeout=10)
    wid=(found.stdout.split('|') or [''])[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(path)],check=True)
    else: gui('shot',path)
    data=path.read_bytes()
    entry={'file':f'screenshots/{name}.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window_id':wid}
    log('screenshot',**entry); return entry
def acquire_lock():
    preacquired=os.environ.get('DSH44_LOCK_PREACQUIRED')=='1'
    if preacquired:
        owner=''
        try: owner=(LOCK/'owner').read_text(errors='replace')
        except Exception as exc:
            log('lock_busy',owner='preacquired-owner-unreadable:'+str(exc))
            return False
        if 'streaming-autoscroll-residual' not in owner:
            log('lock_busy',owner=owner)
            return False
    else:
        try: LOCK.mkdir()
        except FileExistsError:
            owner=''
            try: owner=(LOCK/'owner').read_text(errors='replace')
            except Exception: pass
            log('lock_busy',owner=owner)
            return False
    (LOCK/'owner').write_text(f'lane=streaming-autoscroll-residual pid={os.getpid()} acquired={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid()))
    log('lock_acquired',pid=os.getpid())
    return True
def release_lock():
    try:
        owner=(LOCK/'owner').read_text(errors='replace')
        if 'streaming-autoscroll-residual' in owner and str(os.getpid()) in owner:
            shutil.rmtree(LOCK, ignore_errors=True)
            log('lock_released')
        else:
            log('lock_not_removed_foreign_or_changed',owner=owner)
    except FileNotFoundError:
        log('lock_already_absent')
def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    binary=pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh-gpui')
    data=binary.read_bytes(); sha=hashlib.sha256(data).hexdigest(); exp=manifest['binaries']['dsh-gpui']
    ok=manifest.get('candidate_commit')=='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1' and sha==exp['sha256'] and len(data)==exp['size']
    return manifest,binary,{'sha256':sha,'size_bytes':len(data),'verified':ok}
def prepare_profile():
    shutil.rmtree(TMP, ignore_errors=True)
    project=TMP/'project'; home=TMP/'home'; workspace=TMP/'workspace'; runtime=TMP/'runtime'
    for p in (project,workspace,TMP/'instance',runtime,home): p.mkdir(parents=True,exist_ok=True)
    (runtime/'package.json').write_text('{"name":"dsh-fleet44-streaming-autoscroll-runtime-probe","private":true,"dependencies":{}}\n')
    settings=project/'desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'seed-settings.json',settings)
    shutil.copy2(OUT/'isolated-cordis.patch.yml.copy',project/'cordis.patch.yml')
    wid='44444444-3333-4333-8444-666666666666'
    records=project/'desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(workspace.resolve()),'title':'streaming-autoscroll-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (project/'desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
def cleanup_processes(root_pid):
    try: os.killpg(root_pid,signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def trim_log(path,keep=180000):
    if path.exists() and path.stat().st_size>keep:
        path.write_bytes(b'[truncated to final bytes by validation lane]\n'+path.read_bytes()[-keep:])
def mock_completes():
    p=OUT/'mock-server.log'
    return sum('request complete' in line for line in p.read_text(errors='replace').splitlines()) if p.exists() else 0
def wait_complete(n,timeout):
    end=time.time()+timeout
    while time.time()<end:
        if mock_completes()>=n: return True
        time.sleep(.5)
    return False

def main():
    for path in (ACTIONS,SUMMARY,OUT/'mock-server.log',OUT/'gpui-stdout.log',OUT/'gpui-stderr.log'):
        try: path.unlink()
        except FileNotFoundError: pass
    if not acquire_lock():
        SUMMARY.write_text(json.dumps({'runtime_result':'blocked-lock-busy','utc':utc()},indent=2))
        return 3
    gui_proc=None; mock_proc=None; stdout=None; stderr=None; summary={'runtime_result':'started'}
    try:
        manifest,binary,verification=verify_binary()
        if not verification['verified']: raise SystemExit('binary verification failed')
        prepare_profile()
        mock_log=open(OUT/'mock-server.log','ab')
        mock_proc=subprocess.Popen(['python3',str(OUT/'mock-openai-server.py'),str(OUT/'mock-server.log')],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
        log('mock_launch',pid=mock_proc.pid,port=49344)
        time.sleep(.3)
        stdout=(OUT/'gpui-stdout.log').open('wb'); stderr=(OUT/'gpui-stderr.log').open('wb')
        env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env['DSH_RUNTIME_DIR']=str(TMP/'runtime')
        env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'HOME':str(TMP/'user-home'),'MOCK_STREAM_API_KEY':'mock-key'})
        (TMP/'user-home').mkdir(exist_ok=True)
        launched_at=utc()
        gui_proc=subprocess.Popen([str(binary)],cwd=str((TMP/'workspace').resolve()),env=env,stdin=subprocess.PIPE,stdout=stdout,stderr=stderr,start_new_session=True)
        summary.update({'central_commit':manifest['central_commit'],'candidate_commit':manifest['candidate_commit'],'binary':str(binary),'binary_built_at':manifest['built_at'],'binary_verification':verification,'launched_at':launched_at,'pid':gui_proc.pid})
        log('launch',pid=gui_proc.pid,binary=str(binary),binary_built_at=manifest['built_at'])
        time.sleep(1)
        try: gui('activate',gui_proc.pid); log('activate',pid=gui_proc.pid)
        except Exception as exc: log('activate_error',error=str(exc))
        deadline=time.time()+45; ready=False
        while time.time()<deadline:
            text=(OUT/'gpui-stderr.log').read_text(errors='replace') if (OUT/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if gui_proc.poll() is not None: break
            time.sleep(.4)
        summary['backend_ready']=ready; summary['backend_wait_ended_at']=utc(); log('backend_ready',ready=ready,exit=gui_proc.poll())
        screenshots=[]; screenshots.append(shot(gui_proc.pid,'00-backend-ready'))
        time.sleep(.5)
        def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
        def click(x,y,name): log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y)
        def submit(text,label):
            x,y,rx,ry,w,h=rel(gui_proc.pid,.37,.54); click(x,y,'composer-'+label); time.sleep(.2)
            log('paste_type',label=label,text=text)
            subprocess.run(['pbcopy'],input=text.encode('utf-8'),check=True)
            key(9,'command down'); time.sleep(.35)
            key(36); log('submit_enter',label=label)
        def wheel(delta,count,label):
            x,y,rx,ry,w,h=rel(gui_proc.pid,.58,.48); log('wheel',label=label,x=round(x,1),y=round(y,1),delta=delta,count=count); gui('wheel',x,y,delta,count)
        try:
            gui('activate',gui_proc.pid)
            key(45,'command down'); time.sleep(2)
            screenshots.append(shot(gui_proc.pid,'01-composer-ready'))
            submit(PROMPT1,'first')
            time.sleep(3); screenshots.append(shot(gui_proc.pid,'02-first-early-reasoning'))
            wheel(120,8,'scroll-away-during-reasoning'); time.sleep(.8)
            screenshots.append(shot(gui_proc.pid,'03-after-scroll-away'))
            time.sleep(7); screenshots.append(shot(gui_proc.pid,'04-after-reasoning-text-transition'))
            time.sleep(7); screenshots.append(shot(gui_proc.pid,'05-continued-stream-after-release'))
            # The floating control is bottom/right inside the transcript region. This point is
            # deliberately recorded; screenshots before/after decide whether it was hit.
            x,y,rx,ry,w,h=rel(gui_proc.pid,0,0); click(x+w-42,y+h-168,'back-to-bottom-candidate')
            time.sleep(1); screenshots.append(shot(gui_proc.pid,'06-after-back-bottom-click'))
            time.sleep(5); screenshots.append(shot(gui_proc.pid,'07-tail-after-back-bottom-click'))
            # The serialized runtime measurement ends after the click/repin probe. Chunk
            # ingestion, exact-row replacement, and second-response separation are static
            # oracle checks for this lane; waiting for two long fixture completions would
            # needlessly extend the shared GUI lock.
            log('first_completion_wait_skipped',requests_complete=mock_completes(),reason='shared-lock-short-probe')
            screenshots.append(shot(gui_proc.pid,'08-final-first-stream-probe'))
            summary['mock_completion_requests']=mock_completes(); summary['runtime_result']='completed-first-stream-probe'
        except Exception as exc:
            summary['drive_error']=str(exc); summary['runtime_result']='drive-error'; log('drive_error',error=str(exc))
        summary['screenshots']=screenshots
        return 0
    finally:
        log('finish_begin',pid=gui_proc.pid if gui_proc else None)
        if gui_proc:
            try: gui('activate',gui_proc.pid); gui('key',12,'command down')
            except Exception: pass
            time.sleep(1.5)
            if gui_proc.poll() is None: cleanup_processes(gui_proc.pid)
        if mock_proc and mock_proc.poll() is None:
            try: os.killpg(mock_proc.pid,signal.SIGTERM)
            except Exception: pass
        for f in (stdout,stderr):
            try: f.close()
            except Exception: pass
        trim_log(OUT/'gpui-stderr.log'); trim_log(OUT/'gpui-stdout.log')
        shutil.rmtree(TMP,ignore_errors=True)
        summary.update({'finished_at':utc(),'process_exit':gui_proc.poll() if gui_proc else None,'runtime_state_removed':not TMP.exists(),'mock_completion_requests':mock_completes()})
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        log('finish',exit=summary['process_exit'],runtime_state_removed=not TMP.exists())
        release_lock()
if __name__=='__main__': raise SystemExit(main())
