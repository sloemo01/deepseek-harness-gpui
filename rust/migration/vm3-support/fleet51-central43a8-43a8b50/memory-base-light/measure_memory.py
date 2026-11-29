#!/usr/bin/env python3
import ctypes, json, os, re, shutil, signal, subprocess, sys, tempfile, time
from datetime import datetime, timezone
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/memory-base-light')
BIN=Path('/Users/devin/dsh-fleet51-runtime/dsh-gpui')
HOST=Path('/Users/devin/dsh-fleet51-runtime/dsh')
LOCK=Path('/tmp/dsh51-runtime-lock')
THRESH_KIB=150*1024

def utc():
    return datetime.now(timezone.utc).isoformat(timespec='microseconds').replace('+00:00','Z')

def run(cmd, timeout=8):
    return subprocess.run(cmd, text=True, capture_output=True, timeout=timeout)

def sha256(path):
    r=run(['/usr/bin/shasum','-a','256',str(path)])
    return r.stdout.split()[0].strip()

def ps_rows():
    r=run(['/bin/ps','-axo','pid=,ppid=,pgid=,rss=,args='])
    rows=[]
    for line in r.stdout.splitlines():
        m=re.match(r'\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(.*)$',line)
        if m:
            rows.append({'pid':int(m.group(1)),'ppid':int(m.group(2)),'pgid':int(m.group(3)),'rss_kib':int(m.group(4)),'args':m.group(5)})
    return rows

def tree_sample(root_pid,label):
    rows=ps_rows(); byppid={}
    for r in rows: byppid.setdefault(r['ppid'],[]).append(r)
    selected={}; stack=[root_pid]
    while stack:
        pid=stack.pop()
        for r in byppid.get(pid,[]):
            if r['pid'] not in selected:
                selected[r['pid']]=r; stack.append(r['pid'])
    root=next((r for r in rows if r['pid']==root_pid),None)
    if root: selected[root_pid]=root
    # Include same process group as the launch session; catches reparented helpers without including unrelated lanes.
    for r in rows:
        if r['pgid']==root_pid: selected[r['pid']]=r
    procs=sorted(selected.values(), key=lambda x:x['pid'])
    return {'label':label,'timestamp_utc':utc(),'root_pid':root_pid,'total_rss_kib':sum(p['rss_kib'] for p in procs),'total_rss_mib':round(sum(p['rss_kib'] for p in procs)/1024,3),'process_count':len(procs),'processes':procs}

def osa(script):
    r=run(['/usr/bin/osascript','-e',script],timeout=8)
    return {'returncode':r.returncode,'stdout':r.stdout.strip(),'stderr':r.stderr.strip()}

def activate(pid):
    return osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')

def key(code, mods=()):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    return osa(f'tell application "System Events" to key code {code}{using}')

def type_text(text):
    return osa('tell application "System Events" to keystroke '+json.dumps(text))

def metrics(pid):
    script=f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return osa(script)

def cleanup_tree(root_pid, proc):
    try:
        if proc.poll() is None:
            os.killpg(root_pid, signal.SIGTERM)
    except Exception:
        pass
    deadline=time.time()+6
    while time.time()<deadline and proc.poll() is None:
        time.sleep(.15)
    try:
        if proc.poll() is None:
            os.killpg(root_pid, signal.SIGKILL)
    except Exception:
        pass
    try: proc.wait(timeout=2)
    except Exception: pass

def main():
    result={'lane':'memory-base-light','central_commit':'43a8b500b647d1f89bd4100fd6a8a2da04bec9a0','threshold_mib':150,'events':[],'samples':[],'interactions':[],'status':'error'}
    lock_acquired=False; proc=None; profile=None
    try:
        manifest=json.loads(Path('/Users/devin/dsh-fleet51-runtime/build-manifest.json').read_text())
        result['manifest']=manifest
        result['binary_verification']={
          'dsh_sha256_actual':sha256(HOST),'dsh_sha256_expected':manifest['files']['dsh']['sha256'],
          'dsh_gpui_sha256_actual':sha256(BIN),'dsh_gpui_sha256_expected':manifest['files']['dsh-gpui']['sha256'],
          'dsh_stat_mtime':datetime.fromtimestamp(HOST.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),
          'dsh_gpui_stat_mtime':datetime.fromtimestamp(BIN.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z')}
        result['binary_built_at']=manifest.get('built_at','')
        if manifest.get('candidate_commit')!=result['central_commit']: raise RuntimeError('manifest candidate mismatch')
        if result['binary_verification']['dsh_sha256_actual']!=result['binary_verification']['dsh_sha256_expected']: raise RuntimeError('dsh sha mismatch')
        if result['binary_verification']['dsh_gpui_sha256_actual']!=result['binary_verification']['dsh_gpui_sha256_expected']: raise RuntimeError('dsh-gpui sha mismatch')
        lock_wait_started=time.time()
        while True:
            try:
                os.mkdir(LOCK)
                break
            except FileExistsError:
                if time.time()-lock_wait_started>20*60:
                    raise RuntimeError('runtime lock remained occupied for more than 20 minutes')
                time.sleep(.15)
        lock_acquired=True
        (LOCK/'owner').write_text(f'memory-base-light pid={os.getpid()} created_utc={utc()}\n')
        result['events'].append({'event':'runtime_lock_acquired','timestamp_utc':utc(),'lock':str(LOCK),'wait_seconds':round(time.time()-lock_wait_started,3)})
        profile=Path(tempfile.mkdtemp(prefix='dsh51-memory-base-light-profile-',dir='/tmp'))
        env=os.environ.copy()
        home=profile/'home'; instance=profile/'instance'
        home.mkdir(); instance.mkdir()
        env['HOME']=str(home)
        env['DSH_HOME']=str(home/'.dsh')
        env['DSH_DESKTOP_INSTANCE_DIR']=str(instance)
        env['DSH_DESKTOP_RUNTIME_DIR']='/Users/devin/dsh-central-baea'
        env['DSH_DESKTOP_PROJECT_DIR']=str(home/'.dsh'/'profiles'/'desktop')
        # Avoid inherited API/session differences; this lane measures local base/light-use boot only.
        for k in ['DEEPSEEK_API_KEY','DEEPSEEK_BASE_URL','NVIDIA_NIM_API_KEY','DSH_DESKTOP_HOST']:
            env.pop(k,None)
        env['DSH_DESKTOP_HOST']=str(HOST)
        log_path=ART/'app.stdout-stderr.log'
        logf=open(log_path,'wb')
        launch_ts=utc(); t0=time.time()
        proc=subprocess.Popen([str(BIN)],stdout=logf,stderr=subprocess.STDOUT,stdin=subprocess.DEVNULL,env=env,start_new_session=True,cwd='/tmp')
        result['launch']={'timestamp_utc':launch_ts,'pid':proc.pid,'argv':[str(BIN)],'env_overrides':{'HOME':str(profile/'home'),'DSH_HOME':str(profile/'home'/'.dsh'),'DSH_DESKTOP_INSTANCE_DIR':str(profile/'instance'),'DSH_DESKTOP_RUNTIME_DIR':'/Users/devin/dsh-central-baea','DSH_DESKTOP_PROJECT_DIR':str(profile/'home'/'.dsh'/'profiles'/'desktop'),'DSH_DESKTOP_HOST':str(HOST)},'cwd':'/tmp'}
        result['events'].append({'event':'process_launched','timestamp_utc':launch_ts,'pid':proc.pid})
        ready_ts=None; samples=[]
        deadline=time.time()+35
        next_sample=time.time()
        while time.time()<deadline and proc.poll() is None:
            if time.time()>=next_sample:
                s=tree_sample(proc.pid,'boot-poll')
                s['elapsed_since_launch_s']=round(time.time()-t0,3)
                samples.append(s); next_sample=time.time()+0.75
            if ready_ts is None:
                try:
                    txt=log_path.read_text(errors='replace')
                    if 'backend Ready' in txt or 'BackendState::Ready' in txt:
                        ready_ts=utc(); result['events'].append({'event':'backend_ready_log_observed','timestamp_utc':ready_ts,'elapsed_since_launch_s':round(time.time()-t0,3)})
                except Exception: pass
            if ready_ts and time.time()-t0>=8:
                break
            time.sleep(.08)
        # Mirror the candidate memory-rss-harness contract: after backend Ready,
        # warm up for 3s and then collect a 10s quiescent/base measurement window.
        time.sleep(3)
        base_window=[]
        for index in range(11):
            row=tree_sample(proc.pid,'fresh-boot-base-window')
            row['elapsed_since_launch_s']=round(time.time()-t0,3)
            row['window_index']=index
            base_window.append(row)
            if index<10: time.sleep(1)
        base=base_window[-1]
        base['label']='fresh-boot-base-settled'
        result['base_window_samples']=base_window
        result['samples'].append(base)
        # Light use: activate, toggle sidebar twice, click/type in composer without submitting.
        interaction_start=utc(); result['events'].append({'event':'light_use_started','timestamp_utc':interaction_start})
        act=activate(proc.pid); result['interactions'].append({'timestamp_utc':utc(),'action':'activate-window','result':act})
        time.sleep(.5)
        met=metrics(proc.pid); result['interactions'].append({'timestamp_utc':utc(),'action':'window-metrics','result':met})
        for action in [('key',(11,['command down']),'cmd-b sidebar toggle'),('key',(11,['command down']),'cmd-b sidebar toggle back')]:
            rr=key(*action[1]); result['interactions'].append({'timestamp_utc':utc(),'action':action[2],'result':rr}); time.sleep(.35)
        # Click near lower middle of window (composer area) using raw CGEvent, then type text.
        coords=None
        try:
            vals=[int(float(x)) for x in met['stdout'].split(',')]
            if len(vals)==4 and vals[2]>100:
                x,y,w,h=vals; coords=(x+w//2,y+int(h*.86))
        except Exception: pass
        if coords:
            try:
                CG=ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
                class CGPoint(ctypes.Structure): _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]
                CG.CGEventCreateMouseEvent.restype=ctypes.c_void_p
                CG.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
                CG.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
                CG.CFRelease.argtypes=[ctypes.c_void_p]
                p=CGPoint(float(coords[0]),float(coords[1]))
                for kind in (5,1,2):
                    ev=CG.CGEventCreateMouseEvent(None,kind,p,0)
                    CG.CGEventPost(0,ev); CG.CFRelease(ev); time.sleep(.05)
                result['interactions'].append({'timestamp_utc':utc(),'action':'click-composer-coordinate','coordinates':coords,'result':{'returncode':0}})
            except Exception as e:
                result['interactions'].append({'timestamp_utc':utc(),'action':'click-composer-coordinate','coordinates':coords,'result':{'returncode':1,'stderr':repr(e)}})
        tt=type_text('memory lane light use validation draft')
        result['interactions'].append({'timestamp_utc':utc(),'action':'type-draft-no-submit','result':tt})
        light_window=[]
        for index in range(6):
            time.sleep(1)
            row=tree_sample(proc.pid,'light-use-window')
            row['elapsed_since_launch_s']=round(time.time()-t0,3)
            row['window_index']=index
            light_window.append(row)
        light=light_window[-1]
        light['label']='light-use-settled'
        result['light_window_samples']=light_window
        result['samples'].append(light)
        # screenshot after light use (full screen, evidence only)
        try:
            shot=ART/'light-use-screen.png'
            r=run(['/usr/sbin/screencapture','-x',str(shot)],timeout=10)
            result['events'].append({'event':'screenshot_captured','timestamp_utc':utc(),'path':str(shot),'returncode':r.returncode,'stderr':r.stderr.strip()})
        except Exception as e:
            result['events'].append({'event':'screenshot_failed','timestamp_utc':utc(),'error':repr(e)})
        result['boot_poll_samples']=samples[-12:]
        result['assessment']={
          'fresh_boot_base_rss_kib':base['total_rss_kib'],'fresh_boot_base_rss_mib':base['total_rss_mib'],'fresh_boot_base_under_150mib':base['total_rss_kib']<THRESH_KIB,
          'fresh_boot_base_window_peak_rss_kib':max(row['total_rss_kib'] for row in base_window),'fresh_boot_base_window_peak_rss_mib':round(max(row['total_rss_kib'] for row in base_window)/1024,3),
          'light_use_rss_kib':light['total_rss_kib'],'light_use_rss_mib':light['total_rss_mib'],'light_use_under_150mib':light['total_rss_kib']<THRESH_KIB,
          'light_use_window_peak_rss_kib':max(row['total_rss_kib'] for row in light_window),'light_use_window_peak_rss_mib':round(max(row['total_rss_kib'] for row in light_window)/1024,3),
          'startup_peak_rss_kib':max((row['total_rss_kib'] for row in samples),default=0),'startup_peak_rss_mib':round(max((row['total_rss_kib'] for row in samples),default=0)/1024,3),
          'threshold_kib':THRESH_KIB,
          'measurement_method':'macOS /bin/ps RSS KiB, sum of GUI root plus recursive descendants and same launch process group'
        }
        result['status']='pass' if base['total_rss_kib']<THRESH_KIB and light['total_rss_kib']<THRESH_KIB else 'fail'
        result['events'].append({'event':'measurement_complete','timestamp_utc':utc()})
    except Exception as e:
        result['error']=repr(e)
        result['events'].append({'event':'error','timestamp_utc':utc(),'error':repr(e)})
    finally:
        if proc is not None:
            result['events'].append({'event':'teardown_started','timestamp_utc':utc(),'pid':proc.pid,'poll_before':proc.poll()})
            cleanup_tree(proc.pid,proc)
            result['events'].append({'event':'teardown_finished','timestamp_utc':utc(),'returncode':proc.poll()})
        if profile is not None:
            try: shutil.rmtree(profile)
            except Exception as e: result['events'].append({'event':'profile_cleanup_failed','timestamp_utc':utc(),'error':repr(e)})
            else: result['events'].append({'event':'profile_cleanup_removed_temp_state','timestamp_utc':utc(),'path':str(profile)})
        if lock_acquired:
            try: shutil.rmtree(LOCK)
            except Exception as e: result['events'].append({'event':'lock_cleanup_failed','timestamp_utc':utc(),'error':repr(e)})
            else: result['events'].append({'event':'runtime_lock_released','timestamp_utc':utc()})
        (ART/'result.raw.json').write_text(json.dumps(result,indent=2,sort_keys=True))
        print(json.dumps({'status':result['status'],'assessment':result.get('assessment'),'error':result.get('error')},indent=2))
if __name__=='__main__': main()
