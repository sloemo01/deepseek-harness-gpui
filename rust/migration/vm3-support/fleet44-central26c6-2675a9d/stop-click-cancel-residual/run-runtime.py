#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/stop-click-cancel-residual')
TMP=pathlib.Path('/tmp/dsh44-stop-click-cancel-residual')
LOCK=pathlib.Path('/tmp/dsh44-runtime-lock')
GUI=ART/'macgui.py'
BIN=pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh-gpui')
DSH=pathlib.Path('/Users/devin/dsh-fleet44-runtime/dsh')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet44-runtime/build-manifest.json')
ACTIONS=ART/'runtime-actions.jsonl'
P1='STOPTEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 1200 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY DO NOT USE TOOLS'
P2='STOPTEST QUEUED SECOND MESSAGE WRITE THE LETTERS A THROUGH Z ONE PER LINE DO NOT USE TOOLS'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def gui(*args,timeout=20):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=timeout)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('(){}')
    return tuple(int(float(x.strip())) for x in raw.split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def clickrel(pid,rx,ry,label):
    x,y=rel(pid,rx,ry); log('click',label=label,x=x,y=y,rx=rx,ry=ry); gui('click',x,y); return x,y
def type_text(text,label):
    log('type',label=label,text=text); gui('type',text,timeout=30)
def enter(label):
    gui('key',36); log('enter',label=label)
def shot(pid,name):
    x,y,w,h=metrics(pid)
    raw=ART/(name+'.png')
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
    else:
        gui('shotregion',raw,x,y,w,h)
    data=raw.read_bytes() if raw.exists() else b''
    log('screenshot',file=name+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid)
def descendants(root):
    rows=[]
    for line in subprocess.run(['ps','-axo','pid=,ppid='],text=True,capture_output=True).stdout.splitlines():
        try:
            pid,ppid=map(int,line.split()[:2]); rows.append((pid,ppid))
        except Exception: pass
    children={}
    for pid,ppid in rows: children.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        pid=stack.pop()
        for child in children.get(pid,[]):
            out.append(child); stack.append(child)
    return out
def kill_tree(pid):
    ids=descendants(pid)+[pid]
    log('kill_tree',pids=ids)
    for target in ids:
        try: os.kill(target,signal.SIGTERM)
        except ProcessLookupError: pass
        except PermissionError: pass
    time.sleep(1.5)
    for target in ids:
        try: os.kill(target,0); os.kill(target,signal.SIGKILL)
        except ProcessLookupError: pass
        except PermissionError: pass
        except OSError: pass

def owns_lock():
    try:
        return f'pid={os.getpid()}' in (LOCK/'owner').read_text()
    except Exception:
        return False
def require_lock(label):
    if not owns_lock():
        raise RuntimeError(f'runtime lock lost before {label}')

def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    rows={}
    for name,path in [('dsh',DSH),('dsh-gpui',BIN)]:
        st=path.stat(); actual=sha(path)
        rows[name]={'path':str(path),'sha256':actual,'size':st.st_size,'mtime_epoch':st.st_mtime,'manifest':manifest['binaries'].get(name)}
        rows[name]['sha256_matches']=actual==manifest['binaries'][name]['sha256']
        rows[name]['size_matches']=st.st_size==manifest['binaries'][name]['size']
    rows['manifest_candidate_commit']=manifest.get('candidate_commit')
    rows['manifest_built_at']=manifest.get('built_at')
    rows['exact_commit_matches']=manifest.get('candidate_commit')=='2675a9da7b56bebc9de1c7531ad02a036ac1b2b1'
    (ART/'binary-verification.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
    if not (rows['exact_commit_matches'] and all(rows[n]['sha256_matches'] and rows[n]['size_matches'] for n in ('dsh','dsh-gpui'))):
        raise RuntimeError('binary freshness verification failed')
    return rows
def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace']: p.mkdir(parents=True,exist_ok=True)
    settings={
      'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 0},
      'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision': 0}
    }
    (TMP/'project/desktop-backend/settings.json').write_text(json.dumps(settings,indent=2))
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (TMP/'project/cordis.patch.yml').write_text('[]\n')
def collect_session_evidence():
    root=TMP/'project/desktop-backend/sessions'
    out=[]; combined=[]
    if root.exists():
        for p in sorted(root.rglob('*')):
            if p.is_file() and p.stat().st_size < 5_000_000:
                rel=str(p.relative_to(root))
                try:
                    if p.suffix == '.zstd':
                        text = subprocess.run(['zstd','-dc',str(p)],text=True,capture_output=True,check=True).stdout
                    else:
                        text=p.read_text(errors='replace')
                except Exception: continue
                if 'STOPTEST' in text or 'turn/end' in text or 'agent/inbox/spliced' in text:
                    out.append({'path':rel,'bytes':p.stat().st_size})
                    combined.append('--- '+rel+'\n'+text[:200000])
    (ART/'session-events-excerpt.txt').write_text('\n'.join(combined))
    analysis={'files':out,'turn_start':0,'turn_end_reasons':[],'stoptest_primary_seen':False,'stoptest_queued_seen':False,'assistant_interrupted':False,'queued_inserted_after_start':False,'queued_removed':False}
    for chunk in combined:
        for line in chunk.splitlines():
            if not line.startswith('{'): continue
            try: ev=json.loads(line)
            except Exception: continue
            typ=ev.get('type'); data=ev.get('data') or {}
            text=json.dumps(ev)
            if 'STOPTEST PRIMARY' in text: analysis['stoptest_primary_seen']=True
            if 'STOPTEST QUEUED' in text: analysis['stoptest_queued_seen']=True
            if typ=='turn/start': analysis['turn_start']+=1
            if typ=='turn/end': analysis['turn_end_reasons'].append(data.get('reason'))
            if typ=='assistant/message' and data.get('interrupted') is True: analysis['assistant_interrupted']=True
            if typ=='agent/inbox/spliced' and 'STOPTEST QUEUED' in text:
                if data.get('inserted'): analysis['queued_inserted_after_start']=True
                if data.get('removedCount'): analysis['queued_removed']=True
    (ART/'session-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
    return analysis

def main():
    ACTIONS.write_text('')
    log('static_runtime_script_start')
    verification=verify_binary(); log('binary_verified',built_at=verification['manifest_built_at'])
    # Fair atomic acquisition. Never remove or overwrite another lane's lock.
    deadline=time.time()+25*60; acquired=False
    while time.time()<deadline:
        try:
            LOCK.mkdir(); acquired=True; break
        except FileExistsError:
            time.sleep(0.25)
    if not acquired:
        log('lock_timeout'); return 4
    owner=f'lane=stop-click-cancel-residual\npid={os.getpid()}\nacquired={utc()}\n'
    (LOCK/'owner').write_text(owner)
    log('lock_acquired',pid=os.getpid())
    pid=None; code=0
    try:
        seed()
        env=os.environ.copy()
        env.update({
          'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),
          'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
          'DSH_HOME':str(TMP/'dshhome'),
          'HOME':str(TMP/'userhome'),
          'DSH_TELEMETRY_DISABLED':'1',
          'DSH_TRACE_STOP':'1',
        })
        launch_utc=utc(); log('launch',binary=str(BIN),launch_utc=launch_utc)
        out=(ART/'gpui-stdout.log').open('wb'); err=(ART/'gpui-stderr.log').open('wb')
        proc=subprocess.Popen([str(BIN)],stdout=out,stderr=err,env=env,cwd=str(TMP/'workspace'),start_new_session=True)
        pid=proc.pid; (ART/'gpui.pid').write_text(str(pid)); log('launched',pid=pid)
        ready=False; end=time.time()+90
        while time.time()<end:
            txt=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in txt: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        log('backend_ready_wait',ready=ready,returncode=proc.poll())
        time.sleep(2)
        require_lock("initial GUI driving")
        try: gui('activate',pid)
        except Exception as e: log('activate_error',error=str(e))
        time.sleep(.8)
        shot(pid,'01-initial')
        # Hero composer is centered on a fresh session. Click, submit the long stream prompt.
        clickrel(pid,.55,.48,'hero-composer-focus'); time.sleep(.2)
        type_text(P1,'primary'); time.sleep(.15); enter('primary-submit')
        time.sleep(1.0); shot(pid,'02-streaming-before-queue')
        # Bottom composer after session activation. Queue one message while busy (busyEnter=queue).
        clickrel(pid,.55,.745,'bottom-composer-focus'); time.sleep(.15)
        type_text(P2,'queued'); time.sleep(.15); enter('queued-submit')
        time.sleep(0.5); shot(pid,'03-after-queue-submit-streaming')
        # Primary circular control while running+empty is the square Stop. Same relative seat as send.
        require_lock("primary stop click")
        clickrel(pid,.694,.746,'primary-square-stop')
        time.sleep(.7); shot(pid,'04-immediately-after-stop-click')
        time.sleep(4.3); shot(pid,'05-after-cancel-settle')
        # If the preserved queued prompt started a second turn, cancel it as well to bound cost;
        # if it did not start, this empty-composer primary is disabled and the click is inert.
        clickrel(pid,.694,.746,'second-stop-if-queued-turn-running')
        time.sleep(2.0); shot(pid,'06-after-second-stop-or-inert-click')
        time.sleep(2.0); shot(pid,'07-final-ui-reset')
        analysis=collect_session_evidence(); log('session_analysis',**analysis)
        log('runtime_done')
    except Exception as e:
        code=2; log('runtime_exception',error=repr(e))
    finally:
        if pid is not None: kill_tree(pid)
        # collect after kill too, preserving the final durable tail
        try: collect_session_evidence()
        except Exception as e: log('collect_error',error=repr(e))
        log('lock_release',pid=os.getpid())
        try: (LOCK/'owner').unlink()
        except FileNotFoundError: pass
        try: LOCK.rmdir()
        except OSError as e: log('lock_release_error',error=str(e))
    return code
if __name__=='__main__': sys.exit(main())
