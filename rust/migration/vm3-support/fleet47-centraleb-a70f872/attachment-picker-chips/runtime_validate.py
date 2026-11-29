#!/usr/bin/env python3
"""fleet47 attachment-picker runtime probe. Evidence-only; holds fleet lock for all GUI interaction."""
import hashlib,json,os,pathlib,shutil,signal,subprocess,threading,time,base64
from datetime import datetime,timezone
from http.server import BaseHTTPRequestHandler,HTTPServer
from socketserver import ThreadingMixIn
LANE='attachment-picker-chips'; COMMIT='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/attachment-picker-chips')
ROOT=pathlib.Path('/Users/devin/dsh-fleet47-runtime'); LOCK=pathlib.Path('/tmp/dsh47-runtime-lock'); TMP=pathlib.Path('/tmp/dsh47-attachment-picker-runtime')
ACTIONS=ART/'logs/runtime-actions.jsonl'; SUMMARY=ART/'runtime-summary.json'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
 ACTIONS.parent.mkdir(parents=True,exist_ok=True)
 with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args,check=True):
 r=run(['python3',str(ART/'macgui.py'),*map(str,args)])
 if check and r.returncode: raise RuntimeError(r.stderr.strip())
 return r.stdout.strip()
def sha(p):
 data=p.read_bytes(); return hashlib.sha256(data).hexdigest(),len(data)
def shot(name,pid):
 out=ART/'screenshots'/name; out.parent.mkdir(exist_ok=True)
 rr=run(['swift',str(ART/'find-window.swift'),str(pid)],timeout=10)
 line=(rr.stdout.strip().splitlines() or [''])[0]; mode='full-screen-fallback'
 if '|' in line:
  wid=line.split('|')[0]; mode='window-'+wid
  cp=subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(out)],capture_output=True)
  if cp.returncode: subprocess.run(['/usr/sbin/screencapture','-x',str(out)],capture_output=True); mode='full-screen-window-capture-failed'
 else: subprocess.run(['/usr/sbin/screencapture','-x',str(out)],capture_output=True)
 ent={'file':'screenshots/'+name,'mode':mode,'window':line,'captured_at':utc()}
 if out.exists(): ent.update(bytes=out.stat().st_size,sha256=hashlib.sha256(out.read_bytes()).hexdigest())
 log('screenshot',**ent); return ent
class ProviderState:
 def __init__(self): self.count=0; self.requests=[]; self.lock=threading.Lock()
STATE=ProviderState()
def sse_openai_text(text):
 chunk={'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'fake','choices':[{'index':0,'delta':{'role':'assistant','content':text},'finish_reason':None}]}
 done={'id':'chatcmpl-fake','object':'chat.completion.chunk','created':int(time.time()),'model':'fake','choices':[{'index':0,'delta':{},'finish_reason':'stop'}]}
 return (f'data: {json.dumps(chunk,separators=(",",":"))}\n\ndata: {json.dumps(done,separators=(",",":"))}\n\ndata: [DONE]\n\n').encode()
def sse_anthropic_text(text):
 events=[
 {'type':'message_start','message':{'id':'msg_fake','type':'message','role':'assistant','model':'fake','content':[],'usage':{'input_tokens':1,'output_tokens':1}}},
 {'type':'content_block_start','index':0,'content_block':{'type':'text','text':text}}, {'type':'content_block_stop','index':0},
 {'type':'message_delta','delta':{'stop_reason':'end_turn'},'usage':{'input_tokens':0,'output_tokens':2}}, {'type':'message_stop'}]
 return ''.join('data: '+json.dumps(e,separators=(',',':'))+'\n\n' for e in events).encode()
class Handler(BaseHTTPRequestHandler):
 def log_message(self,*args): pass
 def do_POST(self):
  raw=self.rfile.read(int(self.headers.get('content-length','0')))
  try: body=json.loads(raw)
  except Exception: body={}
  with STATE.lock:
   STATE.count+=1; STATE.requests.append({'count':STATE.count,'path':self.path,'model':body.get('model'),'messages':len(body.get('messages') or [])})
  if self.path=='/v1/messages': payload=sse_anthropic_text('attachment picker fake reply'); ctype='text/event-stream'
  elif self.path.endswith('/chat/completions'): payload=sse_openai_text('attachment picker fake reply'); ctype='text/event-stream'
  else: self.send_response(404); self.end_headers(); return
  self.send_response(200); self.send_header('content-type',ctype); self.send_header('content-length',str(len(payload))); self.end_headers(); self.wfile.write(payload)
class Server(ThreadingMixIn,HTTPServer): daemon_threads=True
def acquire(wait_seconds=1500):
 deadline=time.time()+wait_seconds; last=0
 while time.time()<deadline:
  try:
   os.mkdir(LOCK); (LOCK/'owner').write_text(f'lane={LANE}\npid={os.getpid()}\nacquired={utc()}\n'); log('runtime_lock_acquired',pid=os.getpid()); return True
  except FileExistsError:
   if time.time()-last>20:
    owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'; log('runtime_lock_wait',owner=owner); last=time.time()
   time.sleep(.05)
 return False
def release():
 try:(LOCK/'owner').unlink()
 except FileNotFoundError:pass
 try:LOCK.rmdir(); log('runtime_lock_released')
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
 (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet47-attachment-picker-runtime-probe","private":true,"dependencies":{}}\n')
 sp=TMP/'project/desktop-backend/settings.json'; sp.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(ART/'seed-settings.json',sp)
 wid='46464646-3333-4333-8444-666666666666'; records=TMP/'project/desktop-backend/workspace/records'; records.mkdir(parents=True,exist_ok=True)
 now=utc(); (records/(wid+'.json')).write_text(json.dumps({'path':str((TMP/'workspace').resolve()),'title':'attachment-picker-runtime-workspace','sessionIds':[],'createdAt':now,'updatedAt':now},indent=2))
 (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({'initialized':True,'defaultWorkspaceId':wid,'workspaceIds':[wid],'archivedSessionIds':[],'pinnedSessionIds':[]},indent=2))
 (TMP/'picked.txt').write_text('fleet47 picked text probe\n')
 # valid 1x1 png
 (TMP/'picked.png').write_bytes(base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='))
def choose_path(path,pid):
 # macOS open panel: Cmd+Shift+G, focus the Go-to-Folder field explicitly,
 # type the absolute path, accept the sheet, then accept the panel.
 gui('key',5,'command down','shift down'); time.sleep(1.2)
 rr=run(['swift',str(ART/'find-window.swift'),str(pid)],timeout=10)
 line=(rr.stdout.strip().splitlines() or [''])[0]
 try:
  _wid,_pid,_owner,x,y,w,h=line.split('|')[:7]
  # The sheet's input is centered horizontally and about 75px below the panel top.
  gui('click',float(x)+float(w)*0.48,float(y)+75,check=False); time.sleep(.2)
 except Exception as e: log('go_to_folder_click_error',error=str(e),window=line)
 gui('type',str(path)); time.sleep(.35)
 gui('key',36); time.sleep(.9)
 gui('key',36); time.sleep(1.6)
def invoke_picker():
 gui('type','/file'); time.sleep(.55)
 gui('key',36); time.sleep(1.0)
def main():
 ACTIONS.parent.mkdir(exist_ok=True); (ART/'screenshots').mkdir(exist_ok=True)
 if ACTIONS.exists(): ACTIONS.unlink()
 log('start',lane=LANE,commit=COMMIT)
 manifest=json.loads((ROOT/'build-manifest.json').read_text()); binary=ROOT/'dsh-gpui'; digest,size=sha(binary); expected=manifest['binaries']['dsh-gpui']
 summary={'status':'error','lane':LANE,'candidate_commit':COMMIT,'started_at':utc(),'manifest_built_at':manifest.get('built_at'),'manifest_candidate_commit':manifest.get('candidate_commit'),'binary':str(binary),'binary_sha256':digest,'binary_size':size,'binary_verified':manifest.get('candidate_commit')==COMMIT and digest==expected['sha256'] and size==expected['size'],'binary_mtime':str(binary.stat().st_mtime),'screenshots':[]}
 log('binary_verification',**{k:summary[k] for k in ['binary','binary_sha256','binary_size','binary_verified','manifest_built_at']})
 if not summary['binary_verified']: SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); return 2
 if not acquire():
  owner=(LOCK/'owner').read_text(errors='replace') if (LOCK/'owner').exists() else 'owner unreadable'; summary.update(status='blocked-runtime-lock-timeout',lock_owner=owner); SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); log('lock_blocked',owner=owner); return 75
 server=Server(('127.0.0.1',0),Handler); port=server.server_port; threading.Thread(target=server.serve_forever,daemon=True).start(); summary['fake_provider_port']=port
 proc=None
 try:
  shutil.rmtree(TMP,ignore_errors=True); seed()
  stdout=(ART/'logs/dsh-gpui.stdout.log').open('wb'); stderr=(ART/'logs/dsh-gpui.stderr.log').open('wb')
  env=os.environ.copy(); env.pop('DSH_DESKTOP_RUNTIME_DIR',None); env.update({'DSH_RUNTIME_DIR':str(TMP/'runtime'),'DSH_HOME':str(TMP/'home'),'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),'DEEPSEEK_BASE_URL':f'http://127.0.0.1:{port}','DEEPSEEK_API_KEY':'runtime-probe'})
  launched=utc(); proc=subprocess.Popen([str(binary)],cwd=str(TMP/'workspace'),env=env,stdout=stdout,stderr=stderr,start_new_session=True)
  summary.update(launched_at=launched,pid=proc.pid); log('launch',pid=proc.pid,binary=str(binary),binary_built_at=manifest.get('built_at'))
  deadline=time.time()+25; ready=False
  while time.time()<deadline:
   txt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
   if 'backend Ready' in txt: ready=True; break
   if proc.poll() is not None: break
   time.sleep(.25)
  summary['backend_ready']=ready; summary['backend_wait_ended_at']=utc(); log('backend_ready',ready=ready,exit=proc.poll())
  gui('activate',proc.pid,check=False); time.sleep(.8); summary['screenshots'].append(shot('00-backend-ready.png',proc.pid))
  # Create an ordinary session through the hero composer, then exercise the native picker twice.
  gui('type','attachment picker session bootstrap'); time.sleep(.2); gui('key',36); log('bootstrap_prompt_submitted'); time.sleep(5.0)
  summary['screenshots'].append(shot('01-session-after-bootstrap.png',proc.pid))
  invoke_picker(); log('picker_invoked_text'); summary['screenshots'].append(shot('02-native-picker-text-open.png',proc.pid))
  choose_path(TMP/'picked.txt',proc.pid); log('picker_text_path_chosen',path=str(TMP/'picked.txt')); summary['screenshots'].append(shot('03-after-text-picked.png',proc.pid))
  time.sleep(2.0); summary['screenshots'].append(shot('04-text-chip-settled.png',proc.pid))
  invoke_picker(); log('picker_invoked_image'); summary['screenshots'].append(shot('05-native-picker-image-open.png',proc.pid))
  choose_path(TMP/'picked.png',proc.pid); log('picker_image_path_chosen',path=str(TMP/'picked.png')); time.sleep(2.0); summary['screenshots'].append(shot('06-after-image-picked.png',proc.pid))
  summary['provider_requests']=STATE.requests
  errtxt=(ART/'logs/dsh-gpui.stderr.log').read_text(errors='replace') if (ART/'logs/dsh-gpui.stderr.log').exists() else ''
  summary['panic_in_stderr']='panic' in errtxt.lower(); summary['process_alive_after_interactions']=proc.poll() is None; summary['status']='completed'
 except Exception as e:
  summary['drive_error']=str(e); log('drive_error',error=str(e))
 finally:
  log('finish_begin'); killtree(proc); server.shutdown(); shutil.rmtree(TMP,ignore_errors=True)
  summary['runtime_state_removed']=not TMP.exists(); summary['finished_at']=utc(); SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True))
  release(); log('finish',runtime_state_removed=not TMP.exists())
 print(json.dumps(summary,sort_keys=True)); return 0
if __name__=='__main__': raise SystemExit(main())
