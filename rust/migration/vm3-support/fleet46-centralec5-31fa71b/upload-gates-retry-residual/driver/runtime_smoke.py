#!/usr/bin/env python3
import hashlib,json,os,pathlib,shutil,signal,subprocess,time
from datetime import datetime,timezone
LANE='upload-gates-retry-residual'; COMMIT='31fa71b4669701467269b310d760e99e69779a77'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/upload-gates-retry-residual')
ROOT=pathlib.Path('/Users/devin/dsh-fleet46-runtime'); LOCK=pathlib.Path('/tmp/dsh46-runtime-lock'); TMP=pathlib.Path('/tmp/dsh46-upload-gates-runtime')
ACTIONS=ART/'logs/runtime-actions.jsonl'; SUMMARY=ART/'runtime-summary.json'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
 ACTIONS.parent.mkdir(parents=True,exist_ok=True)
 with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
 r=run(['python3',str(ART/'driver/macgui.py'),*map(str,args)])
 if r.returncode: raise RuntimeError(r.stderr.strip())
 return r.stdout.strip()
def sha(p):
 h=hashlib.sha256(); data=p.read_bytes(); h.update(data); return h.hexdigest(),len(data)
def shot(name,pid):
 out=ART/'screenshots'/name; out.parent.mkdir(exist_ok=True)
 rr=run(['swift',str(ART/'driver/find-window.swift'),str(pid)],timeout=10)
 line=(rr.stdout.strip().splitlines() or [''])[0]; mode='full-screen-fallback'
 if '|' in line:
  wid=line.split('|')[0]; mode='window-'+wid
  cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(out)],capture_output=True)
  if cp.returncode: subprocess.run(['/usr/sbin/screencapture','-x',str(out)],capture_output=True); mode='full-screen-window-capture-failed'
 else: subprocess.run(['/usr/sbin/screencapture','-x',str(out)],capture_output=True)
 ent={'file':'screenshots/'+name,'mode':mode,'window':line,'captured_at':utc()}
 if out.exists(): ent.update(bytes=out.stat().st_size,sha256=hashlib.sha256(out.read_bytes()).hexdigest())
 log('screenshot',**ent); return ent
def acquire():
 try: os.mkdir(LOCK)
 except FileExistsError: return False
 (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n')
 return True
def release():
 try:(LOCK/'owner').unlink()
 except FileNotFoundError:pass
 try:LOCK.rmdir()
 except OSError:pass
def killtree(proc):
 if proc and proc.poll() is None:
  try:os.killpg(proc.pid,signal.SIGTERM)
  except Exception:pass
  time.sleep(.8)
 if proc and proc.poll() is None:
  try:os.killpg(proc.pid,signal.SIGKILL)
  except Exception:pass
 for line in run(['ps','-axo','pid=,args=']).stdout.splitlines():
  parts=line.strip().split(None,1)
  if len(parts)==2 and str(TMP) in parts[1]:
   try:os.kill(int(parts[0]),signal.SIGKILL)
   except Exception:pass
def seed():
 for p in [TMP/'project',TMP/'home',TMP/'workspace',TMP/'instance',TMP/'runtime',TMP/'user-data']: p.mkdir(parents=True,exist_ok=True)
 (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet46-upload-gates-runtime-probe","private":true,"dependencies":{}}\n')
 sp=TMP/'project/desktop-backend/settings.json'; sp.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(ART/'driver/seed-settings.json',sp)
 wid='45454545-3333-4333-8444-666666666666'; records=TMP/'project/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
 now=utc(); (records/(wid+'.json')).write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'upload-gates-runtime-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
 (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
def main():
 if ACTIONS.exists(): ACTIONS.unlink()
 log('start',lane=LANE,commit=COMMIT)
 wait_start=time.time(); acquired=acquire()
 while not acquired and time.time()-wait_start < 720:
  owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
  log('lock_wait',owner=owner,elapsed_seconds=round(time.time()-wait_start,3))
  time.sleep(20)
  acquired=acquire()
 if not acquired:
  owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'
  log('lock_blocked',owner=owner); SUMMARY.write_text(json.dumps({'status':'blocked-lock-contention','owner':owner,'utc':utc()},indent=2)); return 75
 proc=None; summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':utc()}
 try:
  shutil.rmtree(TMP,ignore_errors=True); seed(); manifest=json.loads((ROOT/'build-manifest.json').read_text())
  binary=ROOT/'dsh-gpui'; digest,size=sha(binary); expected=manifest['binaries']['dsh-gpui']
  summary.update(manifest_built_at=manifest.get('built_at'),manifest_candidate_commit=manifest.get('candidate_commit'),binary=str(binary),binary_sha256=digest,binary_size=size,binary_verified=(manifest.get('candidate_commit')==COMMIT and digest==expected['sha256'] and size==expected['size']),binary_mtime=str(binary.stat().st_mtime))
  log('binary_verification',**{k:summary[k] for k in ['binary','binary_sha256','binary_size','binary_verified','manifest_built_at']})
  if not summary['binary_verified']: raise SystemExit('fresh binary verification failed')
  stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
  env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data')})
  launched=utc(); proc=subprocess.Popen([str(binary)],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
  summary.update(launched_at=launched,pid=proc.pid,screenshots=[]); log('launch',pid=proc.pid,binary=str(binary),binary_built_at=manifest.get('built_at'))
  deadline=time.time()+20; ready=False
  while time.time()<deadline:
   txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt: ready=True; break
   if proc.poll() is not None: break
   time.sleep(.35)
  summary['backend_ready']=ready; summary['backend_wait_ended_at']=utc(); log('backend_ready',ready=ready,exit=proc.poll())
  try: gui('activate',proc.pid)
  except Exception as e: log('activate_error',error=str(e))
  time.sleep(.8); summary['screenshots'].append(shot('00-initial-backend-ready.png',proc.pid))
  try:
   gui('key',45,'command down'); log('key_cmd_n_new_session'); time.sleep(2.0)
   summary['screenshots'].append(shot('01-after-cmd-n.png',proc.pid))
   gui('type','/file'); log('type_slash_file'); time.sleep(.8)
   summary['screenshots'].append(shot('02-slash-file-composer.png',proc.pid))
  except Exception as e: summary['drive_error']=str(e); log('drive_error',error=str(e))
  errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
  summary['panic_in_stderr']='panic' in errtxt.lower(); summary['process_alive_after_interactions']=proc.poll() is None; summary['status']='completed'
 finally:
  log('finish_begin'); killtree(proc); shutil.rmtree(TMP,ignore_errors=True)
  summary['runtime_state_removed']=not TMP.exists(); summary['finished_at']=utc(); SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
  release(); log('finish',runtime_state_removed=not TMP.exists())
 return 0
if __name__=='__main__': raise SystemExit(main())
