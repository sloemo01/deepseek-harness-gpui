#!/usr/bin/env python3
import ctypes,hashlib,json,os,pathlib,re,shutil,signal,socket,subprocess,sys,time,urllib.request
from datetime import datetime,timezone
LANE='browser-status-pill-placement'; COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/browser-status-pill-placement')
TARGET=pathlib.Path('/tmp/dshcentralrel-target/release'); LOCK=pathlib.Path('/tmp/dsh60-runtime-lock'); TMP=pathlib.Path('/tmp/dsh60-browser-status-pill-placement')
ACTIONS=ART/'logs/runtime-actions.jsonl'; SUMMARY=ART/'runtime-summary.json'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
 ACTIONS.parent.mkdir(parents=True,exist_ok=True)
 with ACTIONS.open('a') as f:f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def sha(p):
 h=hashlib.sha256(); n=0
 with open(p,'rb') as f:
  for b in iter(lambda:f.read(1048576),b''): h.update(b); n+=len(b)
 return h.hexdigest(),n
def free_port():
 s=socket.socket();s.bind(('127.0.0.1',0));p=s.getsockname()[1];s.close();return p
def acquire(max_seconds=600):
 libc=ctypes.CDLL(None,use_errno=True);end=time.time()+max_seconds;waits=0
 while time.time()<end:
  if libc.mkdir(os.fsencode(str(LOCK)),0o777)==0:
   owner=f'lane={LANE}\npid={os.getpid()}\nacquired_at={utc()}\n';(LOCK/'owner').write_text(owner);(LOCK/'pid').write_text(str(os.getpid()));log('lock_acquired',wait_iterations=waits);return True
  waits+=1;time.sleep(.08)
 log('lock_timeout');return False
def release():
 for n in ('owner','pid'):
  try:(LOCK/n).unlink()
  except FileNotFoundError:pass
 try:LOCK.rmdir()
 except OSError:pass
def killproc(p):
 if not p:return
 if p.poll() is None:
  try:os.killpg(p.pid,signal.SIGTERM)
  except Exception:pass
  time.sleep(.6)
 if p.poll() is None:
  try:os.killpg(p.pid,signal.SIGKILL)
  except Exception:pass
def start_oracle(summary):
 node=shutil.which('node') or '/opt/homebrew/bin/node';port=free_port();h=ART/'oracle-harness'
 out=open(ART/'logs/oracle-vite.stdout.log','wb');err=open(ART/'logs/oracle-vite.stderr.log','wb')
 p=subprocess.Popen([node,'/Users/devin/repos/deepseek-harness/apps/web/node_modules/vite/bin/vite.js','--host','127.0.0.1','--port',str(port)],cwd=str(h),stdout=out,stderr=err,start_new_session=True)
 url=f'http://127.0.0.1:{port}/';ready=False;end=time.time()+12
 while time.time()<end:
  try:
   with urllib.request.urlopen(url,timeout=.5) as r:ready=r.status==200
   if ready:break
  except Exception:pass
  if p.poll() is not None:break
  time.sleep(.15)
 summary['oracle']={'url':url,'pid':p.pid,'ready':ready,'started_at':utc()};log('oracle_start',url=url,ready=ready)
 if ready:
  cp=run([node,str(h/'measure-oracle.mjs'),url,str(ART/'screenshots')],timeout=45)
  (ART/'logs/oracle-measure.stdout.log').write_text(cp.stdout);(ART/'logs/oracle-measure.stderr.log').write_text(cp.stderr)
  summary['oracle'].update(measure_exit=cp.returncode,measured_at=utc())
 killproc(p)
def seed_home():
 shutil.rmtree(TMP,ignore_errors=True)
 for p in [TMP/'home',TMP/'project',TMP/'config'] : p.mkdir(parents=True,exist_ok=True)
 # Enough visible siblings both to exceed the complete-result cap and to make
 # the initial home scan cross the oracle's 300ms slow-scan window on this host.
 for i in range(10000):
  fd=os.open(TMP/'home'/f'fleet60-entry-{i:05d}',os.O_CREAT|os.O_WRONLY,0o644);os.close(fd)
 (TMP/'project/package.json').write_text('{"name":"fleet60-browser-status","private":true}\n')
def start_clone(summary):
 seed_home();node=shutil.which('node') or '/opt/homebrew/bin/node'
 env=os.environ.copy();env.update({'HOME':str(TMP/'home'),'XDG_CONFIG_HOME':str(TMP/'config'),'RUST_LOG':'info'});env.pop('DEEPSEEK_API_KEY',None)
 out=open(ART/'logs/dsh-web.stdout.log','wb');err=open(ART/'logs/dsh-web.stderr.log','wb')
 cmd=[str(TARGET/'dsh'),'web','--no-open']
 p=subprocess.Popen(cmd,cwd='/Users/devin/dsh-central-baea',env=env,stdout=out,stderr=err,start_new_session=True)
 summary['clone']={'cmd':cmd,'pid':p.pid,'launched_at':utc()};log('clone_launch',cmd=cmd,pid=p.pid)
 url=None;end=time.time()+18
 while time.time()<end and p.poll() is None:
  text=''
  for f in [ART/'logs/dsh-web.stdout.log',ART/'logs/dsh-web.stderr.log']:
   if f.exists():text+=f.read_text(errors='replace')+'\n'
  m=re.search(r'https?://(?:127\.0\.0\.1|localhost|0\.0\.0\.0):\d+/\?token=[^\s]+',text)
  if m and 'dsh host ready' in text:url=m.group(0).replace('0.0.0.0','127.0.0.1');break
  time.sleep(.2)
 summary['clone']['discovered_url']=url;summary['clone']['url_discovery_finished_at']=utc();log('clone_url',url=url)
 if url:
  cp=run([node,str(ART/'oracle-harness/measure-clone-web.mjs'),url,str(ART/'screenshots')],timeout=60)
  (ART/'logs/clone-measure.stdout.log').write_text(cp.stdout);(ART/'logs/clone-measure.stderr.log').write_text(cp.stderr)
  summary['clone'].update(measure_exit=cp.returncode,measured_at=utc())
 killproc(p)
def main():
 if ACTIONS.exists():ACTIONS.unlink()
 summary={'lane':LANE,'candidate_commit':COMMIT,'started_at':utc(),'status':'error'};log('start',lane=LANE,commit=COMMIT)
 if not acquire():
  summary.update(status='blocked',blocked_reason='runtime lock timeout',finished_at=utc());SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True));return 75
 try:
  mf=json.loads(pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json').read_text());bins={}
  for name in ['dsh','dsh-gpui']:
   p=TARGET/name;sz,pbytes=sha(p);st=p.stat();exp=mf['files'][name];bins[name]={'path':str(p),'sha256':sz,'sha256_match':sz==exp['sha256'],'size':pbytes,'size_match':pbytes==exp['size'],'mtime_local':datetime.fromtimestamp(st.st_mtime).isoformat(),'expected_mtime':exp['mtime']}
  summary['manifest']={'candidate_commit':mf.get('candidate_commit'),'built_at':mf.get('built_at'),'build_exit':mf.get('build_exit'),'note':mf.get('note'),'candidate_match':mf.get('candidate_commit')==COMMIT};summary['binaries']=bins;log('binary_verification',**bins)
  start_oracle(summary);start_clone(summary);summary['status']='completed'
 except Exception as e:summary['error']=repr(e);log('driver_error',error=repr(e))
 finally:
  shutil.rmtree(TMP,ignore_errors=True);summary['runtime_state_removed']=not TMP.exists();summary['finished_at']=utc();SUMMARY.write_text(json.dumps(summary,indent=2,sort_keys=True));release();log('finish')
 return 0 if summary.get('status')=='completed' else 1
if __name__=='__main__':sys.exit(main())
