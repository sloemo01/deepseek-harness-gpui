#!/usr/bin/env python3
"""Serialized fresh-runtime GUI probe for fleet47 slash Enter behavior.

Uses only the manifest-described fleet47 dsh-gpui binary. Mutable profile state is
/tmp-scoped and deleted. The shared runtime lock is held for the complete process
tree and GUI measurement. Runtime evidence is supplemental to exact-commit static
control-flow evidence; no product source is touched.
"""
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, time

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/slash-enter-execution-residual')
TMP=pathlib.Path('/tmp/dsh51-slash-enter-runtime')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json')
BIN=pathlib.Path('/Users/devin/dsh-fleet51-runtime/dsh-gpui')
LOCK=pathlib.Path('/tmp/dsh51-runtime-lock')
GUI=ART/'macgui.py'
ACTIONS=ART/'logs/runtime-actions.jsonl'
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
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
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('()')
    return tuple(int(float(x.strip().strip('()'))) for x in raw.split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry)
    try: gui('activate',pid)
    except Exception as e: log('activate_before_click_error',label=label,error=str(e))
    gui('click',x,y); time.sleep(.20); gui('click',x,y); time.sleep(.12)
def key(code,*mods):
    log('key',code=code,mods=list(mods)); gui('key',code,*mods)
def paste(text,label):
    p=subprocess.run(['pbcopy'],input=text.encode())
    log('paste',label=label,chars=len(text),text=text,pbcopy_rc=p.returncode)
    key(9,'command down')
def shot(pid,name):
    path=ART/'screenshots'/name; path.parent.mkdir(parents=True,exist_ok=True)
    gui('shot',path)
    data=path.read_bytes()
    entry={'file':f'screenshots/{name}','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'taken_utc':utc()}
    log('screenshot',**entry); return entry
def acquire_lock(wait_seconds=900):
    deadline=time.time()+wait_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(f'lane=slash-enter-execution-residual\npid={os.getpid()}\nacquired_at={utc()}\n')
            (LOCK/'pid').write_text(str(os.getpid()))
            log('runtime_lock_acquired'); return True
        except FileExistsError: time.sleep(.025)
    log('runtime_lock_timeout'); return False
def release_lock():
    try:
        if (LOCK/'owner').exists() and 'lane=slash-enter-execution-residual' in (LOCK/'owner').read_text(errors='replace'):
            (LOCK/'owner').unlink(missing_ok=True); (LOCK/'pid').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
        else: log('runtime_lock_not_released_owner_changed')
    except Exception as e: log('runtime_lock_release_error',error=str(e))
def prepare_profile():
    if TMP.exists(): shutil.rmtree(TMP)
    project=TMP/'project'; home=TMP/'home'; workspace=TMP/'workspace'; runtime=TMP/'runtime'
    for p in (project,home,workspace,runtime,TMP/'instance',TMP/'user-data'): p.mkdir(parents=True,exist_ok=True)
    settings=project/'desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',settings)
    wid='51515151-5151-4515-8451-515151515151'
    records=project/'desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(workspace.resolve()),'title':'slash-enter-runtime-probe','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (project/'desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
    (runtime/'package.json').write_text('{"name":"dsh-fleet47-slash-runtime-probe","private":true,"dependencies":{}}\n')
    skilldir=workspace/'.agents/skills/goal'; skilldir.mkdir(parents=True,exist_ok=True)
    (skilldir/'SKILL.md').write_text('---\nname: goal\ndescription: Runtime menu fixture\n---\nFixture body\n')
    log('seeded_skill_fixture',path=str(skilldir/'SKILL.md'))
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
            if src.suffix=='.zstd':
                z=subprocess.run(['zstd','-d','-c',str(src)],capture_output=True)
                data=z.stdout.decode(errors='replace')
            else: data=src.read_text(errors='replace')
            for line in data.splitlines():
                try: events.append(json.loads(line))
                except Exception: pass
        except Exception as e: log('session_read_error',error=str(e),source=source)
    user=[]; counts={}; command_events=[]
    for e in events:
        t=e.get('type','?'); counts[t]=counts.get(t,0)+1
        if 'command' in t: command_events.append({'type':t,'data':e.get('data')})
        d=e.get('data') or {}
        if t=='agent/inbox/spliced':
            for row in d.get('inserted') or []:
                if row.get('role')=='user': user.append(''.join(c.get('text','') for c in row.get('content',[]) if c.get('type')=='text'))
    summary={'source_in_temporary_profile':source,'event_count':len(events),'event_counts':counts,'user_texts':user,'command_events':command_events[:80]}
    (ART/'runtime-session-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
    raw='\n'.join(json.dumps(e,separators=(',',':'),ensure_ascii=False) for e in events)
    if len(raw.encode())<300000:
        (ART/'logs/runtime-session-events.jsonl').write_text(raw+'\n'); summary['copied_raw']=True
    else: summary['copied_raw']=False
    log('session_summary',event_count=len(events),user_texts=user)
    return summary
def cleanup_process_tree(proc):
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGTERM)
        except Exception: pass
        time.sleep(1)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    needle=str(TMP)
    for line in subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    result={'started_utc':utc(),'runtime_status':'not-started','screenshots':[],'steps':{}}
    manifest=json.loads(MANIFEST.read_text())
    verification={'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'sha256':sha(BIN),'manifest_sha256':manifest['files']['dsh-gpui']['sha256'],'sha256_matches':sha(BIN)==manifest['files']['dsh-gpui']['sha256'],'mtime_epoch':BIN.stat().st_mtime,'verified_at':utc()}
    verification['size']=BIN.stat().st_size; verification['manifest_size']=manifest['files']['dsh-gpui']['size']; verification['size_matches']=verification['size']==verification['manifest_size']
    result['binary_verification']=verification
    if not verification['candidate_commit_matches'] or not verification['sha256_matches'] or not verification['size_matches']:
        result['runtime_status']='blocked-stale-or-mismatched-binary'; (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return result
    prepare_profile()
    if not acquire_lock():
        result['runtime_status']='blocked-shared-runtime-lock-active'; result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return result
    proc=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_RUNTIME_DIR':str(TMP/'runtime')})
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc=utc(); proc=subprocess.Popen([str(BIN)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(BIN)}; log('launch',pid=proc.pid,binary=str(BIN),launch_utc=launch_utc)
        deadline=time.time()+35; ready=False
        while time.time()<deadline:
            text=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.25)
        result['steps']['backend_ready']=ready; log('backend_ready',ready=ready,exit=proc.poll())
        time.sleep(1)
        try: gui('activate',proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        result['screenshots'].append(shot(proc.pid,'00-boot.png'))

        # Create a blank active session through the visible New Session button.
        # Window coordinates come from the live process metrics; no hard-coded screen absolute.
        x,y,w,h=metrics(proc.pid)
        nx=x+110; ny=y+96
        log('click',label='new-session-button',x=nx,y=ny)
        gui('click',nx,ny)
        time.sleep(4.0)
        result['screenshots'].append(shot(proc.pid,'01-after-new-session.png'))

        # Probe 1: fresh non-empty refined menu. `/go` should leave a ready highlighted
        # goal row; Enter must pick/claim it as `/goal `, not submit literal `/go`.
        click_rel(proc.pid,.50,.54,'hero-composer')
        paste('/go','fresh-goal-refinement')
        time.sleep(1.5)
        result['screenshots'].append(shot(proc.pid,'02-fresh-goal-menu.png'))
        key(36)
        time.sleep(1.0)
        result['screenshots'].append(shot(proc.pid,'03-after-fresh-goal-enter.png'))

        # Probe 2: query-filtered empty menu. Oracle auto-closes all-ready-empty and
        # Enter passes to slash adjudication/prompt submission; candidate keeps the raw
        # trigger open and the empty row cache drops the key.
        key(0,'command down'); key(51); time.sleep(.25)
        paste('/z','empty-refinement')
        time.sleep(1.0)
        result['screenshots'].append(shot(proc.pid,'04-empty-refinement.png'))
        key(36)
        time.sleep(.85)
        result['screenshots'].append(shot(proc.pid,'05-after-empty-enter.png'))

        # Probe 3: bare slash token inside claimed input-command arguments. Oracle uses a
        # claimed trigger guard so no completion opens; candidate hardcodes Plain. `/comp`
        # can produce the bare compact row inline, so Enter interference is directly visible.
        key(0,'command down'); key(51); time.sleep(.25)
        paste('/goal use /comp','claimed-argument-slash')
        time.sleep(1.0)
        result['screenshots'].append(shot(proc.pid,'06-claimed-argument-menu.png'))
        key(36)
        time.sleep(1.0)
        result['screenshots'].append(shot(proc.pid,'07-after-claimed-argument-enter.png'))

        result['session_summary']=summarize_sessions()
        result['steps']['completed_actions']=True
        result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=str(e); log('fatal',error=str(e))
    finally:
        cleanup_process_tree(proc); release_lock(); shutil.rmtree(TMP,ignore_errors=True)
        result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return result
if __name__=='__main__': print(json.dumps(main(),indent=2,sort_keys=True))
