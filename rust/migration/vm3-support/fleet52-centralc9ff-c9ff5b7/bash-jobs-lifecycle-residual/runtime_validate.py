#!/usr/bin/env python3
"""Runtime schema/composition probe for fleet52 bash-jobs-lifecycle-residual."""
import base64, hashlib, http.client, json, os, secrets, shutil, signal, socket, subprocess, sys, time, traceback
from datetime import datetime, timezone
from urllib.parse import urlparse
import pathlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/bash-jobs-lifecycle-residual')
TMP=pathlib.Path('/tmp/dsh52-bash-jobs-lifecycle-runtime')
BIN='/Users/devin/dsh-fleet52-runtime/dsh'
RUNTIME='/Users/devin/dsh-central-baea'
LOCK=pathlib.Path('/tmp/dsh52-runtime-lock')
MANIFEST=pathlib.Path('/Users/devin/dsh-fleet52-runtime/build-manifest.json')
COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha(p):
 h=hashlib.sha256()
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''): h.update(b)
 return h.hexdigest()

def unary(host, endpoint, args, timeout=15):
 rpc='r-'+secrets.token_hex(8)
 body=json.dumps({'type':'client-request','rpcId':rpc,'method':endpoint,'payload':{'args':args}},separators=(',',':'))
 p=urlparse(host['url']); conn=http.client.HTTPConnection(p.hostname,p.port,timeout=timeout)
 conn.request('POST','/api/'+endpoint,body=body,headers={'content-type':'application/json','cookie':host['cookie'],'origin':host['url']})
 res=conn.getresponse(); raw=res.read(); conn.close()
 entry={'time':utc(),'endpoint':endpoint,'status':res.status,'raw':raw.decode('utf-8','replace')}
 if res.status!=200: return {'http_error':True,'entry':entry}
 outer=json.loads(raw); result=outer.get('result') or {}
 entry['result']=result
 return {'value':result.get('value') if result.get('ok') is True else {'remote_error':result.get('error')},'entry':entry}

def read_frame(fileobj, parent, timeout):
 parent.settimeout(timeout); line=fileobj.readline()
 if not line: raise EOFError('control channel closed')
 return json.loads(line.decode())

def acquire_lock():
 deadline=time.time()+1500
 while time.time()<deadline:
  try:
   os.mkdir(LOCK)
   (LOCK/'owner').write_text(f'lane=bash-jobs-lifecycle-residual\npid={os.getpid()}\nacquired={utc()}\n')
   return True,utc()
  except FileExistsError: time.sleep(.1)
 return False,utc()

def release_lock():
 try: (LOCK/'owner').unlink()
 except FileNotFoundError: pass
 try: LOCK.rmdir()
 except OSError: pass

def start_host(result):
 shutil.rmtree(TMP,ignore_errors=True)
 (TMP/'home/profiles').mkdir(parents=True)
 (TMP/'work').mkdir()
 try: os.symlink('/Users/devin/.dsh/legacy-plugin-payload',TMP/'home/legacy-plugin-payload')
 except FileExistsError: pass
 shutil.copytree('/Users/devin/.dsh/profiles/desktop',TMP/'profile-desktop')
 shutil.rmtree(TMP/'profile-desktop/desktop-backend',ignore_errors=True)
 parent,child=socket.socketpair(); child_fd=child.fileno(); stderr_path=str(TMP/'desktop-host.stderr')
 env=os.environ.copy(); env['DSH_HOME']=str(TMP/'home'); env['DSH_RUNTIME_DIR']=RUNTIME
 # Non-secret placeholder: enough for credential resolution so the production composer reaches and logs request/header; no real key is written.
 env['NVIDIA_NIM_API_KEY']='fleet52-schema-probe-placeholder'
 pid=os.fork()
 if pid==0:
  try:
   if child_fd!=3: os.dup2(child_fd,3)
   devnull=os.open('/dev/null',os.O_RDONLY); logfd=os.open(stderr_path,os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
   os.dup2(devnull,0); os.dup2(logfd,1); os.dup2(logfd,2); os.chdir(str(TMP/'work'))
   os.execvpe(BIN,[BIN,'desktop-host',RUNTIME,str(TMP/'profile-desktop')],env)
  except BaseException: os._exit(127)
 child.close(); fileobj=parent.makefile('rb',buffering=0)
 launched=utc(); first=read_frame(fileobj,parent,15)
 result['control_frames']=[first]
 secret=base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip('=')
 parent.sendall((json.dumps({'type':'desktop-auth','secret':secret},separators=(',',':'))+'\n').encode())
 deadline=time.time()+100; url=None
 while time.time()<deadline:
  frame=read_frame(fileobj,parent,max(1,deadline-time.time())); result['control_frames'].append(frame)
  if frame.get('type')=='ready': url=frame['url'].rstrip('/'); break
  if frame.get('type')=='fatal': raise RuntimeError('desktop host fatal '+frame.get('message',''))
 if not url: raise TimeoutError('host not ready')
 return {'pid':pid,'parent':parent,'file':fileobj,'url':url,'cookie':'dsh-desktop-session='+secret,'launched_at':launched,'ready_at':utc()}

def stop_host(host):
 if not host: return
 try: host['parent'].sendall(b'{"type":"shutdown"}\n')
 except Exception: pass
 deadline=time.time()+8
 while time.time()<deadline:
  done,_=os.waitpid(host['pid'],os.WNOHANG)
  if done==host['pid']: break
  time.sleep(.1)
 else:
  try: os.kill(host['pid'],signal.SIGKILL)
  except Exception: pass
  try: os.waitpid(host['pid'],0)
  except Exception: pass
 try: host['parent'].close()
 except Exception: pass
 # cleanup lane-labelled stray tree only
 for line in subprocess.run(['ps','-axo','pid=,args='],text=True,capture_output=True).stdout.splitlines():
  parts=line.strip().split(None,1)
  if len(parts)==2 and str(TMP) in parts[1]:
   try: os.kill(int(parts[0]),signal.SIGKILL)
   except Exception: pass

def main():
 result={'lane':'bash-jobs-lifecycle-residual','candidate_commit':COMMIT,'started_at':utc(),'status':'error','checks':{},'calls':[],'errors':[]}
 lock_acquired=False; host=None
 try:
  manifest=json.loads(MANIFEST.read_text())
  binary=pathlib.Path(BIN)
  result['binary_verification']={'manifest_built_at':manifest.get('built_at'),'manifest_candidate_commit':manifest.get('candidate_commit'),'candidate_match':manifest.get('candidate_commit')==COMMIT,'path':BIN,'sha256':sha(binary),'expected_sha256':manifest['files']['dsh']['sha256'],'size':binary.stat().st_size,'expected_size':manifest['files']['dsh']['size'],'mtime':datetime.fromtimestamp(binary.stat().st_mtime,timezone.utc).isoformat().replace('+00:00','Z'),'verified_at':utc()}
  result['binary_verification']['sha256_match']=result['binary_verification']['sha256']==result['binary_verification']['expected_sha256']
  result['binary_verification']['size_match']=result['binary_verification']['size']==result['binary_verification']['expected_size']
  lock_acquired,lock_at=acquire_lock(); result['lock']={'acquired':lock_acquired,'acquired_at':lock_at,'path':str(LOCK)}
  if not lock_acquired:
   result['status']='blocked'; result['errors'].append({'error':'runtime lock timeout'}); return 20
  host=start_host(result); result['launch']={k:host[k] for k in ['pid','launched_at','ready_at','url']}
  sid='bjobs-'+str(int(time.time()))
  for endpoint,args in [
   ('session/create',{'request':{'sessionId':sid,'cwd':str(TMP/'work')}}),
   ('session/prompt',{'request':{'requestId':'bjobs-rid','sessionId':sid,'mode':'queue','content':[{'type':'text','text':'Inspect the available bash and background job tools. Do not run anything yet.'}],'clientTimeZone':'UTC'}}),
  ]:
   out=unary(host,endpoint,args,timeout=25); result['calls'].append(out['entry'])
   if endpoint=='session/create': result['checks']['session_create']=out['value']
   else: result['checks']['session_prompt']=out['value']
  page=None
  deadline=time.time()+25
  while time.time()<deadline:
   out=unary(host,'session/events',{'request':{'address':{'kind':'session','sessionId':sid},'maxMessages':200}},timeout=10)
   result['calls'].append(out['entry']); page=out['value']
   if page and 'request/header' in json.dumps(page): break
   time.sleep(.5)
  result['checks']['events_page']=page
  events=[]
  # tolerate several oracle wire envelopes
  def walk(x):
   if isinstance(x,dict):
    if x.get('type')=='request/header' or x.get('kind')=='request/header' or x.get('type')=='event' and (x.get('event') or {}).get('type')=='request/header': events.append(x)
    for v in x.values(): walk(v)
   elif isinstance(x,list):
    for v in x: walk(v)
  walk(page)
  headers=[]
  for event in events:
   data=event.get('data') or event.get('event',{}).get('data') or event.get('value',{}).get('event',{}).get('data') or {}
   header=data.get('header') or data
   if isinstance(header,dict) and 'tools' in header: headers.append(header)
  if headers:
   header=headers[-1]; tools=header.get('tools') or []
   result['checks']['request_header']={'tool_count':len(tools),'tool_names':sorted([t.get('name') for t in tools if isinstance(t,dict)]),'header':header}
   bash=next((t for t in tools if isinstance(t,dict) and t.get('name')=='bash'),None)
   result['checks']['bash_tool_schema']=bash
   result['checks']['schema_observation']={
    'has_job_output':any(isinstance(t,dict) and t.get('name')=='job_output' for t in tools),
    'has_job_list':any(isinstance(t,dict) and t.get('name')=='job_list' for t in tools),
    'has_job_kill':any(isinstance(t,dict) and t.get('name')=='job_kill' for t in tools),
    'bash_has_run_in_background':bool(bash and 'run_in_background' in json.dumps(bash.get('parameters') or {})),
    'bash_has_workdir':bool(bash and 'workdir' in json.dumps(bash.get('parameters') or {})),
    'bash_output_schema':bash and (bash.get('outputSchema') or bash.get('output_schema') or bash.get('output')),
   }
  else: result['checks']['request_header']={'error':'no request/header found','events_seen':len(events)}
  result['status']='completed'
 except Exception as e:
  result['errors'].append({'time':utc(),'error':repr(e),'traceback':traceback.format_exc()})
 finally:
  stop_host(host)
  try:
   stderr=TMP/'desktop-host.stderr'
   if stderr.exists() and stderr.stat().st_size<2_000_000: shutil.copyfile(stderr,ART/'logs/runtime-desktop-host.stderr.log')
  except Exception: pass
  shutil.rmtree(TMP,ignore_errors=True)
  result['runtime_state_removed']=not TMP.exists(); result['finished_at']=utc()
  (ART/'runtime-result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
  if lock_acquired:
   result['lock']['released_at']=utc(); (ART/'runtime-result.json').write_text(json.dumps(result,indent=2,sort_keys=True))
   release_lock()
 return 0 if result.get('status')=='completed' else 1
if __name__=='__main__': sys.exit(main())
