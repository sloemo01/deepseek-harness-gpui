#!/usr/bin/env python3
"""Serialized fresh-binary thinking/running-row runtime probe for fleet53."""
import hashlib, json, os, pathlib, re, shutil, signal, subprocess, time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/thinking-rows-residual')
TMP = pathlib.Path('/tmp/dsh53-thinking-rows-residual')
LOCK = pathlib.Path('/tmp/dsh53-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet53-runtime/build-manifest.json')
BINARY = pathlib.Path('/Users/devin/dsh-fleet53-runtime/dsh-gpui')
EXPECTED_COMMIT = '6839679c8d6163bd9a392e397c242a1b385b661f'
GUI = OUT / 'macgui.py'
ACTIONS = OUT / 'runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
PROMPT = 'THINKING_ROWS_PROBE: think in distinct paragraphs, then count from 1 to 30 with stable plain words after each number. Do not use tools.'
LOCK_WAIT_SECONDS = 180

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
    raw=gui('metrics',pid)
    nums=[int(float(x)) for x in re.findall(r'-?\d+(?:\.\d+)?', raw)[:4]]
    while len(nums)<4: nums.append(0)
    log('window_metrics',x=nums[0],y=nums[1],w=nums[2],h=nums[3],raw=raw)
    return tuple(nums)
def shot(pid,name):
    path=OUT/'screenshots'/f'{name}.png'; path.parent.mkdir(parents=True,exist_ok=True)
    found=run(['swift',str(OUT/'find-window.swift'),str(pid)],timeout=10)
    wid=(found.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(path)],check=True)
    else:
        gui('shot',path)
    data=path.read_bytes()
    entry={'file':f'screenshots/{name}.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window_id':wid,'captured_at':utc()}
    log('screenshot',**entry); return entry
def acquire_lock():
    observations=[]; deadline=time.time()+LOCK_WAIT_SECONDS; last_owner=None
    while time.time()<deadline:
        try:
            LOCK.mkdir()
            owner=f'lane=thinking-rows-residual pid={os.getpid()} acquired={utc()}\n'
            (LOCK/'owner').write_text(owner)
            (LOCK/'pid').write_text(str(os.getpid()))
            log('lock_acquired',pid=os.getpid())
            return True, observations
        except FileExistsError:
            owner=''
            try: owner=(LOCK/'owner').read_text(errors='replace')
            except Exception: pass
            if owner != last_owner:
                observations.append({'at':utc(),'owner':owner})
                log('lock_busy',owner=owner)
                last_owner=owner
            time.sleep(0.1)
    log('lock_unavailable_after_seconds',seconds=LOCK_WAIT_SECONDS)
    return False, observations
def release_lock():
    try:
        owner=(LOCK/'owner').read_text(errors='replace')
        if 'thinking-rows-residual' in owner and str(os.getpid()) in owner:
            shutil.rmtree(LOCK, ignore_errors=True)
            log('lock_released')
        else:
            log('lock_not_removed_foreign_or_changed',owner=owner)
    except FileNotFoundError:
        log('lock_already_absent')
def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    data=BINARY.read_bytes(); sha=hashlib.sha256(data).hexdigest(); exp=manifest['files']['dsh-gpui']
    st=BINARY.stat()
    verification={
      'sha256':sha,'expected_sha256':exp['sha256'],'size_bytes':len(data),'expected_size_bytes':exp['size'],
      'mtime_epoch':st.st_mtime,'mtime_utc':datetime.fromtimestamp(st.st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
      'manifest_mtime':exp.get('mtime'),'candidate_commit':manifest.get('candidate_commit'),
      'verified':manifest.get('candidate_commit')==EXPECTED_COMMIT and sha==exp['sha256'] and len(data)==exp['size'],
    }
    (OUT/'binary-verification.json').write_text(json.dumps({'checked_at':utc(),'binary':str(BINARY),'manifest':str(MANIFEST),'verification':verification},indent=2,sort_keys=True)+'\n')
    return manifest,verification
def prepare_profile():
    shutil.rmtree(TMP, ignore_errors=True)
    project=TMP/'project'; workspace=TMP/'workspace'; runtime=TMP/'runtime'
    for p in (project,workspace,TMP/'instance',runtime,TMP/'home',TMP/'user-data',TMP/'user-home'): p.mkdir(parents=True,exist_ok=True)
    (runtime/'package.json').write_text('{"name":"dsh-fleet53-thinking-rows-runtime-probe","private":true,"dependencies":{}}\n')
    settings=project/'desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'seed-settings.json',settings)
    shutil.copy2(OUT/'isolated-cordis.patch.yml.copy',project/'cordis.patch.yml')
    wid='45454545-3333-4333-8444-666666666666'
    records=project/'desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(workspace.resolve()),'title':'thinking-rows-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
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
        time.sleep(.4)
    return False

def summarize_sessions():
    roots=[TMP/'project/desktop-backend/sessions',TMP/'home/profiles/desktop/desktop-backend/sessions']
    files=[]
    for root in roots:
        if root.exists(): files.extend(root.glob('**/session.v4.jsonl*'))
    files=sorted(files,key=lambda p:p.stat().st_mtime)
    events=[]; source=''
    for src in files[-1:]:
        source=str(src)
        try:
            if src.suffix == '.zstd':
                z=run(['zstd','-d','-c',str(src)],timeout=10)
                data=z.stdout
            else:
                data=src.read_text(errors='replace')
            for line in data.splitlines():
                try: events.append(json.loads(line))
                except Exception: pass
        except Exception as exc: log('session_read_error',error=str(exc),source=source)
    user=[]; counts={}
    for event in events:
        typ=event.get('type','?'); counts[typ]=counts.get(typ,0)+1
        data=event.get('data') or {}
        if typ == 'agent/inbox/spliced':
            for row in data.get('inserted') or []:
                if row.get('role') == 'user':
                    user.append(''.join(c.get('text','') for c in row.get('content',[]) if c.get('type') == 'text'))
    raw='\n'.join(json.dumps(e,separators=(',',':'),ensure_ascii=False) for e in events)
    summary={'source_in_temporary_profile':source,'event_count':len(events),'event_counts':counts,'user_texts':user,'contains_probe_prompt':any(PROMPT in text for text in user),'raw_contains_reasoning':'reasoning' in raw.lower(),'raw_bytes':len(raw.encode('utf-8'))}
    (OUT/'runtime-session-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
    if len(raw.encode('utf-8')) < 300000:
        (OUT/'runtime-session-events.jsonl').write_text(raw+'\n',encoding='utf-8')
        summary['copied_raw']=True
    else:
        summary['copied_raw']=False
    log('session_summary',event_count=summary['event_count'],contains_probe_prompt=summary['contains_probe_prompt'],raw_contains_reasoning=summary['raw_contains_reasoning'],copied_raw=summary['copied_raw'])
    return summary

def main():
    for path in (ACTIONS,SUMMARY,OUT/'mock-server.log',OUT/'gpui-stdout.log',OUT/'gpui-stderr.log'):
        try: path.unlink()
        except FileNotFoundError: pass
    log('probe_started',pid=os.getpid())
    acquired,observations=acquire_lock()
    if not acquired:
        SUMMARY.write_text(json.dumps({'runtime_result':'blocked-lock-busy','utc':utc(),'lock_wait_seconds':LOCK_WAIT_SECONDS,'lock_owner_observations':observations},indent=2))
        return 3
    gui_proc=None; mock_proc=None; stdout=None; stderr=None; summary={'runtime_result':'started','lock_owner_observations':observations}
    try:
        manifest,verification=verify_binary()
        if not verification['verified']: raise SystemExit('binary verification failed')
        prepare_profile()
        mock_log=OUT/'mock-server.log'
        mock_proc=subprocess.Popen(['python3',str(OUT/'mock-openai-server.py'),str(mock_log)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
        time.sleep(.5)
        log('mock_started',pid=mock_proc.pid,port=49653)
        log('model_backend_note',note='lane-local profile/settings point the default provider at the deterministic mock; no API secret is required or written')
        stdout=(OUT/'gpui-stdout.log').open('wb'); stderr=(OUT/'gpui-stderr.log').open('wb')
        env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env['DSH_RUNTIME_DIR']=str(TMP/'runtime')
        env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'HOME':str(TMP/'user-home'),'MOCK_STREAM_API_KEY':'mock-key','DSH_BROWSER_REASONING_EFFORT':'high'})
        launched_at=utc()
        gui_proc=subprocess.Popen([str(BINARY)],cwd=str((TMP/'workspace').resolve()),env=env,stdin=subprocess.PIPE,stdout=stdout,stderr=stderr,start_new_session=True)
        summary.update({'central_commit':manifest.get('central_commit') or manifest['candidate_commit'],'candidate_commit':manifest['candidate_commit'],'binary':str(BINARY),'binary_built_at':manifest['built_at'],'binary_verification':verification,'launched_at':launched_at,'pid':gui_proc.pid})
        log('launch',pid=gui_proc.pid,binary=str(BINARY),binary_built_at=manifest['built_at'])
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
        def key(code,*mods): log('key',code=code,mods=list(mods)); gui('key',code,*mods)
        def click(x,y,name): log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y)
        try:
            gui('activate',gui_proc.pid)
            key(45,'command down'); time.sleep(1.8)
            screenshots.append(shot(gui_proc.pid,'01-composer-ready'))
            x,y,w,h=metrics(gui_proc.pid)
            click(x+w*.55,y+h*.54,'composer-center-input-activation')
            time.sleep(.22)
            click(x+w*.55,y+h*.54,'composer-center-input-focus')
            time.sleep(.25)
            subprocess.run(['pbcopy'],input=PROMPT.encode('utf-8'),check=True)
            log('paste_prompt',text=PROMPT)
            key(9,'command down'); time.sleep(.45)
            screenshots.append(shot(gui_proc.pid,'02-prompt-pasted'))
            key(36); log('submit_enter')
            submit_time=time.time()
            time.sleep(1.7); screenshots.append(shot(gui_proc.pid,'10-reasoning-early'))
            time.sleep(1.7); screenshots.append(shot(gui_proc.pid,'11-reasoning-mid'))
            time.sleep(1.2); screenshots.append(shot(gui_proc.pid,'12-reasoning-late-or-transition'))
            # Rapid adjacent frames while the same whole-second elapsed value is normally visible.
            screenshots.append(shot(gui_proc.pid,'20-running-rapid-a'))
            time.sleep(.28); screenshots.append(shot(gui_proc.pid,'21-running-rapid-b'))
            time.sleep(.28); screenshots.append(shot(gui_proc.pid,'22-running-rapid-c'))
            time.sleep(2.2); screenshots.append(shot(gui_proc.pid,'23-content-streaming'))
            complete=wait_complete(1,8)
            summary['mock_completion_wait_result']=complete
            screenshots.append(shot(gui_proc.pid,'30-settled-or-late'))
            summary['elapsed_after_submit_seconds']=round(time.time()-submit_time,3)
            summary['mock_completion_requests']=mock_completes()
            summary['session_summary']=summarize_sessions()
            summary['runtime_result']='completed-probe'
        except Exception as exc:
            summary['drive_error']=str(exc); summary['runtime_result']='drive-error'; log('drive_error',error=str(exc))
        summary['screenshots']=screenshots
        return 0
    finally:
        log('finish_begin',pid=gui_proc.pid if gui_proc else None)
        if gui_proc:
            try: gui('activate',gui_proc.pid); gui('key',12,'command down')
            except Exception: pass
            time.sleep(1.2)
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
