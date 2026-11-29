#!/usr/bin/env python3
"""Fleet45 tool-rows runtime launcher. Holds /tmp/dsh45-runtime-lock until the process tree is dead."""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/tool-rows-residual')
ROOT=pathlib.Path('/tmp/dsh45-tool-rows-runtime')
HOME=ROOT/'home'; INSTANCE=ROOT/'instance'; USERDATA=ROOT/'user-data'; WORKSPACE=ROOT/'workspace'
STATE=ROOT/'state.json'; FINISH=ROOT/'finish-request'
ACTIONS=ART/'logs/runtime-actions.jsonl'
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet45-runtime/build-manifest.json')
LOCK=pathlib.Path('/tmp/dsh45-runtime-lock')
BIN=pathlib.Path('/Users/devin/dsh-fleet45-runtime/dsh-gpui')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def save(d): STATE.write_text(json.dumps(d,indent=2,sort_keys=True)+'\n')
def state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def verify():
    m=json.loads(MANIFEST.read_text()); rec=m['binaries']['dsh-gpui']
    data=BIN.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=BIN.stat()
    out={'candidate_commit':m.get('candidate_commit'),'central_commit':m.get('central_commit'),'binary':str(BIN),'sha256':sha,'sha256_matches':sha==rec.get('sha256'),'size_bytes':st.st_size,'size_matches':st.st_size==rec.get('size'),'mtime_epoch':st.st_mtime,'manifest_mtime':rec.get('mtime'),'binary_built_at':m.get('built_at'),'verified_at':utc()}
    (ART/'logs/binary-verification.json').write_text(json.dumps(out,indent=2)+'\n')
    ok=m.get('candidate_commit')=='94dca89161d346718661593dcac0d0b06be36273' and out['sha256_matches'] and out['size_matches']
    if not ok: raise SystemExit('fresh binary verification failed: '+json.dumps(out))
    return m,out
def acquire():
    first=True
    while True:
        try:
            os.mkdir(LOCK)
            owner=f'lane=tool-rows-residual\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner)
            log('runtime_lock_acquired',owner=owner)
            return
        except FileExistsError:
            if first:
                try: existing=(LOCK/'owner').read_text()
                except Exception: existing='unreadable'
                log('runtime_lock_wait',existing=existing)
                first=False
            time.sleep(0.05)
def release():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir(); log('runtime_lock_released')
    except FileNotFoundError: pass
    except OSError as e: log('runtime_lock_release_error',error=str(e))
def screenshot(name):
    path=ART/'screenshots'/name; path.parent.mkdir(parents=True,exist_ok=True)
    subprocess.run(['/usr/sbin/screencapture','-x',str(path)],check=True)
    data=path.read_bytes(); log('screenshot',file=str(path.relative_to(ART)),sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),captured_at=utc())
def main():
    if ROOT.exists(): shutil.rmtree(ROOT)
    for p in [HOME,INSTANCE,USERDATA,WORKSPACE]: p.mkdir(parents=True,exist_ok=True)
    seed=subprocess.run(['python3',str(ART/'scripts/seed_runtime.py')],text=True,capture_output=True,check=True)
    (ART/'logs/seed.json').write_text(seed.stdout)
    manifest,verification=verify()
    acquire(); proc=None
    try:
        stdout=(ROOT/'dsh-gpui.stdout.log').open('wb'); stderr=(ROOT/'dsh-gpui.stderr.log').open('wb')
        env=os.environ.copy(); env.update({'DSH_HOME':str(HOME),'DSH_DESKTOP_INSTANCE_DIR':str(INSTANCE),'DSH_DESKTOP_USER_DATA_DIR':str(USERDATA),'PATH':'/Users/devin/dsh-fleet45-runtime:'+env.get('PATH','')})
        launched=utc()
        proc=subprocess.Popen([str(BIN)],cwd=str(WORKSPACE),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        save({'pid':proc.pid,'launched_at':launched,'binary':str(BIN),'binary_built_at':manifest.get('built_at'),'seed':json.loads(seed.stdout)})
        log('launch',pid=proc.pid,binary=str(BIN),launched_at=launched,binary_built_at=manifest.get('built_at'))
        time.sleep(1)
        try: subprocess.run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],capture_output=True,timeout=5)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+45; ready=False
        while time.time()<deadline:
            text=(ROOT/'dsh-gpui.stderr.log').read_text(errors='replace') if (ROOT/'dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.25)
        d=state(); d['backend_ready']=ready; d['backend_ready_at']=utc(); d['exit']=proc.poll(); save(d)
        log('backend_ready',ready=ready,exit=proc.poll())
        time.sleep(2)
        screenshot('00-launch.png')
        try:
            widout=subprocess.run(['swift',str(ART/'scripts/winid.swift'),str(proc.pid)],text=True,capture_output=True,timeout=10)
            (ART/'logs/window-ids.txt').write_text(widout.stdout+widout.stderr)
            log('window_ids',output=widout.stdout.strip())
        except Exception as e: log('window_ids_error',error=str(e))
        (ROOT/'ready-for-interaction').write_text(utc()+'\n')
        log('ready_for_interaction',pid=proc.pid)
        while not FINISH.exists() and time.time()<deadline+1800:
            time.sleep(.5)
        log('finish_request_seen',exists=FINISH.exists())
    finally:
        if proc is not None:
            try:
                subprocess.run(['python3',str(ART/'scripts/macgui.py'),'activate',str(proc.pid)],capture_output=True,timeout=3)
                subprocess.run(['python3',str(ART/'scripts/macgui.py'),'key','12','command down'],capture_output=True,timeout=3)
            except Exception as e: log('quit_key_error',error=str(e))
            deadline=time.time()+5
            while time.time()<deadline and proc.poll() is None: time.sleep(.2)
            if proc.poll() is None:
                try: os.killpg(proc.pid,signal.SIGTERM)
                except ProcessLookupError: pass
                except Exception as e: log('sigterm_error',error=str(e))
            deadline=time.time()+5
            while time.time()<deadline and proc.poll() is None: time.sleep(.2)
            if proc.poll() is None:
                try: os.killpg(proc.pid,signal.SIGKILL)
                except Exception: pass
            log('process_tree_finished',pid=proc.pid,exit=proc.poll())
        for name in ['dsh-gpui.stdout.log','dsh-gpui.stderr.log']:
            src=ROOT/name
            if src.exists(): shutil.copyfile(src,ART/'logs'/name)
        release()
if __name__=='__main__': main()
