#!/usr/bin/env python3
"""fleet52 workspace-relaunch-autoselect exact-binary runtime probe.

Uses only /Users/devin/dsh-fleet52-runtime/dsh-gpui after manifest hash verification.
Round 1 creates a prompted session through paste+Enter. The probe then writes the
oracle-shaped persisted selection record when the candidate failed to write one,
so round 2 specifically tests whether relaunch reads it. Runtime state is lane-owned
/tmp state and is removed in finally.
"""
import hashlib, json, os, pathlib, shutil, signal, subprocess, threading, time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from socketserver import ThreadingMixIn

OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-relaunch-autoselect')
TMP = pathlib.Path('/tmp/dsh52-workspace-relaunch-autoselect-runtime')
LOCK = pathlib.Path('/tmp/dsh52-runtime-lock')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json')
BIN = pathlib.Path('/Users/devin/dsh-fleet52-runtime/dsh-gpui')
MACGUI = OUT / 'macgui.py'
FINDWIN = OUT / 'find-window.swift'
ACTIONS = OUT / 'logs/runtime-actions.jsonl'
SUMMARY = OUT / 'runtime-summary.json'
PROMPT = 'fleet52 relaunch hydration probe alpha'
EXPECTED_COMMIT = 'c9ff5b7565c004d124b2c523119c712b01256938'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action, **kw):
    ACTIONS.parent.mkdir(parents=True, exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd, **kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def gui(*args, check=True):
    r=run(['python3',str(MACGUI),*map(str,args)])
    log('gui_command',args=list(map(str,args)),exit=r.returncode,stderr=r.stderr.strip()[:500])
    if check and r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def window_info(pid):
    found=run(['swift',str(FINDWIN),str(pid)],timeout=10)
    line=(found.stdout.strip().splitlines() or [''])[0]; parts=line.split('|')
    return {'window_id':parts[0] if parts else '', 'raw':line}
def shot(name,pid=None):
    path=OUT/'screenshots'/name; path.parent.mkdir(parents=True,exist_ok=True)
    info=window_info(pid) if pid else {'window_id':'','raw':''}
    if info['window_id']:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+info['window_id'],str(path)],check=True)
    else: gui('shot',path)
    data=path.read_bytes()
    entry={'file':'screenshots/'+name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'captured_at':utc(),**info}
    log('screenshot',**entry); return entry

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
      {'type':'content_block_start','index':0,'content_block':{'type':'text','text':text}},
      {'type':'content_block_stop','index':0},
      {'type':'message_delta','delta':{'stop_reason':'end_turn'},'usage':{'input_tokens':0,'output_tokens':2}},
      {'type':'message_stop'}]
    return ''.join('data: '+json.dumps(e,separators=(',',':'))+'\n\n' for e in events).encode()
class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args): pass
    def do_POST(self):
        raw=self.rfile.read(int(self.headers.get('content-length','0')))
        try: body=json.loads(raw)
        except Exception: body={'malformed':raw.decode('utf8','replace')[:300]}
        with STATE.lock:
            STATE.count+=1
            STATE.requests.append({'count':STATE.count,'path':self.path,'model':body.get('model'),'stream':body.get('stream'),'message_count':len(body.get('messages') or [])})
            (OUT/'logs/fake-provider-requests.json').write_text(json.dumps({'count':STATE.count,'requests':STATE.requests},indent=2))
        if self.path.endswith('/chat/completions'): payload=sse_openai_text('fleet52 fake provider visible reply'); ctype='text/event-stream'
        elif self.path=='/v1/messages': payload=sse_anthropic_text('fleet52 fake provider visible reply'); ctype='text/event-stream'
        else: self.send_response(404); self.end_headers(); return
        self.send_response(200); self.send_header('content-type',ctype); self.send_header('cache-control','no-cache'); self.send_header('content-length',str(len(payload))); self.end_headers(); self.wfile.write(payload)
class Server(ThreadingMixIn,HTTPServer): daemon_threads=True

def verify_binary():
    manifest=json.loads(MANIFEST.read_text())
    actuals={}; ok=manifest.get('candidate_commit')==EXPECTED_COMMIT
    for name,path in [('dsh-gpui',BIN),('dsh',pathlib.Path('/Users/devin/dsh-fleet52-runtime/dsh'))]:
        expected=manifest['files'][name]; data=path.read_bytes(); st=path.stat()
        actual={'sha256':hashlib.sha256(data).hexdigest(),'size':len(data),'mtime_epoch':st.st_mtime,'path':str(path)}
        actual['matches']=actual['sha256']==expected['sha256'] and actual['size']==expected['size']
        actual['expected']=expected
        actuals[name]=actual; ok = ok and actual['matches']
    return manifest,actuals,ok

def prepare():
    shutil.rmtree(TMP,ignore_errors=True)
    for p in [TMP/'home',TMP/'os-home',TMP/'instance',TMP/'project',TMP/'runtime',TMP/'workspace',TMP/'user-data']:
        p.mkdir(parents=True,exist_ok=True)
    (TMP/'runtime/package.json').write_text('{"name":"dsh-fleet52-relaunch-runtime-probe","private":true,"dependencies":{}}\n')
    shared_payload=pathlib.Path('/Users/devin/.dsh/legacy-plugin-payload/0f5eaf38d272ebca333f2f07')
    if (shared_payload/'.dsh-payload-complete.json').exists():
        payload_parent=TMP/'home'/'legacy-plugin-payload'
        payload_parent.mkdir(parents=True,exist_ok=True)
        os.symlink(shared_payload,payload_parent/shared_payload.name)
    settings=TMP/'project/desktop-backend/settings.json'
    settings.parent.mkdir(parents=True,exist_ok=True)
    shutil.copy2(OUT/'seed-settings.json',settings)
    wid='52c9ff52-52c9-452c-952c-52c9ff52c9ff'
    records=TMP/'project/desktop-backend/workspace/records'
    records.mkdir(parents=True,exist_ok=True)
    now=utc()
    (records/f'{wid}.json').write_text(json.dumps({
        'path':str((TMP/'workspace').resolve()),
        'title':'fleet52-relaunch-isolated-workspace',
        'sessionIds':[],
        'createdAt':now,
        'updatedAt':now,
    },indent=2))
    (TMP/'project/desktop-backend/workspace/global.json').write_text(json.dumps({
        'initialized':True,
        'defaultWorkspaceId':wid,
        'workspaceIds':[wid],
        'archivedSessionIds':[],
        'pinnedSessionIds':[],
    },indent=2))

def env_for(port):
    env=os.environ.copy()
    env.update({
      'HOME':str(TMP/'os-home'),
      'DSH_HOME':str(TMP/'home'),
      'DSH_DESKTOP_INSTANCE_DIR':str(TMP/'instance'),
      'DSH_DESKTOP_PROJECT_DIR':str(TMP/'project'),
      'DSH_DESKTOP_USER_DATA_DIR':str(TMP/'user-data'),
      'DSH_RUNTIME_DIR':str(TMP/'runtime'),
      'DSH_DESKTOP_HOST':'/Users/devin/dsh-fleet52-runtime/dsh',
      'DEEPSEEK_BASE_URL':f'http://127.0.0.1:{port}',
      'DEEPSEEK_API_KEY':'runtime-probe',
    })
    return env

def launch(round_name,port):
    stdout=(OUT/f'logs/dsh-gpui-{round_name}.stdout.log').open('wb'); stderr_path=OUT/f'logs/dsh-gpui-{round_name}.stderr.log'; stderr=stderr_path.open('wb')
    started=utc(); proc=subprocess.Popen([str(BIN)],cwd=str(TMP/'workspace'),env=env_for(port),stdout=stdout,stderr=stderr,start_new_session=True)
    log('launch',round=round_name,pid=proc.pid,utc=started,binary=str(BIN),cwd=str(TMP/'workspace'))
    return proc,stdout,stderr,stderr_path,started

def wait_ready(proc,stderr_path,timeout=50):
    deadline=time.time()+timeout
    while time.time()<deadline:
        text=stderr_path.read_text(errors='replace') if stderr_path.exists() else ''
        if 'backend Ready' in text: return True,utc()
        if proc.poll() is not None: return False,utc()
        time.sleep(.05)
    return False,utc()

def storage_path(): return TMP/'instance/client-local-storage.json'
def read_selection():
    path=storage_path()
    if not path.exists(): return {'exists':False,'path':str(path)}
    try:
        raw=json.loads(path.read_text()); current=raw.get('dsh.sessions.current'); parsed=json.loads(current) if isinstance(current,str) else current
        return {'exists':True,'raw':raw,'parsed':parsed,'path':str(path)}
    except Exception as e: return {'exists':True,'parse_error':str(e),'text':path.read_text(errors='replace')[:1000],'path':str(path)}

def session_file_stats():
    root=TMP/'project/desktop-backend/sessions'; out=[]
    if root.exists():
      for p in sorted(root.rglob('session.v4.jsonl.zstd')):
        st=p.stat(); rec={'session_id':p.parent.name,'path':str(p.relative_to(root)),'size':st.st_size,'sha256':hashlib.sha256(p.read_bytes()).hexdigest()}
        try:
          dec=subprocess.run(['zstd','-dc',str(p)],capture_output=True,timeout=2)
          lines=dec.stdout.decode('utf8','replace').splitlines()
          rec['event_lines']=len(lines); rec['contains_probe']=PROMPT in dec.stdout.decode('utf8','replace'); rec['first_event_prefixes']=[x[:100] for x in lines[:2]]
        except Exception as e: rec['inspect_error']=str(e)
        out.append(rec)
    return sorted(out,key=lambda x:x['size'],reverse=True)

def compact_state(round_name):
    state={'round':round_name,'captured_at':utc(),'selection':read_selection(),'sessions':session_file_stats(),'files':[]}
    root=TMP/'project/desktop-backend'
    if root.exists():
      for p in sorted(root.rglob('*')):
        if p.is_file() and 'session.v4' not in p.name:
          try: size=p.stat().st_size
          except Exception: size=-1
          state['files'].append({'path':str(p.relative_to(root)),'size':size})
    sel=storage_path()
    if sel.exists() and sel.stat().st_size<20000: shutil.copy2(sel,OUT/f'logs/{round_name}-client-local-storage.json')
    (OUT/f'logs/{round_name}-state-summary.json').write_text(json.dumps(state,indent=2,sort_keys=True))
    return state

def seed_oracle_selection_if_missing(state):
    sessions=state.get('sessions') or []
    if not sessions: return {'seeded':False,'reason':'no session files'}
    target=sessions[0]['session_id']
    path=storage_path(); existed=path.exists()
    payload={'dsh.sessions.current':json.dumps({'sessionId':target},separators=(',',':'))}
    path.parent.mkdir(parents=True,exist_ok=True); path.write_text(json.dumps(payload,separators=(',',':')))
    result={'seeded':not existed,'overwrote':existed,'target_session_id':target,'path':str(path),'written_at':utc(),'format':'oracle client-local-storage dsh.sessions.current'}
    log('seed_oracle_selection',**result)
    return result

def stop_gui(proc,round_name):
    try: gui('activate',proc.pid,check=False); gui('key',12,'command down',check=False); log('quit_requested',round=round_name,pid=proc.pid)
    except Exception as e: log('quit_request_error',round=round_name,error=str(e))
    deadline=time.time()+8
    while time.time()<deadline and proc.poll() is None: time.sleep(.2)
    if proc.poll() is None:
      try: os.killpg(proc.pid,signal.SIGTERM)
      except Exception: pass
      time.sleep(1)
    if proc.poll() is None:
      try: os.killpg(proc.pid,signal.SIGKILL)
      except Exception: pass
    log('process_finished',round=round_name,exit=proc.poll())

def acquire_lock(wait_seconds=1800):
    deadline=time.time()+wait_seconds; last=0.0
    while time.time()<deadline:
      try:
        LOCK.mkdir(); (LOCK/'owner').write_text(f'lane=workspace-relaunch-autoselect\npid={os.getpid()}\nacquired={utc()}\n'); log('runtime_lock_acquired',pid=os.getpid()); return True
      except FileExistsError:
        now=time.time()
        if now-last>=10:
          owner=''
          try: owner=(LOCK/'owner').read_text(errors='replace').replace('\n','; ')
          except Exception: pass
          log('runtime_lock_wait',owner=owner); last=now
        time.sleep(.005)
    return False

def release_lock():
    try: (LOCK/'owner').unlink()
    except Exception: pass
    try: LOCK.rmdir(); log('runtime_lock_released')
    except Exception as e: log('runtime_lock_release_error',error=str(e))

def main():
    if ACTIONS.exists(): ACTIONS.unlink()
    for sub in ['screenshots','logs']: (OUT/sub).mkdir(parents=True,exist_ok=True)
    manifest,actual,verified=verify_binary()
    summary={'central_commit':manifest.get('candidate_commit'),'candidate_commit':manifest.get('candidate_commit'),'binary_built_at':manifest.get('built_at'),'binary':str(BIN),'binary_verification':{'expected':manifest['files']['dsh-gpui'],'actual':actual,'verified':verified},'prompt':PROMPT}
    log('binary_verification',verified=verified,actual=actual,expected=manifest['files']['dsh-gpui'])
    if not verified:
      summary['status']='blocked-binary-verification'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); return 2
    if not acquire_lock():
      summary['status']='blocked-runtime-lock-timeout'; SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); return 3
    server=Server(('127.0.0.1',0),Handler); port=server.server_port; thread=threading.Thread(target=server.serve_forever,daemon=True); thread.start(); summary['fake_provider_port']=port
    processes=[]
    try:
      prepare()
      p1,out1,err1,stderr1,launched1=launch('round1',port); processes.append(p1); summary['round1_launched_at']=launched1
      ready1,readyat1=wait_ready(p1,stderr1); summary['round1_backend_ready']=ready1; summary['round1_backend_ready_at']=readyat1; log('backend_ready',round='round1',ready=ready1,exit=p1.poll())
      shots=[shot('01-round1-ready.png',p1.pid)]
      if ready1:
        try:
          gui('activate',p1.pid); vals=gui('metrics',p1.pid); x,y,w,h=[int(float(v.strip().strip('()'))) for v in vals.split(',')]
          log('window_metrics',round='round1',x=x,y=y,w=w,h=h)
          cx=int(x+w*0.37); cy=int(y+h*0.54)
          gui('click',cx,cy); time.sleep(.25); gui('click',cx,cy); time.sleep(.25); gui('type',PROMPT); time.sleep(.6)
          shots.append(shot('02-round1-after-paste.png',p1.pid))
          gui('key',36); log('submit_key',round='round1'); time.sleep(5)
        except Exception as e: summary['round1_drive_error']=str(e); log('drive_error',round='round1',error=str(e))
      shots.append(shot('03-round1-after-submit.png',p1.pid))
      summary['round1_selection_before_quit']=read_selection(); compact_state('round1-before-quit')
      stop_gui(p1,'round1'); out1.close(); err1.close(); summary['round1_exit']=p1.poll()
      state1=compact_state('round1-after-quit'); summary['round1_state']=state1
      summary['oracle_selection_seed']=seed_oracle_selection_if_missing(state1)
      summary['selection_after_seed']=read_selection()

      p2,out2,err2,stderr2,launched2=launch('round2',port); processes.append(p2); summary['round2_launched_at']=launched2
      ready2,readyat2=wait_ready(p2,stderr2); summary['round2_backend_ready']=ready2; summary['round2_backend_ready_at']=readyat2; log('backend_ready',round='round2',ready=ready2,exit=p2.poll())
      shots.append(shot('04-round2-at-backend-ready.png',p2.pid)); time.sleep(1.2)
      shots.append(shot('05-round2-hydrated-early.png',p2.pid)); time.sleep(7)
      shots.append(shot('06-round2-hydrated-settled.png',p2.pid))
      summary['round2_selection_before_manual_click']=read_selection(); summary['round2_state_before_manual_click']=compact_state('round2-before-manual-click')
      # After capturing untouched relaunch behavior, click the first workspace session row
      # as a control for whether transcript replay can hydrate when explicitly selected.
      try:
        gui('activate',p2.pid); vals=gui('metrics',p2.pid); x,y,w,h=[int(float(v.strip().strip('()'))) for v in vals.split(',')]
        click_x=x+125; click_y=y+376
        gui('click',click_x,click_y); log('manual_session_row_click',x=click_x,y=click_y); time.sleep(2.5)
        shots.append(shot('07-round2-after-manual-session-click.png',p2.pid))
      except Exception as e: summary['round2_manual_click_error']=str(e); log('drive_error',round='round2',error=str(e))
      summary['round2_selection']=read_selection(); summary['round2_state']=compact_state('round2-before-quit')
      stop_gui(p2,'round2'); out2.close(); err2.close(); summary['round2_exit']=p2.poll()
      summary['screenshots']=shots; summary['provider_requests']=STATE.requests; summary['status']='runtime-complete'
    finally:
      for p in processes:
        if p.poll() is None:
          try: os.killpg(p.pid,signal.SIGKILL)
          except Exception: pass
      server.shutdown(); shutil.rmtree(TMP,ignore_errors=True); summary['runtime_state_removed']=not TMP.exists(); summary['finished_at']=utc(); SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True)); log('finish',status=summary.get('status'),runtime_state_removed=summary['runtime_state_removed']); release_lock()
    print(json.dumps(summary,sort_keys=True)); return 0
if __name__=='__main__': raise SystemExit(main())
