#!/usr/bin/env python3
"""Fleet54 runtime driver for stats-pills-elapsed-residual.
Holds /tmp/dsh54-runtime-lock for the complete GUI measurement and removes /tmp state.
"""
import hashlib, json, os, pathlib, shutil, signal, struct, subprocess, sys, time
from datetime import datetime, timezone

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/stats-pills-elapsed-residual')
TMP = pathlib.Path('/tmp/dsh54-stats-pills-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet54-runtime/build-manifest.json')
GUI = OUT/'driver/macgui.py'
ACTIONS = OUT/'logs/runtime-actions.jsonl'
SUMMARY = OUT/'runtime-summary.json'
LOCK = pathlib.Path('/tmp/dsh54-runtime-lock')
COMMIT = '4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'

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
            time.sleep(0.001)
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
    rec=(m.get('binaries') or m.get('files'))['dsh-gpui']
    binary=pathlib.Path(rec.get('path','/tmp/dshcentralrel-target/release/dsh-gpui'))
    data=binary.read_bytes(); sha=hashlib.sha256(data).hexdigest(); st=binary.stat()
    out={'binary':str(binary),'sha256':sha,'sha256_matches':sha==rec['sha256'],'size_bytes':len(data),'size_matches':len(data)==rec['size'],'mtime_ns':st.st_mtime_ns,'manifest_mtime':rec['mtime'],'candidate_commit':m.get('candidate_commit'),'candidate_matches':m.get('candidate_commit')==COMMIT,'binary_built_at':m.get('built_at'),'verified_at':utc()}
    (OUT/'logs').mkdir(parents=True, exist_ok=True)
    (OUT/'logs/binary-verification.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    return m,binary,out,all([out['sha256_matches'],out['size_matches'],out['candidate_matches']])

def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'workspace',TMP/'runtime',TMP/'instance',TMP/'user-data']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet47-stats-pills-runtime-probe","private":true,"dependencies":{}}\n')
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
    env.update({'DSH_RUNTIME_DIR':'/Users/devin/repos/deepseek-harness','DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'home/profiles/desktop'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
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
        ready_shot=shot('00-backend-ready.png',proc.pid)
        summary['screenshots'].append(ready_shot)
        time.sleep(.5)
        def metrics():
            raw=gui('metrics',proc.pid).strip().strip('()')
            vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
            log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3]); return vals
        def click_abs(x,y,name):
            log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y); time.sleep(.65)
        def key(code,*mods):
            log('key',code=code,mods=list(mods)); gui('key',code,*mods); time.sleep(.35)
        # Select the seeded session row. OCR locates its title in the backend-ready
        # window capture; the proportional coordinate is only a fallback.
        def png_size(path):
            data=path.read_bytes()
            if data[:8] == b'\x89PNG\r\n\x1a\n': return struct.unpack('>II',data[16:24])
            return (1280,820)
        def ocr_rows(path):
            r=run(['swift',str(OUT/'driver/ocr.swift'),str(path)],timeout=20)
            rows=[]
            for line in r.stdout.splitlines():
                try:
                    text,geom=line.rsplit('\t',1); xa,ya,wa,ha=[float(v) for v in geom.split(',')]
                    rows.append({'text':text,'x':xa,'y':ya,'w':wa,'h':ha})
                except ValueError: pass
            return rows
        x,y,w,h=metrics()
        row_target=None
        try:
            iw,ih=png_size(OUT/ready_shot['file']); scale=iw/max(1,w) if ready_shot.get('window_id') else 1.0
            ocr_all=ocr_rows(OUT/ready_shot['file'])
            log('ocr_ready_rows',rows=ocr_all)
            row=next((r for r in ocr_all if 'use one run_code program' in r['text'].lower()),None)
            if row:
                row_target=(x+(row['x']+row['w']/2)/scale,y+(row['y']+row['h']/2)/scale,'ocr')
        except Exception as e:
            log('ocr_ready_error',error=str(e))
        if row_target is None: row_target=(x+150,y+376,'fleet54-isolated-row-fallback')
        log('seeded_row_target',x=row_target[0],y=row_target[1],method=row_target[2])
        click_abs(row_target[0],row_target[1],'select-seeded-untitled')
        time.sleep(5.0)
        seeded=shot('01-seeded-session.png',proc.pid)
        summary['screenshots'].append(seeded)
        x,y,w,h=metrics()
        def png_size(path):
            data=path.read_bytes()
            if data[:8] == b'\x89PNG\r\n\x1a\n': return struct.unpack('>II',data[16:24])
            return (w,h)
        def ocr_rows(path):
            r=run(['swift',str(OUT/'driver/ocr.swift'),str(path)],timeout=20)
            rows=[]
            for line in r.stdout.splitlines():
                try:
                    text,geom=line.rsplit('\t',1); xa,ya,wa,ha=[float(v) for v in geom.split(',')]
                    rows.append({'text':text,'x':xa,'y':ya,'w':wa,'h':ha})
                except ValueError: pass
            return rows
        def locate_pills(entry):
            path=OUT/entry['file']; iw,ih=png_size(path)
            scale=iw/max(1,w) if entry.get('window_id') else 1.0
            ox,oy=(x,y) if entry.get('window_id') else (0,0)
            rows=[]
            for row in ocr_rows(path):
                relx=row['x']/scale; rely=row['y']/scale
                if rely < h*.88: continue
                rows.append({**row,'relx':relx,'rely':rely,'screen_x':ox+(row['x']+row['w']/2)/scale,'screen_y':oy+(row['y']+row['h']/2)/scale,'lower':row['text'].lower()})
            log('ocr_bottom_rows',rows=rows)
            activity=next((r for r in rows if 'turns' in r['lower'] and 'steps' in r['lower']),None)
            usage=next((r for r in rows if 'cache hit' in r['lower'] or ' tok' in r['lower']),None)
            context=next((r for r in rows if '%' in r['lower'] and 'cache hit' not in r['lower'] and 'turns' not in r['lower'] and ' tok' not in r['lower']),None)
            return activity,usage,context
        activity_row,usage_row,context_row=locate_pills(seeded)
        summary['ocr_detected']={'activity':activity_row,'usage':usage_row,'context':context_row}
        stats_interaction_row = activity_row or usage_row
        summary['stats_interaction_basis'] = 'activity' if activity_row else ('usage-fallback' if usage_row else None)
        if not stats_interaction_row:
            raise RuntimeError('OCR did not locate bottom activity or usage stats pill')
        if not activity_row:
            log('ocr_activity_missing', note='using visible usage pill for shared StatsPill popover trigger/Escape interaction evidence')
        if not context_row:
            log('ocr_context_missing',note='context interactions will be marked inconclusive rather than clicking an unverified coordinate')
        activity_x=stats_interaction_row['screen_x']; context_x=context_row['screen_x'] if context_row else None; py=stats_interaction_row['screen_y']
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
        if context_row:
            cpy=context_row['screen_y']
            click_abs(context_x,cpy,'context-open')
            summary['screenshots'].append(shot('05-context-open.png',proc.pid))
            click_abs(context_x,cpy,'context-same-trigger')
            summary['screenshots'].append(shot('06-context-after-same-trigger.png',proc.pid))
            click_abs(context_x,cpy,'context-ensure-open-for-escape')
            key(48)
            key(53)
            summary['screenshots'].append(shot('07-context-after-tab-escape.png',proc.pid))
        else:
            summary['context_runtime']='inconclusive-context-meter-not-ocr-detected'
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
