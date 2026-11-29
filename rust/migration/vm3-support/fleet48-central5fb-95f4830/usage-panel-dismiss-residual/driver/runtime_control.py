#!/usr/bin/env python3
"""Stepwise fleet48 runtime controller for usage-panel dismissal validation.
Evidence-only. Mutable runtime state stays under /tmp/dsh48-usage-panel-runtime.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone

LANE='usage-panel-dismiss-residual'
COMMIT='95f4830e7a686e3877023d3e25579d64674e42f2'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/usage-panel-dismiss-residual')
TMP=pathlib.Path('/tmp/dsh48-usage-panel-runtime')
ROOT=pathlib.Path('/Users/devin/dsh-fleet48-runtime')
MANIFEST=ROOT/'build-manifest.json'
LOCK=pathlib.Path('/tmp/dsh48-runtime-lock')
STATE=pathlib.Path('/tmp/dsh48-usage-panel-control-state.json')
ACTIONS=ART/'logs/runtime-actions.jsonl'
GUI=ART/'driver/macgui.py'
FIND=ART/'driver/find-window.swift'
SEED=ART/'driver/seed_runtime.py'
RUNTIME_REPO='/Users/devin/dsh41-integrated-build'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError((r.stderr or r.stdout).strip())
    return r.stdout.strip()
def save_state(**kw):
    old={}
    if STATE.exists():
        try: old=json.loads(STATE.read_text())
        except Exception: old={}
    old.update(kw); STATE.write_text(json.dumps(old,indent=2,sort_keys=True))
def load_state(): return json.loads(STATE.read_text()) if STATE.exists() else {}
def sha_file(p):
    h=hashlib.sha256(); n=0
    with open(p,'rb') as f:
        while True:
            b=f.read(1024*1024)
            if not b: break
            h.update(b); n+=len(b)
    return h.hexdigest(),n

def verify():
    m=json.loads(MANIFEST.read_text())
    result={'manifest_candidate_commit':m.get('candidate_commit'),'required_candidate_commit':COMMIT,'candidate_match':m.get('candidate_commit')==COMMIT,'binary_built_at':m.get('built_at'),'verified_at':utc(),'binaries':{}}
    ok=result['candidate_match']
    for name in ('dsh','dsh-gpui'):
        p=ROOT/name; sha,size=sha_file(p); exp=m['binaries'][name]; st=p.stat()
        rec={'path':str(p),'sha256':sha,'size':size,'mtime_epoch':st.st_mtime,'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),'expected_sha256':exp['sha256'],'expected_size':exp['size'],'expected_mtime':exp['mtime'],'sha256_match':sha==exp['sha256'],'size_match':size==exp['size']}
        result['binaries'][name]=rec; ok = ok and rec['sha256_match'] and rec['size_match']
    rr=run(['git','-C',RUNTIME_REPO,'rev-parse','HEAD'])
    rs=run(['git','-C',RUNTIME_REPO,'status','--porcelain'])
    result['runtime_source_root']={'path':RUNTIME_REPO,'head':rr.stdout.strip(),'head_matches_candidate':rr.stdout.strip()==COMMIT,'status_porcelain_empty':rs.stdout.strip()==''}
    ok = ok and result['runtime_source_root']['head_matches_candidate']
    result['ok']=ok
    (ART/'logs/binary-verification-runtime.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
    log('binary_verification',**result)
    return result

def acquire():
    try: os.mkdir(LOCK)
    except FileExistsError:
        owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else ''
        log('runtime_lock_blocked',owner=owner); print(json.dumps({'acquired':False,'owner':owner})); return 1
    holder=subprocess.Popen(['python3','-c','import time;time.sleep(3600)'],start_new_session=True)
    owner=f'lane={LANE}\npid={holder.pid}\nacquired={utc()}\n'
    (LOCK/'owner').write_text(owner); (LOCK/'pid').write_text(str(holder.pid))
    save_state(lock_holder_pid=holder.pid,lock_acquired_at=utc())
    log('runtime_lock_acquired',pid=holder.pid)
    print(json.dumps({'acquired':True,'pid':holder.pid})); return 0

def release():
    st=load_state(); pid=st.get('lock_holder_pid')
    if pid:
        try: os.killpg(int(pid),signal.SIGTERM)
        except Exception: pass
    for f in ('owner','pid'):
        try: (LOCK/f).unlink()
        except FileNotFoundError: pass
    try: LOCK.rmdir()
    except OSError as e: log('runtime_lock_release_error',error=str(e)); return 1
    log('runtime_lock_released'); print(json.dumps({'released':True})); return 0

def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'workspace',TMP/'runtime',TMP/'instance',TMP/'user-data',TMP/'os-home']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet48-usage-panel-runtime-probe","private":true,"dependencies":{}}\n')
    r=run(['python3',str(SEED)])
    if r.returncode: raise RuntimeError('seed failed: '+r.stderr)
    seeded=json.loads(r.stdout)
    project=TMP/'home/profiles/desktop'
    shutil.copy2(ART/'seed-settings.json',project/'desktop-backend/settings.json')
    shutil.copy2(ART/'isolated-cordis.patch.yml.copy',project/'cordis.patch.yml')
    selection={'dsh.sessions.current':json.dumps({'sessionId':seeded['session_id']},separators=(',',':'))}
    (TMP/'instance/client-local-storage.json').write_text(json.dumps(selection,indent=2))
    log('seeded_runtime',output=r.stdout.strip(),preseeded_selection=seeded['session_id'],mock_settings=True)
    print(r.stdout.strip())

def mockstart():
    log_path=ART/'logs/mock-server.log'
    try: log_path.unlink()
    except FileNotFoundError: pass
    proc=subprocess.Popen(['python3',str(ART/'mock-openai-server.py'),str(log_path)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    save_state(mock_pid=proc.pid,mock_started_at=utc())
    log('mock_launch',pid=proc.pid,port=49345)
    print(json.dumps({'pid':proc.pid}))

def mockstatus():
    st=load_state(); pid=int(st.get('mock_pid',0)); alive=False
    if pid:
        try: os.kill(pid,0); alive=True
        except OSError: pass
    log_path=ART/'logs/mock-server.log'
    text=log_path.read_text(errors='replace') if log_path.exists() else ''
    out={'pid':pid,'alive':alive,'completion_count':sum('request complete' in line for line in text.splitlines()),'log_tail':text[-1000:]}
    log('mock_status',pid=pid,alive=alive,completion_count=out['completion_count'])
    print(json.dumps(out,indent=2))

def launch():
    v=verify()
    if not v['ok']: raise SystemExit('binary/runtime-source verification failed')
    stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
    env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
    env.update({'HOME':str(TMP/'os-home'),'DSH_DESKTOP_RUNTIME_DIR':RUNTIME_REPO,'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'home/profiles/desktop'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'MOCK_STREAM_API_KEY':'mock-key'})
    launch_at=utc(); proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd=str((TMP/'workspace').resolve()),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
    save_state(pid=proc.pid,launched_at=launch_at,binary_built_at=v['binary_built_at'])
    log('launch',pid=proc.pid,binary=str(ROOT/'dsh-gpui'),binary_built_at=v['binary_built_at'],launched_at=launch_at)
    print(json.dumps({'pid':proc.pid,'launched_at':launch_at}))

def status():
    st=load_state(); pid=int(st.get('pid',0)); alive=False
    if pid:
        try: os.kill(pid,0); alive=True
        except OSError: pass
    err=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
    out={'pid':pid,'alive':alive,'backend_ready':'backend Ready' in err,'stderr_tail':err[-1000:],'checked_at':utc()}
    log('status',**{k:v for k,v in out.items() if k!='stderr_tail'}); print(json.dumps(out,indent=2))

def find_window(pid):
    r=run(['swift',str(FIND),str(pid)],timeout=10)
    line=(r.stdout.strip().splitlines() or [''])[0]
    if '|' not in line: return None
    parts=line.split('|')
    return {'id':parts[0],'pid':parts[1],'owner':parts[2],'x':parts[3],'y':parts[4],'w':parts[5],'h':parts[6],'raw':line}

def shot(name):
    st=load_state(); pid=int(st['pid']); p=ART/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
    win=find_window(pid); mode='full-screen-fallback'
    if win:
        mode='window-'+win['id']; cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+win['id'],str(p)],capture_output=True)
        if cp.returncode: subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True); mode='full-screen-window-capture-failed'
    else: subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True)
    data=p.read_bytes(); entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'window':win,'mode':mode,'captured_at':utc()}
    log('screenshot',**entry); print(json.dumps(entry,indent=2))

def metrics():
    st=load_state(); raw=gui('metrics',int(st['pid'])).strip().strip('()')
    vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
    out={'x':vals[0],'y':vals[1],'w':vals[2],'h':vals[3],'captured_at':utc()}; log('window_metrics',**out); print(json.dumps(out))

def simple(cmd):
    st=load_state(); pid=int(st.get('pid',0))
    if cmd[0] in ('click','move','down','up'):
        log(cmd[0],x=float(cmd[1]),y=float(cmd[2])); print(gui(cmd[0],cmd[1],cmd[2]))
    elif cmd[0]=='key':
        log('key',code=int(cmd[1]),mods=cmd[2:]); print(gui('key',cmd[1],*cmd[2:]))
    elif cmd[0]=='type':
        log('type',text=cmd[1]); print(gui('type',cmd[1]))
    elif cmd[0]=='activate':
        log('activate',pid=pid); print(gui('activate',pid))
    else: raise SystemExit('unknown simple command')

def cleanup():
    st=load_state(); pid=st.get('pid'); mock_pid=st.get('mock_pid')
    if pid:
        try: os.killpg(int(pid),signal.SIGTERM)
        except Exception: pass
    if mock_pid:
        try: os.killpg(int(mock_pid),signal.SIGTERM)
        except Exception: pass
    time.sleep(1)
    for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
        parts=line.strip().split(None,1)
        if len(parts)==2 and str(TMP) in parts[1]:
            try: os.kill(int(parts[0]),signal.SIGKILL)
            except Exception: pass
    shutil.rmtree(TMP,ignore_errors=True)
    try: STATE.unlink()
    except FileNotFoundError: pass
    log('cleanup',runtime_state_removed=not TMP.exists(),finished_at=utc())
    print(json.dumps({'runtime_state_removed':not TMP.exists()}))

def main():
    cmd=sys.argv[1]
    if cmd=='verify': print(json.dumps(verify(),indent=2))
    elif cmd=='acquire': raise SystemExit(acquire())
    elif cmd=='release': raise SystemExit(release())
    elif cmd=='prepare': prepare()
    elif cmd=='mockstart': mockstart()
    elif cmd=='mockstatus': mockstatus()
    elif cmd=='launch': launch()
    elif cmd=='status': status()
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='metrics': metrics()
    elif cmd in ('click','move','down','up','key','type','activate'): simple(sys.argv[1:])
    elif cmd=='cleanup': cleanup()
    else: raise SystemExit('usage')
if __name__=='__main__': main()
