#!/usr/bin/env python3
"""Fresh-runtime GUI probe for fleet60 slash Enter execution.
Validation only: exact manifest binary, isolated profile, serialized mkdir lock.
"""
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, time

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/slash-enter-execution-residual')
TMP=pathlib.Path('/tmp/dsh60-slash-enter-runtime')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
BIN=pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh-gpui')
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
GUI=ART/'macgui60.py'
ACTIONS=ART/'logs/runtime-actions.jsonl'
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'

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
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=15)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid): return tuple(int(float(x.strip().strip('()'))) for x in gui('metrics',pid).strip().strip('()').split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def click_rel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry)
    try: log('activate_before_click',label=label,result=gui('activate',pid))
    except Exception as e: log('activate_before_click_error',label=label,error=str(e))
    gui('click',x,y); time.sleep(.18); gui('click',x,y); time.sleep(.18)
def paste_text(pid,text,label):
    p=subprocess.run(['pbcopy'],input=text.encode())
    log('paste_text',label=label,text=text,chars=len(text),pbcopy_returncode=p.returncode)
    gui('cmdkey-pid',pid,9); time.sleep(.35)
def key(pid,code,label):
    log('key',label=label,keycode=code,delivery='CGEventPostToPid')
    gui('key-pid',pid,code); time.sleep(.3)
def shot(pid,name):
    path=ART/'screenshots'/name; path.parent.mkdir(parents=True,exist_ok=True)
    gui('shot',path); data=path.read_bytes()
    entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'taken_utc':utc()}
    log('screenshot',**entry); return entry
def lock_owner():
    if not LOCK.exists(): return {'exists':False}
    out={'exists':True}
    for n in ('owner','pid'):
        try: out[n]=(LOCK/n).read_text(errors='replace')
        except Exception as e: out[n+'_error']=str(e)
    return out
def acquire_lock(wait_seconds=900):
    deadline=time.time()+wait_seconds; observations=[]; last=''
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            (LOCK/'owner').write_text(f'lane=slash-enter-execution-residual fleet60\npid={os.getpid()}\nacquired={utc()}\n')
            (LOCK/'pid').write_text(str(os.getpid()))
            log('runtime_lock_acquired'); return True,observations
        except FileExistsError:
            cur=lock_owner(); key=cur.get('owner','')
            if key!=last: observations.append({'observed_at':utc(),**cur}); log('runtime_lock_observed',owner=key[:240]); last=key
            time.sleep(1)
    log('runtime_lock_timeout'); return False,observations
def release_lock():
    try:
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
        if 'lane=slash-enter-execution-residual' in owner:
            (LOCK/'owner').unlink(missing_ok=True); (LOCK/'pid').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
        else: log('runtime_lock_not_released_owner_changed')
    except Exception as e: log('runtime_lock_release_error',error=str(e))
def prepare():
    if TMP.exists(): shutil.rmtree(TMP)
    project=TMP/'project'; home=TMP/'home'; workspace=TMP/'workspace'; runtime=TMP/'runtime'
    for p in (project,home,workspace,runtime,TMP/'instance',TMP/'user-data'): p.mkdir(parents=True,exist_ok=True)
    settings=project/'desktop-backend/settings.json'; settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',settings)
    wid='60606060-aaaa-4bbb-8ccc-606060606060'
    records=project/'desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({'path':str(workspace.resolve()),'title':'slash-enter-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (project/'desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
    (runtime/'package.json').write_text('{"name":"dsh-fleet60-slash-runtime-probe","private":true,"dependencies":{}}\n')
def read_sessions():
    roots=[TMP/'project/desktop-backend/sessions',TMP/'home/profiles/desktop/desktop-backend/sessions']
    files=[]
    for root in roots:
        if root.exists(): files.extend(root.glob('**/session.v4.jsonl*'))
    files=sorted(files,key=lambda p:p.stat().st_mtime)
    events=[]; sources=[]
    for src in files:
        sources.append(str(src))
        try:
            if src.suffix=='.zstd':
                z=subprocess.run(['/opt/homebrew/bin/zstd','-d','-c',str(src)],capture_output=True)
                data=z.stdout.decode(errors='replace')
            else: data=src.read_text(errors='replace')
            for line in data.splitlines():
                try: events.append(json.loads(line))
                except Exception: pass
        except Exception as e: log('session_read_error',error=str(e),source=str(src))
    counts={}; user=[]; types=[]
    for e in events:
        t=e.get('type','?'); types.append(t); counts[t]=counts.get(t,0)+1
        d=e.get('data') or {}
        if t=='agent/inbox/spliced':
            for row in d.get('inserted') or []:
                if row.get('role')=='user': user.append(''.join(c.get('text','') for c in row.get('content',[]) if c.get('type')=='text'))
    summary={'sources':sources,'event_count':len(events),'event_counts':counts,'event_types':types,'user_texts':user,
      'slash_user_texts':[x for x in user if x.startswith('/')],
      'contains_unknown_literal':'/definitely-not-a-command' in user,
      'contains_goal_literal':any(x.startswith('/goal fleet60 runtime probe') for x in user),
      'goal_change_events':counts.get('goal/change',0)}
    (ART/'runtime-session-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
    raw='\n'.join(json.dumps(e,separators=(',',':'),ensure_ascii=False) for e in events)
    if len(raw.encode())<300000: (ART/'logs/runtime-session-events.jsonl').write_text(raw+'\n',encoding='utf-8'); summary['copied_raw']=True
    else: summary['copied_raw']=False
    log('session_summary',**{k:v for k,v in summary.items() if k not in ('event_types','event_counts')})
    return summary
def cleanup_tree(proc):
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGTERM)
        except Exception: pass
        time.sleep(.8)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    needle=str(TMP)
    for line in subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1] and int(parts[0])!=os.getpid():
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    for old in (ART/'screenshots').glob('*.png'): old.unlink()
    result={'started_utc':utc(),'runtime_status':'not-started','screenshots':[],'steps':{}}
    manifest=json.loads(MANIFEST.read_text())
    verification={'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'binary':str(BIN),'sha256':sha(BIN),'manifest_sha256':manifest['files']['dsh-gpui']['sha256'],'sha256_matches':sha(BIN)==manifest['files']['dsh-gpui']['sha256'],'size':BIN.stat().st_size,'manifest_size':manifest['files']['dsh-gpui']['size'],'size_matches':BIN.stat().st_size==manifest['files']['dsh-gpui']['size'],'mtime_epoch':BIN.stat().st_mtime,'mtime_local':datetime.datetime.fromtimestamp(BIN.stat().st_mtime).isoformat(),'manifest_mtime':manifest['files']['dsh-gpui']['mtime'],'verified_at':utc()}
    result['binary_verification']=verification
    if not verification['candidate_commit_matches'] or not verification['sha256_matches'] or not verification['size_matches']:
        result['runtime_status']='blocked-stale-or-mismatched-binary'; result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); return result
    prepare(); ok,observations=acquire_lock(); result['lock_observations']=observations
    if not ok:
        result['runtime_status']='blocked-shared-runtime-lock-active'; result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n'); shutil.rmtree(TMP,ignore_errors=True); return result
    proc=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_RUNTIME_DIR':str(TMP/'runtime')})
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        launch_utc=utc(); proc=subprocess.Popen([str(BIN)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(BIN)}
        log('launch',pid=proc.pid,binary=str(BIN),launch_utc=launch_utc)
        deadline=time.time()+50; ready=False
        while time.time()<deadline:
            text=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.3)
        result['steps']['backend_ready']=ready; result['steps']['process_exit_after_boot']=proc.poll(); log('backend_ready',ready=ready,exit=proc.poll())
        time.sleep(1.5)
        try: log('activate_boot',result=gui('activate',proc.pid))
        except Exception as e: log('activate_boot_error',error=str(e))
        result['screenshots'].append(shot(proc.pid,'00-boot.png'))
        # Create/select a real session. Try both expanded-sidebar and collapsed-rail plus positions.
        click_rel(proc.pid,.11,.15,'new-session-expanded-if-present'); time.sleep(1.2)
        click_rel(proc.pid,.021,.14,'new-session-collapsed-rail'); time.sleep(2.0)
        result['screenshots'].append(shot(proc.pid,'01-after-new-session-attempts.png'))
        # Ensure a session exists even if neither button applied: submit one plain seed prompt.
        click_rel(proc.pid,.60,.53,'hero-composer-seed')
        paste_text(proc.pid,'seed session for slash validation','seed-prompt')
        key(proc.pid,36,'seed-enter'); time.sleep(1.5)
        result['screenshots'].append(shot(proc.pid,'02-after-seed-session.png'))
        # Slash menu keyboard probe.
        click_rel(proc.pid,.60,.86,'session-composer-slash-menu')
        paste_text(proc.pid,'/','slash-only')
        time.sleep(1.8)
        result['screenshots'].append(shot(proc.pid,'03-slash-menu-open.png'))
        key(proc.pid,125,'menu-down-arrow')
        result['screenshots'].append(shot(proc.pid,'04-after-menu-down.png'))
        key(proc.pid,36,'menu-enter')
        time.sleep(.7)
        result['screenshots'].append(shot(proc.pid,'05-after-menu-enter.png'))
        # Clear whatever remains in the draft.
        gui('cmdkey-pid',proc.pid,0); time.sleep(.12); key(proc.pid,51,'delete-selection')
        time.sleep(.25)
        # Warm-catalog input command dispatch probe.
        click_rel(proc.pid,.60,.86,'session-composer-goal-command')
        paste_text(proc.pid,'/goal fleet60 runtime probe','goal-command')
        result['screenshots'].append(shot(proc.pid,'06-before-goal-enter.png'))
        key(proc.pid,36,'goal-enter'); time.sleep(1.8)
        result['screenshots'].append(shot(proc.pid,'07-after-goal-enter.png'))
        # Unknown slash admission observation probe (oracle may ordinary-send unmatched tokens; not itself proof of leakage).
        click_rel(proc.pid,.60,.86,'session-composer-unknown-command')
        paste_text(proc.pid,'/definitely-not-a-command','unknown-command-observation')
        result['screenshots'].append(shot(proc.pid,'08-before-unknown-enter.png'))
        key(proc.pid,36,'unknown-enter'); time.sleep(2.2)
        result['screenshots'].append(shot(proc.pid,'09-after-unknown-enter.png'))
        result['session_summary']=read_sessions()
        result['steps']['completed_actions']=True; result['runtime_status']='completed'
    except Exception as e:
        result['runtime_status']='error'; result['error']=str(e); log('fatal',error=str(e))
    finally:
        cleanup_tree(proc); release_lock(); shutil.rmtree(TMP,ignore_errors=True)
        result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return result
if __name__=='__main__': print(json.dumps(main(),indent=2,sort_keys=True))
