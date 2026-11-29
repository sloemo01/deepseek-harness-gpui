#!/usr/bin/env python3
"""Serialized fresh-binary streaming/autoscroll runtime probe for fleet45.

The NVIDIA secret is inherited only from the process environment; this script
never writes it to logs or artifacts.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/streaming-autoscroll-residual')
TMP = pathlib.Path('/tmp/dsh45-streaming-autoscroll-residual')
LOCK = pathlib.Path('/tmp/dsh45-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet45-runtime/build-manifest.json')
GUI = OUT / 'macgui.py'
ACTIONS = OUT / 'runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
PROMPT1 = 'STREAMING_AUTOSCROLL_FIRST produce exactly 160 numbered lines for a scrolling fixture. Start directly with line 1. Every line must contain at least fourteen plain words, and line numbers must run from 1 through 160. Do not use tools, markdown fences, headings, or commentary.'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd, text=True, capture_output=True, **kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)], timeout=20)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def cg_window(pid):
    try:
        found=run(['swift',str(OUT/'find-window.swift'),str(pid)],timeout=10).stdout.strip().splitlines()
    except Exception:
        return None
    if not found or not found[0].strip(): return None
    parts=found[0].split('|')
    if len(parts)<7: return None
    try:
        return {'id':parts[0],'pid':int(float(parts[1])),'owner':parts[2], 'x':float(parts[3]),'y':float(parts[4]),'w':float(parts[5]),'h':float(parts[6])}
    except Exception:
        return None
def metrics(pid):
    # Prefer Accessibility/System Events, but fleet44 showed that it can stop
    # exposing the live GPUI window while CoreGraphics still lists it. Fall back
    # to the exact on-screen CG window bounds rather than emitting coordinates.
    try:
        raw=gui('metrics',pid).strip().strip('(){}')
        vals=tuple(float(v.strip().strip('()')) for v in raw.split(','))
        if vals[2] > 0 and vals[3] > 0:
            log('window_metrics',source='accessibility',x=vals[0],y=vals[1],w=vals[2],h=vals[3])
            return vals
    except Exception as exc:
        log('window_metrics_accessibility_error',error=str(exc)[:300])
    win=cg_window(pid)
    if win and win['w'] > 0 and win['h'] > 0:
        vals=(win['x'],win['y'],win['w'],win['h'])
        log('window_metrics',source='coregraphics',x=vals[0],y=vals[1],w=vals[2],h=vals[3],window_id=win['id'])
        return vals
    log('window_metrics_unavailable',pid=pid)
    return (0.0,0.0,0.0,0.0)
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return x+w*rx,y+h*ry,x,y,w,h
def shot(pid,name):
    path=OUT/'screenshots'/f'{name}.png'; path.parent.mkdir(parents=True,exist_ok=True)
    win=cg_window(pid)
    wid=(win or {}).get('id','')
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+str(wid),str(path)],check=True)
    else: gui('shot',path)
    data=path.read_bytes()
    entry={'file':f'screenshots/{name}.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window_id':wid,'captured_at':utc()}
    log('screenshot',**entry); return entry
def acquire_lock():
    preacquired=os.environ.get('DSH45_LOCK_PREACQUIRED')=='1'
    if preacquired:
        try:
            owner=(LOCK/'owner').read_text(errors='replace')
            if 'streaming-autoscroll-residual' not in owner:
                log('lock_busy',owner='preacquired foreign owner: '+owner)
                return False
        except Exception as exc:
            log('lock_busy',owner='preacquired owner unreadable: '+str(exc))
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
    binary=pathlib.Path('/Users/devin/dsh-fleet45-runtime/dsh-gpui')
    data=binary.read_bytes(); sha=hashlib.sha256(data).hexdigest(); exp=manifest['binaries']['dsh-gpui']
    ok=manifest.get('candidate_commit')=='94dca89161d346718661593dcac0d0b06be36273' and sha==exp['sha256'] and len(data)==exp['size']
    return manifest,binary,{'sha256':sha,'size_bytes':len(data),'verified':ok,'verified_at':utc()}
def prepare_profile():
    shutil.rmtree(TMP, ignore_errors=True)
    project=TMP/'project'; home=TMP/'home'; workspace=TMP/'workspace'; runtime=TMP/'runtime'
    for p in (project,workspace,TMP/'instance',runtime,home): p.mkdir(parents=True,exist_ok=True)
    (runtime/'package.json').write_text('{"name":"dsh-fleet45-streaming-autoscroll-runtime-probe","private":true,"dependencies":{}}\n')
    settings=project/'desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'seed-settings.json',settings)
    shutil.copy2(OUT/'isolated-cordis.patch.yml.copy',project/'cordis.patch.yml')
    wid='45454545-3333-4333-8444-666666666666'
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

def main():
    for path in (ACTIONS,SUMMARY,OUT/'mock-server.log',OUT/'gpui-stdout.log',OUT/'gpui-stderr.log'):
        try: path.unlink()
        except FileNotFoundError: pass
    shots_dir=OUT/'screenshots'
    if shots_dir.exists(): shutil.rmtree(shots_dir)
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
        # NVIDIA_NIM_API_KEY is inherited if the validation controller supplied it.
        (TMP/'user-home').mkdir(exist_ok=True)
        launched_at=utc()
        gui_proc=subprocess.Popen([str(binary)],cwd=str((TMP/'workspace').resolve()),env=env,stdin=subprocess.PIPE,stdout=stdout,stderr=stderr,start_new_session=True)
        summary.update({'central_commit':manifest['central_commit'],'candidate_commit':manifest['candidate_commit'],'binary':str(binary),'binary_built_at':manifest['built_at'],'binary_verification':verification,'launched_at':launched_at,'pid':gui_proc.pid,'nvidia_key_supplied':bool(env.get('NVIDIA_NIM_API_KEY'))})
        log('launch',pid=gui_proc.pid,binary=str(binary),binary_built_at=manifest['built_at'])
        deadline=time.time()+45; ready=False
        while time.time()<deadline:
            text=(OUT/'gpui-stderr.log').read_text(errors='replace') if (OUT/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if gui_proc.poll() is not None: break
            time.sleep(.4)
        summary['backend_ready']=ready; summary['backend_wait_ended_at']=utc(); log('backend_ready',ready=ready,exit=gui_proc.poll())
        try: gui('activate',gui_proc.pid); log('activate',pid=gui_proc.pid)
        except Exception as exc: log('activate_error',error=str(exc)[:300])
        time.sleep(1)
        screenshots=[]; screenshots.append(shot(gui_proc.pid,'00-backend-ready'))
        def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
        def click(x,y,name): log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y)
        def submit(text,label):
            x,y,rx,ry,w,h=rel(gui_proc.pid,.55,.88); click(x,y,'composer-'+label); time.sleep(.2)
            log('paste_type',label=label,text_length=len(text))
            subprocess.run(['pbcopy'],input=text.encode('utf-8'),check=True)
            key(9,'command down'); time.sleep(.35)
            key(36); log('submit_enter',label=label)
        def wheel(delta,count,label):
            x,y,rx,ry,w,h=rel(gui_proc.pid,.58,.48); log('wheel',label=label,x=round(x,1),y=round(y,1),delta=delta,count=count); gui('wheel',x,y,delta,count)
        try:
            gui('activate',gui_proc.pid)
            time.sleep(1)
            screenshots.append(shot(gui_proc.pid,'01-composer-ready'))
            submit(PROMPT1,'first')
            # Capture early streaming, then attempt release repeatedly as the answer grows.
            time.sleep(4); screenshots.append(shot(gui_proc.pid,'02-early-stream'))
            wheel(120,10,'release-attempt-1'); time.sleep(3)
            screenshots.append(shot(gui_proc.pid,'03-after-release-attempt-1'))
            time.sleep(8); screenshots.append(shot(gui_proc.pid,'04-stream-after-release-1'))
            wheel(120,10,'release-attempt-2'); time.sleep(3)
            screenshots.append(shot(gui_proc.pid,'05-after-release-attempt-2'))
            time.sleep(8); screenshots.append(shot(gui_proc.pid,'06-stream-after-release-2'))
            wheel(120,10,'release-attempt-3'); time.sleep(3)
            screenshots.append(shot(gui_proc.pid,'07-after-release-attempt-3'))
            time.sleep(8); screenshots.append(shot(gui_proc.pid,'08-stream-after-release-3'))
            # Floating control target: bottom/right inside transcript, above composer.
            x,y,rx,ry,w,h=rel(gui_proc.pid,0,0)
            if w and h: click(x+w-42,y+h-168,'back-to-bottom-candidate')
            else: log('back_bottom_click_skipped',reason='no-window-metrics')
            time.sleep(1); screenshots.append(shot(gui_proc.pid,'09-after-back-bottom-click'))
            time.sleep(7); screenshots.append(shot(gui_proc.pid,'10-tail-after-back-bottom-click'))
            time.sleep(8); screenshots.append(shot(gui_proc.pid,'11-final-stream-probe'))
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
