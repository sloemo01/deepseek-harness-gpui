#!/usr/bin/env python3
"""Fleet46 tool-rows runtime controller. Holds /tmp/dsh46-runtime-lock for all GUI interaction."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, time
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/tool-rows-residual')
TMP = pathlib.Path('/tmp/dsh46-tool-rows-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet46-runtime/build-manifest.json')
LOCK = pathlib.Path('/tmp/dsh46-runtime-lock')
BIN = pathlib.Path('/Users/devin/dsh-fleet46-runtime/dsh-gpui')
COMMIT = '31fa71b4669701467269b310d760e99e69779a77'
ACTIONS = ART/'logs/runtime-actions.jsonl'
SUMMARY = ART/'logs/runtime-summary.json'
STATE = TMP/'controller-state.json'
FINISH = TMP/'finish-request'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def save(d): STATE.write_text(json.dumps(d,indent=2,sort_keys=True)+'\n')
def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}

def verify_binary():
    m=json.loads(MANIFEST.read_text())
    rec=m['binaries']['dsh-gpui']
    data=BIN.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=BIN.stat()
    out={'binary':str(BIN),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size_bytes':len(data),'size_matches':len(data)==rec['size'],'mtime_ns':st.st_mtime_ns,'manifest_mtime':rec['mtime'],'candidate_commit':m.get('candidate_commit'),'candidate_matches':m.get('candidate_commit')==COMMIT,'central_commit':m.get('central_commit'),'binary_built_at':m.get('built_at'),'verified_at':utc()}
    (ART/'logs').mkdir(parents=True,exist_ok=True)
    (ART/'logs/binary-verification.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    if not (out['sha256_matches'] and out['size_matches'] and out['candidate_matches']):
        raise SystemExit('fresh binary verification failed: '+json.dumps(out,sort_keys=True))
    return m,out

def acquire(timeout_seconds=1500):
    deadline=time.time()+timeout_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            owner=f'lane=tool-rows-residual\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner)
            log('runtime_lock_acquired',owner=owner)
            return True
        except FileExistsError:
            time.sleep(.25)
    log('runtime_lock_timeout')
    return False

def release():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir(); log('runtime_lock_released')
    except FileNotFoundError: pass
    except OSError as e: log('runtime_lock_release_error',error=str(e))

def cleanup_processes(root_pid):
    try: os.killpg(root_pid,signal.SIGTERM)
    except Exception: pass
    time.sleep(1)
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass

def trim(path,keep=180000):
    if path.exists() and path.stat().st_size>keep:
        path.write_bytes(b'[truncated to final bytes by validation lane]\n'+path.read_bytes()[-keep:])

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    manifest,verification=verify_binary()
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'workspace',TMP/'runtime',TMP/'instance',TMP/'user-data']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet46-tool-rows-runtime-probe","private":true,"dependencies":{}}\n')
    seed=run(['python3',str(ART/'scripts/seed_runtime.py')])
    if seed.returncode: raise SystemExit('seed failed: '+seed.stderr)
    (ART/'logs/seed.json').write_text(seed.stdout)
    summary={'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'binary':str(BIN),'binary_built_at':manifest.get('built_at'),'binary_verification':verification,'seed':json.loads(seed.stdout)}
    if not acquire():
        summary['status']='blocked-runtime-lock'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); print(json.dumps(summary,sort_keys=True)); return
    stdout_path=ART/'logs/dsh-gpui.stdout.log'; stderr_path=ART/'logs/dsh-gpui.stderr.log'
    stdout=stdout_path.open('wb'); stderr=stderr_path.open('wb')
    env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
    env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'home/profiles/desktop'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
    launched_at=utc()
    proc=subprocess.Popen([str(BIN)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    summary.update({'launched_at':launched_at,'pid':proc.pid})
    save({'pid':proc.pid,'launched_at':launched_at,'binary':str(BIN),'binary_built_at':manifest.get('built_at')})
    log('launch',pid=proc.pid,binary=str(BIN),launched_at=launched_at,binary_built_at=manifest.get('built_at'))
    try:
        time.sleep(1)
        try:
            run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],timeout=5)
            log('activate',pid=proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+45; ready=False
        while time.time()<deadline:
            text=stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.3)
        d=state(); d.update({'backend_ready':ready,'backend_ready_at':utc(),'exit':proc.poll()}); save(d)
        summary.update({'backend_ready':ready,'backend_ready_at':utc()})
        log('backend_ready',ready=ready,exit=proc.poll())
        (TMP/'ready-for-interaction').write_text(utc()+'\n')
        log('ready_for_interaction',pid=proc.pid)
        deadline=time.time()+1200
        while not FINISH.exists() and time.time()<deadline:
            if proc.poll() is not None:
                log('process_exited_while_waiting',exit=proc.poll()); break
            time.sleep(.5)
        log('finish_request_seen',exists=FINISH.exists())
    finally:
        log('finish_begin',pid=proc.pid)
        try:
            run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],timeout=3)
            run(['python3',str(ART/'scripts/macgui.py'),'key','12','command down'],timeout=3)
        except Exception: pass
        time.sleep(1.5)
        if proc.poll() is None: cleanup_processes(proc.pid)
        try: stdout.close(); stderr.close()
        except Exception: pass
        trim(stderr_path); trim(stdout_path)
        shutil.rmtree(TMP,ignore_errors=True)
        summary['finished_at']=utc(); summary['process_exit']=proc.poll(); summary['runtime_state_removed']=not TMP.exists()
        if 'status' not in summary: summary['status']='runtime-completed' if summary.get('backend_ready') else 'runtime-launched-backend-not-ready'
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
        log('finish',exit=proc.poll(),runtime_state_removed=not TMP.exists())
        release()
    print(json.dumps(summary,sort_keys=True))
if __name__=='__main__': main()
