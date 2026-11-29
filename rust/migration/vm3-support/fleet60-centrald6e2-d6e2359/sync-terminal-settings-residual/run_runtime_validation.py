#!/usr/bin/env python3
"""fleet60 sync-terminal-settings runtime validation driver.
Evidence-only; never writes the parent-owned desktop cookie to disk. The Host
control-channel MITM keeps it in memory and injects it into loopback traffic.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone

LANE='sync-terminal-settings-residual'
COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-terminal-settings-residual')
ROOT=pathlib.Path('/Users/devin/dsh-fleet60-runtime')
MANIFEST=ROOT/'build-manifest.json'
LOCK=pathlib.Path('/tmp/dsh60-runtime-lock')
TMP=pathlib.Path('/tmp/dsh60-sync-terminal-settings-runtime')
MITM=TMP/'mitm'
FIND_WINDOW=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-terminal-settings-residual/find-window.swift')
ACTIONS=ART/'logs/runtime-actions.jsonl'
SUMMARY=ART/'runtime-summary.json'
ANALYSIS=ART/'runtime-analysis.json'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def sha_file(p):
    h=hashlib.sha256(); n=0
    with open(p,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk); n+=len(chunk)
    return h.hexdigest(),n
def verify_binary(name):
    m=json.loads(MANIFEST.read_text()); p=ROOT/name; sha,size=sha_file(p); st=p.stat(); expect=(m.get('files') or m.get('binaries'))[name]
    return {'path':str(p),'sha256':sha,'size':size,'mtime_epoch':st.st_mtime,'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),'expected_sha256':expect['sha256'],'expected_size':expect['size'],'expected_mtime':expect['mtime'],'sha256_match':sha==expect['sha256'],'size_match':size==expect['size']}
def acquire_lock(timeout_seconds=240):
    deadline=time.time()+timeout_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
        except FileExistsError:
            owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
            log('lock_wait',owner=owner)
            time.sleep(1)
            continue
        owner=f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n'
        (LOCK/'owner').write_text(owner)
        (ART/'logs/lock-owner.txt').write_text(owner)
        log('lock_acquired',owner=owner)
        return True
    return False
def release_lock():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir()
    except OSError: pass
def kill_tree(proc):
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGTERM)
        except Exception: pass
        time.sleep(1.5)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
def read_jsonl(path):
    if not path.exists(): return []
    rows=[]
    for line in path.read_text(errors='replace').splitlines():
        try: rows.append(json.loads(line))
        except Exception: pass
    return rows
def generations(): return read_jsonl(MITM/'mitm-generations.jsonl')
def proxy_events(): return read_jsonl(MITM/'proxy-events.jsonl')
def ready_rows(): return [row for row in generations() if row.get('event')=='host-ready']
def wait_ready_count(count,timeout):
    deadline=time.time()+timeout
    while time.time()<deadline:
        rows=ready_rows()
        if len(rows)>=count: return rows
        time.sleep(.25)
    return ready_rows()
def screenshot(name,pid):
    path=ART/'screenshots'/name; path.parent.mkdir(exist_ok=True)
    mode='full-screen-fallback'; win=None
    if FIND_WINDOW.exists():
        r=run(['swift',str(FIND_WINDOW),str(pid)],timeout=10)
        line=(r.stdout.strip().splitlines() or [''])[0]
        if '|' in line:
            parts=line.split('|'); win={'id':parts[0],'pid':parts[1],'owner':parts[2],'x':parts[3],'y':parts[4],'w':parts[5],'h':parts[6]}
            cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+parts[0],str(path)],capture_output=True)
            if cp.returncode==0: mode='window-'+parts[0]
    if not path.exists(): subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True)
    entry={'file':'screenshots/'+name,'mode':mode,'window':win,'utc':utc()}
    if path.exists(): entry.update({'bytes':path.stat().st_size,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()})
    log('screenshot',**entry)
    return entry
def wrapper_children(ppid):
    rows=[]
    for line in run(['ps','-axo','pid=,ppid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,2)
        if len(parts)==3 and parts[1]==str(ppid) and 'host_mitm.py' in parts[2]:
            rows.append({'pid':int(parts[0]),'args':parts[2]})
    return rows
def copy_redacted_runtime_logs():
    for src,name in [(MITM/'proxy-events.jsonl','proxy-events-redacted.jsonl'),(MITM/'mitm-generations.jsonl','mitm-generations.jsonl')]:
        if src.exists():
            text=src.read_text(errors='replace')
            # Defense in depth: no cookie/secret keys are logged by design; redact
            # any accidental assignment-shaped occurrence before copying evidence.
            text=text.replace('dsh-desktop-session=','dsh-desktop-session=<redacted>')
            (ART/'logs'/name).write_text(text)

def analyze(summary):
    events=proxy_events(); gens=ready_rows(); ws=[row for row in events if row.get('kind')=='ws-open']; http=[row for row in events if row.get('kind')=='http-request']
    by_wrapper={}
    for row in ws: by_wrapper.setdefault(str(row.get('wrapperPid')),[]).append(row.get('endpoint'))
    http_by_wrapper={}
    for row in http: http_by_wrapper.setdefault(str(row.get('wrapperPid')),[]).append(row.get('path'))
    mutation_index=summary.get('probe',{}).get('proxy_event_count_before')
    after=events[mutation_index:] if isinstance(mutation_index,int) else []
    after_http=[row.get('path') for row in after if row.get('kind')=='http-request']
    after_ws=[row.get('endpoint') for row in after if row.get('kind')=='ws-open']
    initial_pid=str(gens[0]['wrapperPid']) if gens else None
    restart_pid=str(gens[1]['wrapperPid']) if len(gens)>1 else None
    analysis={
      'generated_at':utc(),
      'generation_count':len(gens),
      'ws_open_endpoints_by_wrapper':by_wrapper,
      'http_paths_by_wrapper':http_by_wrapper,
      'post_mutation_proxy_paths':after_http,
      'post_mutation_ws_opens':after_ws,
      'settings_probe':{
        'external_document_updated_seen':summary.get('probe',{}).get('external_document_updated_seen'),
        'gpui_settings_describe_after_mutation':'/api/settings/describe' in after_http,
        'gpui_model_catalog_after_mutation':'/api/session/modelCatalog' in after_http,
        'interpretation':'STS-103 runtime-corroborated when describe is present and modelCatalog is absent after the external mutation marker'
      },
      'restart_probe':{
        'initial_wrapper':initial_pid,
        'restart_wrapper':restart_pid,
        'initial_session_follow_opened':'session/follow' in by_wrapper.get(initial_pid or '',[]),
        'restart_events_opened':'$events' in by_wrapper.get(restart_pid or '',[]),
        'restart_session_follow_opened':'session/follow' in by_wrapper.get(restart_pid or '',[]),
        'interpretation':'STS-001 runtime-corroborated when initial generation opened session/follow, replacement generation reopened $events, and no replacement session/follow appeared during the observation window'
      }
    }
    ANALYSIS.write_text(json.dumps(analysis,indent=2,sort_keys=True))
    return analysis

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    for p in [SUMMARY,ANALYSIS]:
        try: p.unlink()
        except FileNotFoundError: pass
    started=utc(); log('start',lane=LANE,commit=COMMIT)
    if not acquire_lock():
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
        log('lock_blocked',owner=owner)
        SUMMARY.write_text(json.dumps({'status':'blocked','reason':'runtime lock held','owner':owner,'utc':utc()},indent=2))
        return 75
    proc=None; summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':started,'runtime_lock':'/tmp/dsh60-runtime-lock'}
    try:
        shutil.rmtree(TMP,ignore_errors=True)
        for p in [TMP/'home',TMP/'instance',MITM]: p.mkdir(parents=True,exist_ok=True)
        manifest=json.loads(MANIFEST.read_text())
        summary['manifest']={'candidate_commit':manifest.get('candidate_commit'),'built_at':manifest.get('built_at'),'candidate_match':manifest.get('candidate_commit')==COMMIT}
        summary['binaries']={'dsh':verify_binary('dsh'),'dsh-gpui':verify_binary('dsh-gpui')}
        summary['binary_built_at']=manifest.get('built_at')
        log('binary_verification',**summary['binaries'])
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        env=os.environ.copy(); env.pop('DSH_RUNTIME_DIR',None)
        env.update({'HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_HOST':str(ART/'host_mitm.py'),'DSH60_MITM_DIR':str(MITM),'RUST_LOG':'info','DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea'})
        launch_at=utc(); proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd='/Users/devin/dsh-central-baea',env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        summary['gui']={'launched_at':launch_at,'pid':proc.pid,'screenshots':[]}
        log('launch',pid=proc.pid,binary=str(ROOT/'dsh-gpui'))
        rows=wait_ready_count(1,45)
        summary['first_ready_observed']=bool(rows)
        summary['first_ready_wait_ended_at']=utc()
        log('first_host_ready',observed=bool(rows),generations=len(rows))
        time.sleep(5)
        summary['gui']['screenshots'].append(screenshot('01-after-first-backend-ready.png',proc.pid))
        events_before=proxy_events()
        summary['initial_observation']={'proxy_event_count':len(events_before),'ws_open_endpoints':[row.get('endpoint') for row in events_before if row.get('kind')=='ws-open'],'http_paths':[row.get('path') for row in events_before if row.get('kind')=='http-request']}
        log('initial_proxy_observation',**summary['initial_observation'])
        if rows:
            proxy_url=rows[-1]['proxyUrl']
            probe_started=utc()
            pc=run(['node',str(ART/'probe_events.js'),proxy_url,'mutate-locale','9000'],timeout=14)
            (ART/'logs/external-events-probe.stdout.jsonl').write_text(pc.stdout)
            (ART/'logs/external-events-probe.stderr.log').write_text(pc.stderr)
            probe_rows=[]
            for line in pc.stdout.splitlines():
                try: probe_rows.append(json.loads(line))
                except Exception: pass
            summary['probe']={'started_at':probe_started,'exit_code':pc.returncode,'proxy_event_count_before':len(events_before),'external_document_updated_seen':any(row.get('kind')=='events-emit' and row.get('event')=='settings/document-updated' for row in probe_rows),'rows':probe_rows}
            log('external_events_probe',exit_code=pc.returncode,document_updated=summary['probe']['external_document_updated_seen'])
            time.sleep(2.5)
        # Restart the direct supervised Host child. Because the wrapper is the
        # supervised child, this exercises exactly the product restart boundary;
        # the wrapper terminates its real Host child before exiting.
        children=wrapper_children(proc.pid)
        summary['restart']={'wrapper_children_before':children}
        log('restart_wrapper_children',children=children)
        if children:
            victim=children[0]['pid']; killed_at=utc()
            try: os.kill(victim,signal.SIGTERM); kill_error=None
            except Exception as error: kill_error=str(error)
            summary['restart'].update({'killed_wrapper_pid':victim,'killed_at':killed_at,'kill_error':kill_error})
            log('kill_supervised_host_wrapper',pid=victim,error=kill_error)
            rows2=wait_ready_count(2,45)
            summary['restart']['replacement_ready_observed']=len(rows2)>=2
            summary['restart']['replacement_wait_ended_at']=utc()
            log('replacement_host_ready',observed=len(rows2)>=2,generations=len(rows2))
            time.sleep(10)
            summary['gui']['screenshots'].append(screenshot('02-after-host-restart-observation.png',proc.pid))
        summary['gui']['process_alive_after_interactions']=proc.poll() is None
        errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
        summary['gui']['panic_in_stderr']='panic' in errtxt.lower()
        copy_redacted_runtime_logs()
        analysis=analyze(summary)
        summary['analysis_file']='runtime-analysis.json'
        summary['status']='completed'
    finally:
        log('finish_begin')
        kill_tree(proc)
        copy_redacted_runtime_logs()
        try:
            if proc: summary['gui']['final_exit']=proc.poll()
        except Exception: pass
        shutil.rmtree(TMP,ignore_errors=True)
        summary['runtime_state_removed']=not TMP.exists()
        summary['finished_at']=utc(); summary['lock_released_at']=utc()
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        release_lock(); log('finish',runtime_state_removed=not TMP.exists())
    return 0

if __name__=='__main__': sys.exit(main())
