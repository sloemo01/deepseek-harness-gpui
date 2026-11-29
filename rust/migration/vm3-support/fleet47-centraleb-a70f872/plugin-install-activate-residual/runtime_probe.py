#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/plugin-install-activate-residual')
TMP=pathlib.Path('/tmp/dsh47-plugin-install-activate-residual')
LOCK=pathlib.Path('/tmp/dsh47-runtime-lock')
GUI=pathlib.Path('/Users/devin/dsh-fleet47-runtime/dsh-gpui')
DSH=pathlib.Path('/Users/devin/dsh-fleet47-runtime/dsh')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet47-runtime/build-manifest.json')
COMMIT='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
ACTIONS=ART/'runtime-actions.jsonl'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,timeout=10):
    return subprocess.run(args,text=True,capture_output=True,timeout=timeout)
def gui(*args):
    r=run(['python3',str(ART/'macgui.py'),*map(str,args)],timeout=15)
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def metrics(pid): return tuple(int(float(x)) for x in gui('metrics',pid).strip().strip('(){}').split(','))
def shot(pid,name):
    x,y,w,h=metrics(pid)
    out=run(['swift',str(ART/'find-window.swift'),str(pid)])
    wid=(out.stdout.split('|') or [''])[0].strip()
    target=ART/name
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(target)],check=False)
    if not target.exists(): gui('shotregion',target,x,y,w,h)
    data=target.read_bytes() if target.exists() else b''
    log('screenshot',file=name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid)
    return target
def descendants(root):
    rows=[]
    for line in run(['ps','-axo','pid=,ppid=']).stdout.splitlines():
        try:
            pid,ppid=map(int,line.split()[:2]); rows.append((pid,ppid))
        except Exception: pass
    kids={}
    for pid,ppid in rows: kids.setdefault(ppid,[]).append(pid)
    out=[]; stack=[root]
    while stack:
        p=stack.pop()
        for c in kids.get(p,[]): out.append(c); stack.append(c)
    return out
def kill_tree(pid):
    ids=descendants(pid)+[pid]; log('kill_tree',pids=ids)
    for p in ids:
        try: os.kill(p,signal.SIGTERM)
        except Exception: pass
    time.sleep(1)
    for p in ids:
        try: os.kill(p,signal.SIGKILL)
        except Exception: pass
def owns_lock():
    try: return f'pid={os.getpid()}' in (LOCK/'owner').read_text()
    except Exception: return False
def verify():
    m=json.loads(MANIFEST.read_text()); rows={'verified_at':utc(),'manifest':m,'binaries':{}}
    ok=m.get('candidate_commit')==COMMIT
    for name,path in [('dsh',DSH),('dsh-gpui',GUI)]:
        st=path.stat(); actual=sha(path); exp=m['binaries'][name]
        rows['binaries'][name]={'sha256':actual,'size':st.st_size,'mtime_epoch':st.st_mtime,'sha256_matches':actual==exp['sha256'],'size_matches':st.st_size==exp['size']}
        ok &= rows['binaries'][name]['sha256_matches'] and rows['binaries'][name]['size_matches']
    (ART/'binary-verification.json').write_text(json.dumps(rows,indent=2,sort_keys=True))
    if not ok: raise RuntimeError('manifest/binary mismatch')
    return rows
def seed():
    if TMP.exists(): shutil.rmtree(TMP)
    for p in [TMP/'instance',TMP/'project/desktop-backend',TMP/'dshhome',TMP/'userhome',TMP/'workspace']: p.mkdir(parents=True,exist_ok=True)
    settings={'ui-settings-general': {'value': {'welcomeNoticeVersion':'2026-09-28.1'}, 'revision': 0},'ui-conversation': {'value': {'busyEnter':'queue'}, 'revision': 0}}
    (TMP/'project/desktop-backend/settings.json').write_text(json.dumps(settings,indent=2))
    (TMP/'project/package.json').write_text(json.dumps({'name':'dsh-profile-desktop','private':True,'dependencies':{},'dsh':{'profile':{'bundles':['@deepseek-ai/dsh-base','@deepseek-ai/dsh-web-app']}}},indent=2)+'\n')
    (TMP/'project/pnpm-workspace.yaml').write_text('packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n')
    (TMP/'project/cordis.patch.yml').write_text('# validation patch\n[]\n')
def copy_profile_evidence(tag):
    out={}
    for rel in ['package.json','cordis.patch.yml','desktop-backend/settings.json']:
        p=TMP/'project'/rel
        if p.exists():
            text=p.read_text(errors='replace')
            (ART/f'{tag}-{rel.replace("/","-")}').write_text(text)
            out[rel]={'bytes':len(text),'sha256':hashlib.sha256(text.encode()).hexdigest()}
    (ART/f'{tag}-profile-files.json').write_text(json.dumps(out,indent=2,sort_keys=True))
    log('profile_evidence',tag=tag,files=out)
def main():
    ACTIONS.write_text('')
    verification=verify(); log('binary_verified',built_at=verification['manifest']['built_at'])
    deadline=time.time()+10*60; acquired=False
    while time.time()<deadline:
        try: LOCK.mkdir(); acquired=True; break
        except FileExistsError: time.sleep(.05)
    if not acquired: log('lock_timeout'); return 4
    (LOCK/'owner').write_text(f'lane=plugin-install-activate-residual\npid={os.getpid()}\nacquired={utc()}\n')
    (LOCK/'pid').write_text(str(os.getpid()))
    log('lock_acquired',pid=os.getpid())
    pid=None; rc=0
    try:
        seed(); copy_profile_evidence('before')
        env=os.environ.copy(); env.update({
            'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
            'DSH_HOME':str(TMP/'dshhome'),'HOME':str(TMP/'userhome'),'DSH_TELEMETRY_DISABLED':'1',
            'DSH_DESKTOP_HOST':str(DSH),'DSH_RUNTIME_DIR':'/Users/devin/dsh41-integrated-build','DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh41-integrated-build'})
        launch=utc(); log('launch',binary=str(GUI),launch_utc=launch,cwd='/Users/devin/dsh41-integrated-build')
        out=(ART/'gpui-stdout.log').open('wb'); err=(ART/'gpui-stderr.log').open('wb')
        proc=subprocess.Popen([str(GUI)],stdout=out,stderr=err,env=env,cwd='/Users/devin/dsh41-integrated-build',start_new_session=True)
        pid=proc.pid; (ART/'gpui.pid').write_text(str(pid)); log('launched',pid=pid)
        ready=False
        for _ in range(120):
            text=(ART/'gpui-stderr.log').read_text(errors='replace') if (ART/'gpui-stderr.log').exists() else ''
            if 'backend Ready' in text or 'backend-ready' in text or 'backend Ready' in (ART/'gpui-stdout.log').read_text(errors='replace') if (ART/'gpui-stdout.log').exists() else False: ready=True; break
            if proc.poll() is not None: break
            time.sleep(.5)
        log('backend_ready_wait',ready=ready,returncode=proc.poll())
        time.sleep(5)
        try:
            gui('activate',pid)
            run(['osascript','-e',f'tell application "System Events" to tell (first process whose unix id is {pid}) to set position of window 1 to {{160, 190}}'])
            run(['osascript','-e',f'tell application "System Events" to tell (first process whose unix id is {pid}) to set size of window 1 to {{1280, 820}}'])
            time.sleep(1)
        except Exception as e: log('window_setup_error',error=repr(e))
        shot(pid,'01-initial.png')
        x,y,w,h=metrics(pid)
        # Plugins sidebar row, stable at x+60,y+157 in the 1280px shell layout.
        px=x+60; py=y+157; log('click',label='sidebar-plugins',x=px,y=py,relative=[60,157]); gui('click',px,py)
        time.sleep(4)
        shot(pid,'02-plugins-panel.png')
        copy_profile_evidence('after-open')
        # Best-effort accessibility tree for interactive evidence and later manual row targeting.
        ax=run(['osascript','-e',f'tell application "System Events" to tell (first process whose unix id is {pid}) to get name of every UI element of window 1'],timeout=10)
        (ART/'accessibility-window-elements.txt').write_text('stdout:\n'+ax.stdout+'\nstderr:\n'+ax.stderr)
        log('accessibility_dump',returncode=ax.returncode,stdout_bytes=len(ax.stdout),stderr=ax.stderr[-300:])
        log('runtime_probe_complete')
    except Exception as e:
        rc=2; log('runtime_exception',error=repr(e))
    finally:
        if pid is not None: kill_tree(pid)
        copy_profile_evidence('final')
        if owns_lock():
            log('lock_release',pid=os.getpid())
            try: (LOCK/'owner').unlink(); (LOCK/'pid').unlink()
            except Exception: pass
            try: LOCK.rmdir()
            except Exception as e: log('lock_release_error',error=repr(e))
        try: shutil.rmtree(TMP)
        except Exception as e: log('tmp_cleanup_error',error=repr(e))
    return rc
if __name__=='__main__': sys.exit(main())
