#!/usr/bin/env python3
"""fleet52 live-stream double-Escape runtime probe for exact c9ff5b75 binaries."""
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/double-escape-cancel-residual')
TMP=pathlib.Path('/tmp/dsh52-double-escape-cancel-residual-runtime')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json')
LOCK=pathlib.Path('/tmp/dsh52-runtime-lock')
GUI=ART/'macgui.py'
COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
PROMPT='ESCAPETEST FLEET52 WRITE EVERY INTEGER FROM 1 THROUGH 200 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY CONTINUE UNTIL 200 DO NOT USE TOOLS'
ACTIONS=ART/'runtime-actions.jsonl'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def epoch_ms(): return int(time.time()*1000)
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True,ensure_ascii=False)+'\n')
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()
def gui(*args,timeout=15):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=timeout)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('()')
    return tuple(int(float(x.strip().strip('()'))) for x in raw.split(','))
def activate(pid):
    try: gui('activate',pid)
    except Exception as e: log('activate_error',error=str(e))
def click_abs(x,y,label):
    log('click',label=label,x=x,y=y,epoch_ms=epoch_ms())
    gui('click',x,y)
def click_rel(win,rx,ry,label):
    x,y,w,h=win; click_abs(round(x+w*rx),round(y+h*ry),label)
def key(code,*mods):
    log('key',code=code,mods=list(mods),epoch_ms=epoch_ms())
    gui('key',code,*mods)
def paste(text,label):
    subprocess.run(['pbcopy'],input=text.encode(),check=True)
    log('paste',label=label,chars=len(text),epoch_ms=epoch_ms())
    key(9,'command down')
def shot_window(win,name):
    x,y,w,h=win; path=ART/(name+'.png')
    gui('shotregion',path,x,y,w,h)
    data=path.read_bytes()
    log('screenshot',file=name+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=win,epoch_ms=epoch_ms(),screenshot_utc=utc())
    return {'file':name+'.png','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'utc':utc()}
def transcript_shot_bytes(win,path):
    x,y,w,h=win
    # Transcript-only crop excludes the composer caret and sidebar chrome, so a byte
    # change after the user echo is evidence of assistant transcript activity.
    gui('shotregion',path,x+230,y+45,w-230,470)
    return path.read_bytes()

def prepare():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'home',TMP/'workspace',TMP/'runtime',TMP/'user-data']: p.mkdir(parents=True,exist_ok=True)
    shutil.copy2(ART/'seed-settings.json',TMP/'project/desktop-backend/settings.json')
    wid='52c9ff52-0000-4000-8000-52c9ff52c9ff'
    records=TMP/'project/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/(wid+'.json')).write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'double-escape-fleet52-isolated-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet52-double-escape-runtime","private":true,"dependencies":{}}\n')
def acquire_lock(wait_seconds=600):
    deadline=time.time()+wait_seconds; owners=[]
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            owner=f'lane=double-escape-cancel-residual\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(os.getpid()))
            log('runtime_lock_acquired',pid=os.getpid()); return True,owners
        except FileExistsError:
            try: owner=(LOCK/'owner').read_text().strip().replace('\n',' ')
            except Exception: owner='owner unreadable'
            if not owners or owners[-1]!=owner: owners.append(owner); log('runtime_lock_busy',owner=owner)
            pass
    log('runtime_lock_timeout'); return False,owners
def release_lock():
    try:
        if f'pid={os.getpid()}' not in (LOCK/'owner').read_text(): log('runtime_lock_release_skipped_not_owner'); return
    except Exception:
        log('runtime_lock_release_skipped_missing'); return
    try:
        (LOCK/'owner').unlink(missing_ok=True); (LOCK/'pid').unlink(missing_ok=True); LOCK.rmdir(); log('runtime_lock_released')
    except Exception as e: log('runtime_lock_release_error',error=str(e))
def session_texts():
    roots=[TMP/'project/desktop-backend/sessions',TMP/'home/profiles/desktop/desktop-backend/sessions']
    out=[]
    for root in roots:
        if not root.exists(): continue
        for p in sorted(root.rglob('session.v4.jsonl*')):
            try:
                if p.suffix=='.zstd':
                    r=subprocess.run(['zstd','-dc',str(p)],capture_output=True,timeout=5)
                    text=r.stdout.decode(errors='replace')
                else: text=p.read_text(errors='replace')
                if text: out.append((str(p),text))
            except Exception as e: log('session_read_error',path=str(p),error=str(e))
    return out
def parse_events():
    events=[]; files=[]
    for path,text in session_texts():
        files.append({'path':path.replace(str(TMP),'$TMP'),'chars':len(text)})
        for line in text.splitlines():
            try: events.append(json.loads(line))
            except Exception: pass
    return events,files
def stream_chunks(message):
    rows=[]
    for item in ((message.get('data') or {}).get('message') or {}).get('stream') or []:
        if item.get('type')=='text-chunks':
            t=int(item.get('time0') or 0)
            for dt,text in zip(item.get('dt') or [],item.get('texts') or []):
                t+=int(dt)
                rows.append({'time':t,'text':text})
    return rows
def analyze():
    events,files=parse_events(); assistant=[]; turn_end=[]
    for ev in events:
        if ev.get('type')=='assistant/message':
            chunks=stream_chunks(ev)
            assistant.append({'time':ev.get('time'),'interrupted':bool((ev.get('data') or {}).get('interrupted')),'text_len':sum(len((c or {}).get('text','')) for c in (((ev.get('data') or {}).get('message') or {}).get('content') or [])),'chunk_count':len(chunks),'first_chunk_ms':chunks[0]['time'] if chunks else None,'last_chunk_ms':chunks[-1]['time'] if chunks else None,'chunks':chunks[-3000:]})
        if ev.get('type')=='turn/end': turn_end.append({'time':ev.get('time'),'reason':(ev.get('data') or {}).get('reason'),'turn':(ev.get('data') or {}).get('turn')})
    summary={'files':files,'event_count':len(events),'turn_start_count':sum(1 for e in events if e.get('type')=='turn/start'),'assistant':[{k:v for k,v in a.items() if k!='chunks'} for a in assistant],'turn_end':turn_end}
    return summary,assistant,events
def cleanup_tree(proc):
    if proc:
        try:
            if proc.poll() is None: os.killpg(proc.pid,signal.SIGTERM)
        except Exception: pass
        time.sleep(1)
        try:
            if proc.poll() is None: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    needle=str(TMP)
    for line in subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and needle in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass

def main():
    ACTIONS.write_text('')
    result={'started_utc':utc(),'runtime_status':'not-started','screenshots':[],'oracle_expected_escape_cancelled':True}
    manifest=json.loads(MANIFEST.read_text())
    binary=pathlib.Path('/Users/devin/dsh-fleet52-runtime/dsh-gpui')
    verification={'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_commit_matches':manifest.get('candidate_commit')==COMMIT,'binary_built_at':manifest.get('built_at'),'sha256':sha(binary),'manifest_sha256':manifest['files']['dsh-gpui']['sha256'],'mtime_epoch':binary.stat().st_mtime,'mtime_utc':datetime.datetime.fromtimestamp(binary.stat().st_mtime,datetime.UTC).isoformat().replace('+00:00','Z'),'verified_at':utc()}
    verification['sha256_matches']=verification['sha256']==verification['manifest_sha256']
    result['binary_verification']=verification; log('binary_verified',**verification)
    if not verification['candidate_commit_matches'] or not verification['sha256_matches']:
        result['runtime_status']='blocked-stale-or-mismatched-binary'; (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)); return result
    prepare()
    acquired,owners=acquire_lock(); (ART/'lock-observations.json').write_text(json.dumps(owners,indent=2))
    if not acquired:
        result['runtime_status']='blocked-shared-runtime-lock-active'; (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)); return result
    proc=None
    try:
        env=os.environ.copy(); env.update({'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_TELEMETRY_DISABLED':'1'})
        key_present=bool(env.get('NVIDIA_NIM_API_KEY'))
        log('provider_key_presence',nvidia_nim_api_key_present=key_present)
        stdout=(ART/'gpui-stdout.log').open('wb'); stderr=(ART/'gpui-stderr.log').open('wb')
        launch_utc=utc(); proc=subprocess.Popen([str(binary)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        result['launch']={'pid':proc.pid,'launch_utc':launch_utc,'binary':str(binary)}; log('launch',pid=proc.pid,launch_utc=launch_utc)
        deadline=time.time()+60; ready=False
        while time.time()<deadline:
            text=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.3)
        log('backend_ready',ready=ready,exit=proc.poll())
        if not ready: raise RuntimeError('backend did not become ready')
        time.sleep(1.5); activate(proc.pid); time.sleep(.5)
        win=metrics(proc.pid)
        if win[2]<=0 or win[3]<=0: raise RuntimeError(f'window metrics unavailable: {win}')
        result['window']=win; result['screenshots'].append(shot_window(win,'01-initial'))
        # Open/focus a fresh hero session, paste the long streaming prompt, submit.
        key(45,'command down'); time.sleep(1.4); activate(proc.pid)
        click_rel(win,.50,.54,'hero-composer-focus-activation'); time.sleep(.30)
        click_rel(win,.50,.54,'hero-composer-focus-second'); time.sleep(.35); activate(proc.pid); time.sleep(.25)
        click_rel(win,.50,.54,'hero-composer-focus-third-after-activate'); time.sleep(.35)
        empty_shot=shot_window(win,'02-focused-empty')
        empty_bytes=(ART/'02-focused-empty.png').read_bytes()
        draft_inserted=False
        for type_attempt in (1,2):
            log('type',label='streaming-prompt',chars=len(PROMPT),attempt=type_attempt,epoch_ms=epoch_ms())
            # Chunked synthetic typing is slower but materially more reliable than one long
            # System Events keystroke string in the GPUI composer.
            for pos in range(0,len(PROMPT),12):
                gui('type',PROMPT[pos:pos+12],timeout=8)
                time.sleep(.025)
            time.sleep(.45)
            result['screenshots'].append(shot_window(win,'03-draft-before-submit'))
            draft_bytes=(ART/'03-draft-before-submit.png').read_bytes()
            draft_inserted=hashlib.sha256(draft_bytes).hexdigest()!=hashlib.sha256(empty_bytes).hexdigest()
            log('draft_insertion_check',attempt=type_attempt,draft_inserted=draft_inserted)
            if draft_inserted: break
            click_rel(win,.50,.54,'hero-composer-focus-retry'); time.sleep(.3)
        if not draft_inserted: raise RuntimeError('typed draft did not appear in composer')
        submit_ms=epoch_ms(); key(36); log('submitted',epoch_ms=submit_ms)
        # A submitted turn is durable immediately. Wait for it before arming the Escape probe,
        # then give the model time to become visibly streaming.
        turn_started=False; wait_end=time.time()+12
        while time.time()<wait_end:
            summary_now,_,_=analyze()
            if summary_now.get('turn_start_count',0)>=1: turn_started=True; break
            time.sleep(.2)
        log('turn_start_wait',turn_started=turn_started,epoch_ms=epoch_ms())
        if not turn_started: raise RuntimeError('streaming prompt did not create a turn')
        time.sleep(.7); activate(proc.pid)
        poll=ART/'stream-poll.png'
        baseline=transcript_shot_bytes(win,poll)
        baseline_hash=hashlib.sha256(baseline).hexdigest()
        log('stream_baseline_captured',sha256=baseline_hash,epoch_ms=epoch_ms())
        stream_visible=False; stream_visible_ms=None; wait_end=time.time()+15
        while time.time()<wait_end:
            time.sleep(.55)
            data=transcript_shot_bytes(win,poll)
            if hashlib.sha256(data).hexdigest()!=baseline_hash:
                stream_visible=True; stream_visible_ms=epoch_ms(); break
        log('stream_visible_wait',stream_visible=stream_visible,epoch_ms=stream_visible_ms)
        if not stream_visible: raise RuntimeError('assistant stream did not become visible before Escape')
        time.sleep(.7); activate(proc.pid); result['screenshots'].append(shot_window(win,'04-live-stream-before-escape'))
        pre_escape_ms=epoch_ms(); log('before_escape_probe',epoch_ms=pre_escape_ms)
        esc1_ms=epoch_ms(); key(53); log('escape_first_complete',epoch_ms=esc1_ms)
        time.sleep(.12)
        esc2_ms=epoch_ms(); key(53); log('escape_second_complete',epoch_ms=esc2_ms)
        time.sleep(5.0); activate(proc.pid); result['screenshots'].append(shot_window(win,'05-after-double-escape'))
        after_escape_wait_ms=epoch_ms()
        # Let the bounded 300-number response finish naturally. The durable assistant row contains
        # exact stream chunk timestamps, so continuation after Esc+500 ms is machine-checkable.
        turn_settled=False; wait_end=time.time()+22
        while time.time()<wait_end:
            summary_now,assistant_now,_=analyze()
            if summary_now.get('turn_end') or assistant_now:
                turn_settled=True; break
            time.sleep(.35)
        log('natural_turn_settle_wait',turn_settled=turn_settled,epoch_ms=epoch_ms())
        activate(proc.pid); result['screenshots'].append(shot_window(win,'06-after-natural-settle-wait'))
        control_ms=None; control_end_ms=epoch_ms()
        summary,assistant,events=analyze()
        primary=assistant[0] if assistant else {'chunks':[],'interrupted':False}
        chunks=primary.get('chunks') or []
        before=[c for c in chunks if c['time']<esc1_ms]
        after_escape=[c for c in chunks if c['time']>esc2_ms+500]
        between=after_escape
        after_control=[]
        user_abort_times=[row['time'] for row in summary['turn_end'] if isinstance(row.get('reason'),dict) and row['reason'].get('kind')=='aborted']
        completed_times=[row['time'] for row in summary['turn_end'] if isinstance(row.get('reason'),dict) and row['reason'].get('kind')=='completed']
        escape_cancelled=bool(user_abort_times and len(after_escape)==0)
        control_cancelled=False
        verdict={
          'submit_ms':submit_ms,'escape1_ms':esc1_ms,'escape2_ms':esc2_ms,'after_escape_wait_ms':after_escape_wait_ms,'natural_settle_end_ms':control_end_ms,
          'provider_key_present':key_present,'live_stream_chunks_before_escape':len(before),'stream_chunks_after_escape_deadline_total':len(after_escape),'stream_chunks_after_escape_deadline_before_control':len(between),'stream_chunks_after_control':0,
          'assistant_interrupted':primary.get('interrupted'), 'turn_end':summary['turn_end'], 'natural_completion':bool(completed_times),'turn_settled':turn_settled,'escape_cancelled':escape_cancelled,'control_cancelled':control_cancelled,
          'runtime_matches_oracle':escape_cancelled,
          'interpretation':'double Escape cancelled the live stream' if escape_cancelled else ('double Escape did not cancel; exact model chunks continued after the inclusive 500 ms deadline' if after_escape else 'no positive cancellation evidence; static absence remains decisive'),
          'generated_at':utc()
        }
        result['session_summary']=summary; result['verdict']=verdict; result['runtime_status']='completed'
        (ART/'session-analysis.json').write_text(json.dumps(summary,indent=2,sort_keys=True))
        (ART/'runtime-verdict.json').write_text(json.dumps(verdict,indent=2,sort_keys=True))
        # Compact raw relevant events only.
        relevant=[e for e in events if e.get('type') in {'turn/start','turn/end','assistant/message','request/header'} or 'ESCAPETEST FLEET52' in json.dumps(e)]
        (ART/'session-events-excerpt.jsonl').write_text('\n'.join(json.dumps(e,ensure_ascii=False,separators=(',',':')) for e in relevant)+'\n')
        log('runtime_verdict',**{k:v for k,v in verdict.items() if k!='turn_end'})
    except Exception as e:
        result['runtime_status']='error'; result['error']=repr(e); log('runtime_exception',error=repr(e))
    finally:
        cleanup_tree(proc); release_lock(); shutil.rmtree(TMP,ignore_errors=True)
        result['finished_utc']=utc(); (ART/'runtime-results.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    return result
if __name__=='__main__': print(json.dumps(main(),indent=2,sort_keys=True))
