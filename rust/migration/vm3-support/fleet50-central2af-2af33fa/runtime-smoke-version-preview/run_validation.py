#!/usr/bin/env python3
"""fleet50 runtime-smoke-version-preview validation driver.
Evidence-only: uses the manifest-described fresh binaries, holds the fleet runtime
lock, captures GUI evidence, then removes all mutable runtime state.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone

LANE='runtime-smoke-version-preview'
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/runtime-smoke-version-preview')
ROOT=pathlib.Path('/Users/devin/dsh-fleet50-runtime')
MANIFEST=ROOT/'build-manifest.json'
LOCK=pathlib.Path('/tmp/dsh50-runtime-lock')
TMP=pathlib.Path('/tmp/dsh50-runtime-smoke-version-preview')
FINDBIN=pathlib.Path('/tmp/dsh50-rsvp-find-window')
ACTIONS=ART/'logs/runtime-actions.jsonl'
SUMMARY=ART/'runtime-summary.json'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(ART/'macgui.py'),*map(str,args)])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()

def sha_file(p):
    h=hashlib.sha256(); n=0
    with open(p,'rb') as f:
        while True:
            b=f.read(1024*1024)
            if not b: break
            h.update(b); n+=len(b)
    return h.hexdigest(),n

def verify_binary(name):
    m=json.loads(MANIFEST.read_text())
    p=ROOT/name
    sha,size=sha_file(p)
    st=p.stat()
    expect=m['binaries'][name]
    return {'path':str(p),'sha256':sha,'size':size,'mtime_epoch':st.st_mtime,
      'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),
      'expected_sha256':expect['sha256'],'expected_size':expect['size'],'expected_mtime':expect['mtime'],
      'sha256_match':sha==expect['sha256'],'size_match':size==expect['size']}

def find_window(pid):
    helper = [str(FINDBIN), str(pid)] if FINDBIN.exists() else ['swift', str(ART/'find-window.swift'), str(pid)]
    r=run(helper,timeout=10)
    line=(r.stdout.strip().splitlines() or [''])[0]
    if '|' not in line: return None
    parts=line.split('|')
    return {'id':parts[0],'pid':parts[1],'owner':parts[2],'x':parts[3],'y':parts[4],'w':parts[5],'h':parts[6],'raw':line}

def shot(name,pid):
    path=ART/'screenshots'/name
    path.parent.mkdir(exist_ok=True)
    win=find_window(pid)
    mode='full-screen-fallback'
    if win:
        mode='window-'+win['id']
        cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+win['id'],str(path)],capture_output=True)
        if cp.returncode: cp=subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True); mode='full-screen-window-capture-failed'
    else:
        subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True)
    entry={'file':'screenshots/'+name,'mode':mode,'window':win,'utc':utc()}
    if path.exists(): entry.update({'bytes':path.stat().st_size,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()})
    log('screenshot',**entry)
    return entry

def seed_project():
    for p in [TMP/'project',TMP/'home',TMP/'workspace',TMP/'instance',TMP/'runtime',TMP/'user-data']: p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet50-runtime-smoke-probe","private":true,"dependencies":{}}\n')
    settings={
      'ui-settings-general': {'value': {}, 'revision': 0},
      'ui-settings-models': {'value': {'credentialOnboarding': False}, 'revision': 0},
      'ui-settings-account': {'value': {'version':1,'step':'welcome','purpose':None,'process':None,'completion':None,'usage':{'transcriptView':'compact','performanceUsage':'compact'},'developerTools':False},'revision':0},
      'ui-chat': {'value': {'transcriptView':None,'collapseTiming':'completion','foldedReplies':'all','performanceUsage':'detailed','linkOpening':'sidebar'},'revision':0},
      'ui-conversation': {'value': {'busyEnter':'queue'},'revision':0},
      'ui-settings': {'value': {'enabled': True},'revision':0},
      'locale': {'value': {'preference': None},'revision':0},
      'ui-theme': {'value': {'preference':'system','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''},'revision':0},
      'permission': {'value': {'defaultPreset': None},'revision':0},
      'action-cards': {'value': {'enabled': True},'revision':0},
      'session-log-deepseek': {'value': {'enabled': False},'revision':0},
      'llm': {'value': {'providers': {}},'revision':0},
    }
    sp=TMP/'project/desktop-backend/settings.json'; sp.parent.mkdir(parents=True,exist_ok=True); sp.write_text(json.dumps(settings,indent=2))
    wid='44444444-3333-4333-8444-666666666666'; records=TMP/'project/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
    now=utc(); (records/(wid+'.json')).write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'runtime-smoke-version-preview-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
    (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))

def acquire_lock():
    # mkdir is the atomic fleet-wide mutex. Poll without ever removing or
    # overwriting another lane's owner; the sleep keeps host contention low.
    deadline = time.time() + 15*60
    while time.time() < deadline:
        try:
            os.mkdir(LOCK)
        except FileExistsError:
            time.sleep(0.05)
            continue
        (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n')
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
        time.sleep(1)
    if proc and proc.poll() is None:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except Exception: pass
    # Only processes whose argv names this lane-private temp root.
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass

def crop_center(src,name,w=1200,h=760):
    # sips crop is centered; kept as a small inspection aid, primary full/window captures remain authoritative.
    inp=ART/'screenshots'/src; out=ART/'screenshots'/name
    if inp.exists():
        shutil.copy2(inp,out)
        subprocess.run(['sips','-c',str(h),str(w),str(out),'--out',str(out)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        if out.exists(): log('crop',source=src,file='screenshots/'+name,bytes=out.stat().st_size)

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    started=utc(); log('start',lane=LANE,commit=COMMIT)
    try:
        subprocess.run(['swiftc', str(ART/'find-window.swift'), '-o', str(FINDBIN)], timeout=15, check=True, capture_output=True)
        log('find_window_helper_compiled', path=str(FINDBIN))
    except Exception as e:
        log('find_window_helper_compile_failed', error=str(e), fallback='swift interpreter')
    if not acquire_lock():
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
        log('lock_blocked',owner=owner)
        SUMMARY.write_text(json.dumps({'status':'blocked','reason':'runtime lock held','owner':owner,'utc':utc()},indent=2))
        return 75
    proc=None; summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':started}
    try:
        shutil.rmtree(TMP,ignore_errors=True); seed_project()
        manifest=json.loads(MANIFEST.read_text())
        summary['manifest']={'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'built_at':manifest.get('built_at'),'candidate_match':manifest.get('candidate_commit')==COMMIT}
        summary['binaries']={'dsh':verify_binary('dsh'),'dsh-gpui':verify_binary('dsh-gpui')}
        log('binary_verification',**summary['binaries'])
        # CLI oracle probe under the same runtime serialization lock.
        cli_at=utc()
        cp=run([str(ROOT/'dsh'),'--version'],timeout=20)
        (ART/'logs/dsh-version.stdout').write_text(cp.stdout)
        (ART/'logs/dsh-version.stderr').write_text(cp.stderr)
        summary['cli_version']={'ran_at':cli_at,'exit_code':cp.returncode,'stdout':cp.stdout,'stderr':cp.stderr,'expected_stdout_exact':'0.2.3-alpha.2\n','oracle_expected_exit':0}
        log('cli_version',exit_code=cp.returncode,stdout=cp.stdout,stderr=cp.stderr)
        # GPUI launch.
        stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
        env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
        env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
        launch_at=utc(); proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
        summary['gui']={'launched_at':launch_at,'pid':proc.pid,'screenshots':[]}
        log('launch',pid=proc.pid,binary=str(ROOT/'dsh-gpui'))
        # First-paint series. Window capture begins as soon as the pid-owned window exists.
        for name,delay in [('00-paint-early-a.png',0.10),('00a-paint-early-aa.png',0.12),('00b-paint-early-ab.png',0.12),('00c-paint-early-ac.png',0.14),('01-paint-early-b.png',0.16),('02-paint-early-c.png',0.2),('03-paint-early-d.png',0.35)]:
            time.sleep(delay); summary['gui']['screenshots'].append(shot(name,proc.pid))
        try: gui('activate',proc.pid); log('activate',pid=proc.pid)
        except Exception as e: log('activate_error',error=str(e))
        deadline=time.time()+18
        while time.time()<deadline:
            txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
            if 'backend Ready' in txt or proc.poll() is not None: break
            time.sleep(.35)
        summary['gui']['backend_ready']='backend Ready' in ((ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else '')
        summary['gui']['backend_wait_ended_at']=utc(); log('backend_ready',ready=summary['gui']['backend_ready'],exit=proc.poll())
        time.sleep(1.0)
        summary['gui']['screenshots'].append(shot('04-settled-preview-modal.png',proc.pid))
        crop_center('04-settled-preview-modal.png','04c-settled-preview-modal-center.png')
        # Blocking-modal negative controls: Escape and backdrop click must not dismiss.
        try:
            gui('activate',proc.pid); gui('key',53); log('key_escape')
        except Exception as e: log('escape_error',error=str(e))
        time.sleep(.7); summary['gui']['screenshots'].append(shot('05-after-escape.png',proc.pid))
        try:
            raw=gui('metrics',proc.pid); vals=tuple(int(float(v.strip().strip('()'))) for v in raw.strip().strip('()').split(',')); x,y,w,h=vals
            summary['gui']['window_metrics']={'x':x,'y':y,'w':w,'h':h}; log('window_metrics',x=x,y=y,w=w,h=h)
            bx=x+w-28; by=y+34
            gui('click',bx,by); log('click_backdrop',x=bx,y=by)
        except Exception as e: log('backdrop_error',error=str(e)); x=y=w=h=0
        time.sleep(.7); summary['gui']['screenshots'].append(shot('06-after-backdrop-click.png',proc.pid))
        # Positive acknowledge path: keyboard first, then coordinate click fallback/evidence.
        try:
            gui('activate',proc.pid); gui('key',48); log('key_tab')
        except Exception as e: log('tab_error',error=str(e))
        time.sleep(.5); summary['gui']['screenshots'].append(shot('07-after-tab.png',proc.pid))
        try:
            gui('key',36); log('key_enter')
        except Exception as e: log('enter_error',error=str(e))
        time.sleep(1.8); summary['gui']['screenshots'].append(shot('08-after-enter.png',proc.pid))
        crop_center('08-after-enter.png','08c-after-enter-center.png')
        if w and h:
            # Estimated primary-button center for a 600px-wide centered notice at default geometry.
            cx=x+852; cy=y+554
            try: gui('click',cx,cy); log('click_estimated_continue',x=cx,y=cy)
            except Exception as e: log('continue_click_error',error=str(e))
            time.sleep(1.8); summary['gui']['screenshots'].append(shot('09-after-continue-click.png',proc.pid))
            crop_center('09-after-continue-click.png','09c-after-continue-click-center.png')
            # Composer reachability probe after dismissal/flow completion.
            ccx=x+int(w*.73); ccy=y+int(h*.55)
            try:
                gui('click',ccx,ccy); log('click_composer',x=ccx,y=ccy); time.sleep(.4); gui('type','preview dismissal probe'); log('type_composer_probe')
            except Exception as e: log('composer_probe_error',error=str(e))
            time.sleep(.8); summary['gui']['screenshots'].append(shot('10-after-composer-probe.png',proc.pid))
        summary['gui']['process_alive_after_interactions']=proc.poll() is None
        errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
        summary['gui']['panic_in_stderr']='panic' in errtxt.lower()
        summary['status']='completed'
    finally:
        log('finish_begin')
        kill_tree(proc)
        try:
            if proc: summary['gui']['final_exit']=proc.poll()
        except Exception: pass
        shutil.rmtree(TMP,ignore_errors=True)
        try: FINDBIN.unlink()
        except FileNotFoundError: pass
        summary['runtime_state_removed']=not TMP.exists() and not FINDBIN.exists()
        summary['finished_at']=utc(); summary['lock_released_at']=utc()
        SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
        release_lock(); log('finish',runtime_state_removed=not TMP.exists())
    return 0

if __name__=='__main__': sys.exit(main())
