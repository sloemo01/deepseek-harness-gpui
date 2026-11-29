#!/usr/bin/env python3
"""Fleet60 runtime probe for TurnUsagePanel content and dismissal."""
import hashlib, json, os, pathlib, shutil, signal, struct, subprocess, sys, time
from datetime import datetime, timezone
OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual')
TMP = pathlib.Path('/tmp/dsh60-stats-pills-usage-runtime')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')
GUI = OUT/'driver/macgui.py'
ACTIONS = OUT/'logs/runtime-usage-actions.jsonl'
SUMMARY = OUT/'runtime-usage-summary.json'
LOCK = pathlib.Path('/tmp/dsh60-runtime-lock')
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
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
            (LOCK/'owner').write_text(f'lane=stats-pills-elapsed-residual-usage\npid={os.getpid()}\nacquired={utc()}\n')
            log('runtime_lock_acquired')
            return True
        except FileExistsError:
            time.sleep(0.01)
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
    (OUT/'logs/binary-verification-usage.json').write_text(json.dumps(out,indent=2,sort_keys=True)+'\n')
    return m,binary,out,all([out['sha256_matches'],out['size_matches'],out['candidate_matches']])
def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'workspace',TMP/'runtime',TMP/'instance',TMP/'user-data']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet60-turn-usage-runtime-probe","private":true,"dependencies":{}}\n')
    # seed_runtime.py writes to the first runtime root; copy its payload shape with paths rewritten.
    r=run(['python3','-c',"""
import pathlib, subprocess, sys
src=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual/driver/seed_runtime.py')
tmp=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/stats-pills-elapsed-residual/driver/seed_usage_runtime.py')
s=src.read_text().replace('/tmp/dsh60-stats-pills-runtime','/tmp/dsh60-stats-pills-usage-runtime')
tmp.write_text(s)
r=subprocess.run(['python3',str(tmp)],text=True,capture_output=True)
print(r.stdout,end=''); print(r.stderr,end='',file=sys.stderr)
sys.exit(r.returncode)
"""])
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
            rows.append({'text':text,'x':xa,'y':ya,'w':wa,'h':ha,'lower':text.lower()})
        except ValueError: pass
    return rows
def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    lock_wait=int(sys.argv[1]) if len(sys.argv)>1 else 1500
    manifest,binary,verification,ok=verify_binary()
    summary={'candidate_commit':manifest.get('candidate_commit'),'binary':str(binary),'binary_built_at':manifest.get('built_at'),'binary_verification':verification,'screenshots':[]}
    if not ok:
        summary['status']='blocked-binary-verification'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); raise SystemExit(2)
    prepare()
    if not acquire(lock_wait):
        summary['status']='blocked-runtime-lock'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); shutil.rmtree(TMP,ignore_errors=True); print(json.dumps(summary,sort_keys=True)); return
    stdout_path=OUT/'logs/dsh-gpui-usage.stdout.log'; stderr_path=OUT/'logs/dsh-gpui-usage.stderr.log'
    stdout=stdout_path.open('wb'); stderr=stderr_path.open('wb')
    env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
    env.update({'DSH_RUNTIME_DIR':'/Users/devin/repos/deepseek-harness','DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'home/profiles/desktop'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
    launched_at=utc(); proc=subprocess.Popen([str(binary)],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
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
        summary['screenshots'].append(shot('10-usage-backend-ready.png',proc.pid))
        time.sleep(.5)
        raw=gui('metrics',proc.pid).strip().strip('()')
        vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
        wx,wy,ww,wh=vals; log('window_metrics',x=wx,y=wy,w=ww,h=wh)
        def click_abs(x,y,name):
            log('click',name=name,x=round(x,1),y=round(y,1)); gui('click',x,y); time.sleep(.7)
        def key(code,*mods):
            log('key',code=code,mods=list(mods)); gui('key',code,*mods); time.sleep(.4)
        # Select seeded session row using OCR text.
        rows0=ocr_rows(OUT/summary['screenshots'][-1]['file'])
        log('ocr_ready_rows',rows=rows0)
        row=next((r for r in rows0 if 'use one run_code program' in r['lower']),None)
        if row: click_abs(wx+(row['x']+row['w']/2),wy+(row['y']+row['h']/2),'select-seeded-session')
        else: click_abs(wx+150,wy+376,'select-seeded-session-fallback')
        time.sleep(4.5)
        seeded_entry=shot('11-usage-seeded-session.png',proc.pid); summary['screenshots'].append(seeded_entry)
        rows=ocr_rows(OUT/seeded_entry['file'])
        usage_candidates=[r for r in rows if 'tok' in r['lower'] and ('sage' in r['lower'] or 'usage' in r['lower']) and r['y']<700]
        log('ocr_usage_candidates',rows=usage_candidates)
        if usage_candidates:
            r=usage_candidates[0]
            # OCR includes copy/branch/time in one wide line. The usage pill begins near x+90 and is about 100px wide.
            ux=wx+r['x']+132; uy=wy+r['y']+r['h']/2
        else:
            ux=wx+570; uy=wy+646
        summary['usage_target']={'screen_x':ux,'screen_y':uy,'method':'ocr-adjusted' if usage_candidates else 'fixed-fallback'}
        log('usage_target',**summary['usage_target'])
        # Open panel and capture content.
        click_abs(ux,uy,'usage-open')
        open_entry=shot('12-turn-usage-open.png',proc.pid); summary['screenshots'].append(open_entry)
        open_rows=ocr_rows(OUT/open_entry['file']); log('ocr_usage_open_rows',rows=open_rows)
        summary['ocr_usage_open_texts']=[r['text'] for r in open_rows if any(k in r['lower'] for k in ['cache','input','output','tokens','usage','19k','5,','9,'])]
        # Same trigger should close; candidate passes this behavior.
        click_abs(ux,uy,'usage-same-trigger')
        same_entry=shot('13-turn-usage-after-same-trigger.png',proc.pid); summary['screenshots'].append(same_entry)
        # Open again, plain Escape should close per oracle but candidate wiring says it will not.
        click_abs(ux,uy,'usage-reopen-for-escape')
        key(53)
        esc_entry=shot('14-turn-usage-after-escape.png',proc.pid); summary['screenshots'].append(esc_entry)
        # If Escape somehow closed, reopen so the outside test starts open; otherwise the click is outside.
        # Choose blank transcript space well away from trigger/panel/composer.
        click_abs(wx+1000,wy+520,'usage-outside-click')
        out_entry=shot('15-turn-usage-after-outside-click.png',proc.pid); summary['screenshots'].append(out_entry)
        # Click inside visible panel title/content; should not dismiss. If outside already erroneously closed this is only a neutral click.
        click_abs(wx+610,wy+510,'usage-inside-panel-region')
        inside_entry=shot('16-turn-usage-after-inside-click.png',proc.pid); summary['screenshots'].append(inside_entry)
        summary['screenshot_sha256']={e['file']:e['sha256'] for e in summary['screenshots']}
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
