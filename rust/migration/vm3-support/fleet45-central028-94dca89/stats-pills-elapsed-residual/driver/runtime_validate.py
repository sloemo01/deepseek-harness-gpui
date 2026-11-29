#!/usr/bin/env python3
"""Fleet45 runtime driver for stats-pills-elapsed-residual.
Holds /tmp/dsh45-runtime-lock for the complete GUI measurement and removes /tmp state.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/stats-pills-elapsed-residual')
TMP = pathlib.Path('/tmp/dsh45-stats-pills-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet45-runtime/build-manifest.json')
GUI = OUT/'driver/macgui.py'
ACTIONS = OUT/'logs/runtime-actions.jsonl'
SUMMARY = OUT/'runtime-summary.json'
LOCK = pathlib.Path('/tmp/dsh45-runtime-lock')
COMMIT = '94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def shot(name,pid):
    p=OUT/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
    wid=''
    found=run(['swift',str(OUT/'driver/find-window.swift'),str(pid)],timeout=10)
    if found.returncode==0: wid=(found.stdout.split('|') or [''])[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(p)],check=True)
    else: gui('shot',p)
    data=p.read_bytes(); entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window_id':wid,'captured_at':utc()}
    log('screenshot',**entry); return entry

def acquire(timeout_seconds=1500):
    deadline=time.time()+timeout_seconds
    while time.time()<deadline:
        try:
            os.mkdir(LOCK)
            owner=f'lane=stats-pills-elapsed-residual\npid={os.getpid()}\nacquired={utc()}\n'
            (LOCK/'owner').write_text(owner)
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.2)
    log('runtime_lock_timeout')
    return False

def release():
    try: (LOCK/'owner').unlink()
    except FileNotFoundError: pass
    try: LOCK.rmdir(); log('runtime_lock_released')
    except FileNotFoundError: pass
    except OSError as e: log('runtime_lock_release_error',error=str(e))

def verify_binary():
    m=json.loads(MANIFEST.read_text())
    rec=m['binaries']['dsh-gpui']
    binary=pathlib.Path(rec.get('path','/Users/devin/dsh-fleet45-runtime/dsh-gpui'))
    data=binary.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=binary.stat()
    out={'binary':str(binary),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size_bytes':len(data),'size_matches':len(data)==rec['size'],'mtime_ns':st.st_mtime_ns,'manifest_mtime':rec['mtime'],'candidate_commit':m.get('candidate_commit'),'candidate_matches':m.get('candidate_commit')==COMMIT,'binary_built_at':m.get('built_at'),'verified_at':utc()}
    (OUT/'logs').mkdir(parents=True, exist_ok=True)
    (OUT/'logs/binary-verification.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    return m,binary,out,all([out['sha256_matches'],out['size_matches'],out['candidate_matches']])

def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'workspace',TMP/'runtime',TMP/'instance',TMP/'user-data']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet45-stats-pills-runtime-probe","private":true,"dependencies":{}}\n')
    r=run(['python3',str(OUT/'driver/seed_runtime.py')])
    if r.returncode: raise RuntimeError('seed failed: '+r.stderr)
    log('seeded_runtime',output=r.stdout.strip())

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
    lock_wait=int(sys.argv[1]) if len(sys.argv)>1 else 1500
    manifest,binary,verification,ok=verify_binary()
    summary={'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'binary':str(binary),'binary_built_at':manifest.get('built_at'),'binary_verification':verification,'screenshots':[]}
    if not ok:
        summary['status']='blocked-binary-verification'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); raise SystemExit(2)
    prepare()
    if not acquire(lock_wait):
        summary['status']='blocked-runtime-lock'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); shutil.rmtree(TMP,ignore_errors=True); print(json.dumps(summary,sort_keys=True)); return
    stdout_path=OUT/'logs/dsh-gpui.stdout.log'; stderr_path=OUT/'logs/dsh-gpui.stderr.log'
    stdout=stdout_path.open('wb'); stderr=stderr_path.open('wb')
    env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
    env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'home/profiles/desktop'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
    launched_at=utc()
    proc=subprocess.Popen([str(binary)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    summary.update({'launched_at':launched_at,'pid':proc.pid})
    log('launch',pid=proc.pid,binary=str(binary),binary_built_at=manifest.get('built_at'))
    try:
        time.sleep(1)
        try: gui('activate',proc.pid); log('activate',pid=proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+45; ready=False
        while time.time()<deadline:
            text=stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
            if 'backend Ready' in text: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.35)
        summary['backend_ready']=ready; summary['backend_ready_at']=utc(); log('backend_ready',ready=ready,exit=proc.poll())
        summary['screenshots'].append(shot('00-backend-ready.png',proc.pid))
        time.sleep(.5)
        def metrics():
            raw=gui('metrics',proc.pid).strip().strip('()')
            vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
            log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3]); return vals
        def click_abs(x,y,name):
            log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y); time.sleep(.65)
        def key(code,*mods):
            log('key',code=code,mods=list(mods)); gui('key',code,*mods); time.sleep(.35)
        # Select the seeded Untitled row in the left workspace tree. On current shell
        # builds the first record is already selected; this click is then a no-op.
        x,y,w,h=metrics(); click_abs(x+w*.05,y+h*.46,'select-seeded-untitled')
        time.sleep(1.5)
        summary['screenshots'].append(shot('01-seeded-session.png',proc.pid))
        x,y,w,h=metrics(); py=y+h-22
        activity_x=x+w*.405; context_x=x+w*.660
        # Activity: open, same-trigger close, reopen, Tab focus away, Escape close.
        click_abs(activity_x,py,'activity-open')
        summary['screenshots'].append(shot('02-activity-open.png',proc.pid))
        click_abs(activity_x,py,'activity-same-trigger')
        summary['screenshots'].append(shot('03-activity-after-same-trigger.png',proc.pid))
        click_abs(activity_x,py,'activity-reopen-for-escape')
        key(48)  # tab: move focus away without pointer dismissal
        key(53)  # escape
        summary['screenshots'].append(shot('04-activity-after-tab-escape.png',proc.pid))
        # Context: open, same-trigger test, ensure open, Tab focus away, Escape test.
        click_abs(context_x,py,'context-open')
        summary['screenshots'].append(shot('05-context-open.png',proc.pid))
        click_abs(context_x,py,'context-same-trigger')
        summary['screenshots'].append(shot('06-context-after-same-trigger.png',proc.pid))
        click_abs(context_x,py,'context-ensure-open-for-escape')
        key(48)
        key(53)
        summary['screenshots'].append(shot('07-context-after-tab-escape.png',proc.pid))
        summary['interaction_completed_at']=utc()
    except Exception as e:
        summary['drive_error']=str(e); log('drive_error',error=str(e))
    finally:
        log('finish_begin',pid=proc.pid)
        try: gui('activate',proc.pid); gui('key',12,'command down')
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
