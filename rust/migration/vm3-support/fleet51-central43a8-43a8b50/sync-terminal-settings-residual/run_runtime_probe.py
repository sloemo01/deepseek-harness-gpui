#!/usr/bin/env python3
"""fleet51 sync-terminal-settings-residual serialized runtime probe.
Evidence only: exact fresh binaries, fleet runtime lock, GUI screenshots,
backend-kill reconnect observation, then complete lane runtime cleanup."""
import hashlib,json,os,pathlib,shutil,signal,subprocess,time
from datetime import datetime,timezone
LANE='sync-terminal-settings-residual'; COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/sync-terminal-settings-residual')
ROOT=pathlib.Path('/Users/devin/dsh-fleet51-runtime'); MANIFEST=ROOT/'build-manifest.json'
LOCK=pathlib.Path('/tmp/dsh51-runtime-lock'); TMP=pathlib.Path('/tmp/dsh51-sync-terminal-settings-residual')
FINDBIN=pathlib.Path('/tmp/dsh51-stsr-find-window'); ACTIONS=ART/'logs/runtime-actions.jsonl'; SUMMARY=ART/'runtime-summary.json'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
 ACTIONS.parent.mkdir(parents=True,exist_ok=True)
 with ACTIONS.open('a') as f:f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw):return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args):
 r=run(['python3',str(ART/'macgui.py'),*map(str,args)])
 if r.returncode:raise RuntimeError(r.stderr.strip())
 return r.stdout.strip()
def sha_file(p):
 h=hashlib.sha256();n=0
 with open(p,'rb') as f:
  while True:
   b=f.read(1024*1024)
   if not b:break
   h.update(b);n+=len(b)
 return h.hexdigest(),n
def verify_binary(name):
 m=json.loads(MANIFEST.read_text());p=ROOT/name;sha,size=sha_file(p);st=p.stat();e=m.get('binaries',m.get('files',{}))[name]
 return {'path':str(p),'sha256':sha,'size':size,'mtime_epoch':st.st_mtime,'expected_sha256':e['sha256'],'expected_size':e['size'],'expected_mtime':e['mtime'],'sha256_match':sha==e['sha256'],'size_match':size==e['size']}
def find_window(pid):
 helper=[str(FINDBIN),str(pid)] if FINDBIN.exists() else ['swift',str(ART/'find-window.swift'),str(pid)]
 r=run(helper,timeout=10);line=(r.stdout.strip().splitlines() or [''])[0]
 if '|' not in line:return None
 parts=line.split('|');return {'id':parts[0],'pid':parts[1],'owner':parts[2],'x':parts[3],'y':parts[4],'w':parts[5],'h':parts[6],'raw':line}
def shot(name,pid):
 path=ART/'screenshots'/name;path.parent.mkdir(exist_ok=True);win=find_window(pid);mode='full-screen-fallback'
 if win:
  mode='window-'+win['id'];cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+win['id'],str(path)],capture_output=True)
  if cp.returncode:subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True);mode='full-screen-window-capture-failed'
 else:subprocess.run(['/usr/sbin/screencapture','-x',str(path)],capture_output=True)
 ent={'file':'screenshots/'+name,'mode':mode,'window':win,'utc':utc()}
 if path.exists():ent.update({'bytes':path.stat().st_size,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()})
 log('screenshot',**ent);return ent
def seed_project():
 for p in [TMP/'project',TMP/'home',TMP/'workspace',TMP/'instance',TMP/'runtime',TMP/'user-data']:p.mkdir(parents=True,exist_ok=True)
 (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet51-sync-runtime-probe","private":true,"dependencies":{}}\n')
 settings={'ui-settings-general':{'value':{},'revision':0},'ui-settings-models':{'value':{'credentialOnboarding':False},'revision':0},'ui-settings-account':{'value':{'version':1,'step':'welcome','purpose':None,'process':None,'completion':None,'usage':{'transcriptView':'compact','performanceUsage':'compact'},'developerTools':False},'revision':0},'ui-chat':{'value':{'transcriptView':None,'collapseTiming':'completion','foldedReplies':'all','performanceUsage':'detailed','linkOpening':'sidebar'},'revision':0},'ui-conversation':{'value':{'busyEnter':'queue'},'revision':0},'ui-settings':{'value':{'enabled':True},'revision':0},'locale':{'value':{'preference':None},'revision':0},'ui-theme':{'value':{'preference':'system','fontSize':14,'codeFontSize':11,'terminalFontSize':13,'textFontFamily':'','codeFontFamily':'','terminalFontFamily':''},'revision':0},'permission':{'value':{'defaultPreset':None},'revision':0},'action-cards':{'value':{'enabled':True},'revision':0},'session-log-deepseek':{'value':{'enabled':False},'revision':0},'llm':{'value':{'providers':{}},'revision':0}}
 sp=TMP/'project/desktop-backend/settings.json';sp.parent.mkdir(parents=True,exist_ok=True);sp.write_text(json.dumps(settings,indent=2))
 wid='55555555-3333-4333-8555-666666666666';records=TMP/'project/desktop-backend/workspace/records';records.mkdir(parents=True,exist_ok=True);now=utc()
 (records/(wid+'.json')).write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'sync-terminal-settings-runtime-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
 (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
def acquire_lock():
 deadline=time.time()+12*60
 while time.time()<deadline:
  try:os.mkdir(LOCK)
  except FileExistsError:time.sleep(.05);continue
  (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n');return True
 return False
def release_lock():
 try:(LOCK/'owner').unlink()
 except FileNotFoundError:pass
 try:LOCK.rmdir()
 except OSError:pass
def lane_processes():
 rows=[]
 for line in run(['ps','-axo','pid=,ppid=,args=']).stdout.splitlines():
  parts=line.strip().split(None,2)
  if len(parts)==3 and str(TMP) in parts[2]:rows.append({'pid':int(parts[0]),'ppid':int(parts[1]),'args':parts[2]})
 return rows
def kill_tree(proc):
 if proc and proc.poll() is None:
  try:os.killpg(proc.pid,signal.SIGTERM)
  except Exception:pass
  time.sleep(1)
 if proc and proc.poll() is None:
  try:os.killpg(proc.pid,signal.SIGKILL)
  except Exception:pass
 for row in lane_processes():
  try:os.kill(row['pid'],signal.SIGKILL)
  except Exception:pass
def host_children():
 return [r for r in lane_processes() if 'desktop-host' in r['args'] or ('/dsh' in r['args'] and 'desktop' in r['args'])]
def keypress(code,*mods):
 gui('key',code,*mods);log('key',code=code,mods=list(mods))
def type_text(text):
 gui('type',text);log('type',text=text)
def main():
 if ACTIONS.exists():ACTIONS.unlink()
 started=utc();log('start',lane=LANE,commit=COMMIT)
 try:subprocess.run(['swiftc',str(ART/'find-window.swift'),'-o',str(FINDBIN)],timeout=15,check=True,capture_output=True);log('find_window_helper_compiled')
 except Exception as e:log('find_window_helper_compile_failed',error=str(e))
 if not acquire_lock():
  owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable';log('lock_blocked',owner=owner);SUMMARY.write_text(json.dumps({'status':'blocked','reason':'runtime lock held','owner':owner,'utc':utc()},indent=2));return 75
 proc=None;summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':started}
 try:
  shutil.rmtree(TMP,ignore_errors=True);seed_project();manifest=json.loads(MANIFEST.read_text())
  summary['manifest']={'candidate_commit':manifest.get('candidate_commit'),'central_commit':manifest.get('central_commit'),'built_at':manifest.get('built_at'),'candidate_match':manifest.get('candidate_commit')==COMMIT}
  summary['binaries']={'dsh':verify_binary('dsh'),'dsh-gpui':verify_binary('dsh-gpui')};log('binary_verification',**summary['binaries'])
  cli_at=utc();cp=run([str(ROOT/'dsh'),'--version'],timeout=20);(ART/'logs/dsh-version.stdout').write_text(cp.stdout);(ART/'logs/dsh-version.stderr').write_text(cp.stderr)
  summary['cli_version']={'ran_at':cli_at,'exit_code':cp.returncode,'stdout':cp.stdout,'stderr':cp.stderr};log('cli_version',exit_code=cp.returncode,stdout=cp.stdout,stderr=cp.stderr)
  stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb');stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb');env=os.environ.copy();env.pop('DSH_DESKTOP_RUNTIME_DIR',None)
  env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'RUST_LOG':'info'})
  launch_at=utc();proc=subprocess.Popen([str(ROOT/'dsh-gpui')],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
  summary['gui']={'launched_at':launch_at,'pid':proc.pid,'screenshots':[]};log('launch',pid=proc.pid,binary=str(ROOT/'dsh-gpui'))
  for name,delay in [('00-early.png',.4),('01-paint.png',1.2)]:time.sleep(delay);summary['gui']['screenshots'].append(shot(name,proc.pid))
  try:gui('activate',proc.pid);log('activate',pid=proc.pid)
  except Exception as e:log('activate_error',error=str(e))
  deadline=time.time()+18
  while time.time()<deadline:
   txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt or proc.poll() is not None:break
   time.sleep(.35)
  errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
  summary['gui']['backend_ready']='backend Ready' in errtxt;summary['gui']['backend_ready_at']=utc();log('backend_ready',ready=summary['gui']['backend_ready'],exit=proc.poll())
  time.sleep(1);summary['gui']['screenshots'].append(shot('02-ready-preview.png',proc.pid))
  # Dismiss blocking preview/update notice using the known keyboard path, then click fallback.
  try:keypress(48);time.sleep(.35);keypress(36)
  except Exception as e:log('preview_keyboard_error',error=str(e))
  time.sleep(1.2);summary['gui']['screenshots'].append(shot('03-after-preview-keyboard.png',proc.pid))
  try:
   raw=gui('metrics',proc.pid);vals=tuple(int(float(v.strip().strip('()'))) for v in raw.strip().strip('()').split(','));x,y,w,h=vals;summary['gui']['window_metrics']={'x':x,'y':y,'w':w,'h':h}
   gui('click',x+852,y+554);log('click_preview_continue_fallback',x=x+852,y=y+554)
  except Exception as e:log('preview_click_error',error=str(e));x=y=w=h=0
  time.sleep(1.2);summary['gui']['screenshots'].append(shot('04-after-preview-click.png',proc.pid))
  # Create a session, open a terminal, and run a marker command. Cmd+N/Cmd+T use macOS key codes 45/17.
  try:keypress(45,'command down');time.sleep(1.7);summary['gui']['screenshots'].append(shot('05-after-cmd-n-session.png',proc.pid))
  except Exception as e:log('cmd_n_error',error=str(e))
  try:keypress(17,'command down');time.sleep(2.2);summary['gui']['screenshots'].append(shot('06-after-cmd-t-terminal.png',proc.pid))
  except Exception as e:log('cmd_t_error',error=str(e))
  try:
   type_text('echo FLEET51_SYNC_BEFORE_KILL');keypress(36);time.sleep(1.0);summary['gui']['screenshots'].append(shot('07-terminal-before-kill.png',proc.pid))
  except Exception as e:log('terminal_type_before_error',error=str(e))
  children_before=host_children();summary['host_children_before_kill']=children_before;log('host_children_before',children=children_before)
  victim=children_before[0]['pid'] if children_before else None
  if victim:
   kill_at=utc();os.kill(victim,signal.SIGKILL);summary['backend_kill']={'pid':victim,'killed_at':kill_at};log('backend_child_killed',pid=victim)
   time.sleep(1.0);summary['gui']['screenshots'].append(shot('08-after-backend-kill-1s.png',proc.pid))
   time.sleep(2.0);summary['gui']['screenshots'].append(shot('09-after-backend-kill-3s.png',proc.pid))
   time.sleep(4.0);summary['gui']['screenshots'].append(shot('10-after-backend-kill-7s.png',proc.pid))
   children_after=host_children();summary['host_children_after_kill']=children_after;log('host_children_after',children=children_after)
   try:
    gui('activate',proc.pid);type_text('echo FLEET51_SYNC_AFTER_KILL');keypress(36);time.sleep(1.4);summary['gui']['screenshots'].append(shot('11-terminal-after-restart-type.png',proc.pid))
   except Exception as e:log('terminal_type_after_error',error=str(e))
  else:log('backend_child_not_found')
  summary['gui']['process_alive_after_interactions']=proc.poll() is None
  errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
  summary['gui']['panic_in_stderr']='panic' in errtxt.lower();summary['stderr_tail']=errtxt[-12000:]
  summary['status']='completed'
 finally:
  log('finish_begin');kill_tree(proc)
  try:
   if proc:summary['gui']['final_exit']=proc.poll()
  except Exception:pass
  shutil.rmtree(TMP,ignore_errors=True)
  try:FINDBIN.unlink()
  except FileNotFoundError:pass
  summary['runtime_state_removed']=not TMP.exists() and not FINDBIN.exists();summary['finished_at']=utc();summary['lock_released_at']=utc();SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True));release_lock();log('finish',runtime_state_removed=not TMP.exists())
 return 0
if __name__=='__main__':raise SystemExit(main())
