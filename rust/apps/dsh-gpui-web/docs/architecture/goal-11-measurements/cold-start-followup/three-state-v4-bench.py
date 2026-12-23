#!/usr/bin/env python3
"""Three-state packaged DSH/Rune input-readiness comparison.

State B is an approximation, not a literal re-login: purge the file cache, then
run a tiny helper that load-links the same direct frameworks as dsh-native. The
target application binary is not executed or copied during that warming step, so
its own file-backed pages remain cold while shared OS frameworks are warm. Rune
launches keep the full 8 second observation window after input appears so later
warm rows reflect a matured daemon/application state. The copy artifact check is
measured separately.
"""
import json,math,os,shutil,socket,statistics,subprocess,tempfile,time
from pathlib import Path

DSH_APP=Path('/Users/devin/loader-acceptance-app/DSH.app')
RUNE_APP=Path('/Users/devin/g11p-opencode/OpenCode (Rune).app')
DSH_STORE=Path('/Users/devin/loader-stores/count-0')
RUNE_ROOT=Path('/Users/devin/g11p-opencode/three-state-home')
ENGINE_CACHE=Path('/Users/devin/g11p-opencode/browser-engine-cache')
OUT=Path('/Users/devin/three-state-v4-results.jsonl')
WARMER=Path('/Users/devin/os-framework-warmer')
DSH_MARKS=('process.start','input.ready','frame.first.presented','focus.ready','shell.live')

def pct(xs):
 xs=sorted(x for x in xs if x is not None)
 return {'n':len(xs),'median_ms':statistics.median(xs) if xs else None,'p90_ms':xs[math.ceil(len(xs)*.9)-1] if xs else None,'values':xs}

def ps_table():
 out=subprocess.run(['/bin/ps','-axo','pid=,ppid=,command='],check=True,capture_output=True,text=True).stdout
 table={}
 for line in out.splitlines():
  p=line.split(None,2)
  if len(p)==3 and p[0].isdigit():table[int(p[0])]={'ppid':int(p[1]),'command':p[2]}
 return table

def descendants(pid,table=None):
 table=table or ps_table();children={}
 for p,row in table.items():children.setdefault(row['ppid'],[]).append(p)
 stack=list(children.get(pid,[]));out=[]
 while stack:
  x=stack.pop();out.append(x);stack.extend(children.get(x,[]))
 return out

def stop(pid):
 try:os.kill(pid,15)
 except ProcessLookupError:return
 deadline=time.monotonic()+2
 while time.monotonic()<deadline:
  try:os.kill(pid,0)
  except ProcessLookupError:return
  time.sleep(.05)
 try:os.kill(pid,9)
 except ProcessLookupError:pass

def purge():
 subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,timeout=60,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

def warm_os_frameworks():
 subprocess.run([str(WARMER)],check=True,timeout=10,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

def read_dsh_marks(path):
 out={}
 if path.exists():
  for line in path.read_text(errors='replace').splitlines():
   try:
    row=json.loads(line)
    if row.get('event') in DSH_MARKS and row.get('time') is not None and row['event'] not in out:out[row['event']]=int(row['time'])
   except Exception:pass
 return out

def dsh_env(app,work):
 env=os.environ.copy()
 res=app/'Contents/Resources'
 env.update({'DSH_DESKTOP_USER_DATA_DIR':str(work/'profile'),'DSH_DESKTOP_INSTANCE_DIR':str(work/'instance'),'DSH_HOME':str(work/'home'),'DSH_WEB_STATE_DIR':str(work/'web-backend'),'DSH_DESKTOP_HOST':str(res/'dsh'),'DSH_DESKTOP_RUNTIME_DIR':str(res),'DSH_RUNTIME_DIR':str(res),'DSH_NODE_EXECUTABLE':str(res/'runtime/bin/node')})
 env.pop('DSH_NATIVE_OPEN_SESSION',None);env.pop('RUST_LOG',None)
 return env

def launch_dsh(app,work,trace,observe=8):
 binary=app/'Contents/MacOS/dsh-native';env=dsh_env(app,work)
 start=time.time_ns()//1_000_000
 p=subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 deadline=time.monotonic()+observe
 try:
  while time.monotonic()<deadline:
   if p.poll() is not None:raise RuntimeError(f'dsh exited status {p.returncode}')
   time.sleep(.05)
 finally:
  table=ps_table();ds=descendants(p.pid,table)
  if p.poll() is None:
   p.terminate()
   try:p.wait(timeout=5)
   except subprocess.TimeoutExpired:p.kill();p.wait()
  for x in reversed(ds):stop(x)
 marks=read_dsh_marks(trace)
 if 'input.ready' not in marks:raise RuntimeError('dsh missing input.ready')
 return {'launch_epoch_ms':start,'input_ms':marks['input.ready']-start,'marks_ms':{k:v-start for k,v in marks.items()}}

def rune_service_pids():
 marker=str(RUNE_ROOT/'Library/Application Support/rune-opencode/cli')
 return [pid for pid,row in ps_table().items() if row['command'].startswith(marker) and 'opencode-cli' in row['command']]

def stop_rune_services():
 for pid in rune_service_pids():stop(pid)

def rpc_tree(sockpath):
 s=socket.socket(socket.AF_UNIX);s.settimeout(1.5);s.connect(sockpath)
 s.sendall(json.dumps({'jsonrpc':'2.0','id':1,'method':'tree','params':{}}).encode()+b'\n')
 data=b''
 try:
  while not data.endswith(b'\n') and len(data)<20_000_000:
   chunk=s.recv(65536)
   if not chunk:break
   data+=chunk
 except socket.timeout:pass
 s.close()
 if not data:raise RuntimeError('empty tree response')
 return json.loads(data)['result']

def prompt_ready(tree):
 for e in tree.get('tree',{}).get('elements',[]):
  if e.get('role')=='textbox' and e.get('key')=='prompt' and e.get('focusable'):return True
 return False

def launch_rune(app,home,sock,observe=8):
 env=os.environ.copy();env.update(HOME=str(home),XDG_STATE_HOME=str(home/'state'),XDG_CONFIG_HOME=str(home/'config'),XDG_DATA_HOME=str(home/'data'))
 binary=app/'Contents/MacOS/opencode-desktop'
 start=time.time_ns()//1_000_000
 p=subprocess.Popen([str(binary),'--inspect-socket',sock],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 input_ms=None;first_tree_ms=None;deadline=time.monotonic()+observe
 try:
  while time.monotonic()<deadline:
   if os.path.exists(sock):
    try:
     tree=rpc_tree(sock);now=time.time_ns()//1_000_000
     if first_tree_ms is None:first_tree_ms=now-start
     if prompt_ready(tree) and input_ms is None:input_ms=now-start
    except Exception:pass
   if p.poll() is not None:raise RuntimeError(f'rune exited status {p.returncode}')
   time.sleep(.05)
  if input_ms is None:
   # Keep the fixed observation window comparable even when input is late.
   while time.monotonic()<deadline:time.sleep(.05)
 finally:
  table=ps_table();ds=descendants(p.pid,table)
  if p.poll() is None:
   p.terminate()
   try:p.wait(timeout=5)
   except subprocess.TimeoutExpired:p.kill();p.wait()
  for pid in reversed(ds):
   if pid not in rune_service_pids():stop(pid)
 try:os.unlink(sock)
 except FileNotFoundError:pass
 if input_ms is None:raise RuntimeError('rune missing input proxy')
 return {'launch_epoch_ms':start,'input_ms':input_ms,'first_tree_ms':first_tree_ms}

def record(out,row,app,state,run):
 row.update(kind='sample',app=app,state=state,run=run)
 print(json.dumps(row),file=out,flush=True)
 return row

def main():
 if OUT.exists():raise SystemExit(f'output exists: {OUT}')
 rows=[]
 with tempfile.TemporaryDirectory(prefix='.three-state-',dir='/Users/devin') as td, OUT.open('x') as out:
  work=Path(td)
  # Prepare DSH fixture and preflight once.
  dsh_work=work/'dsh';dsh_work.mkdir()
  for d in ('home','web-backend'):shutil.copytree(DSH_STORE/d,dsh_work/d,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))
  launch_dsh(DSH_APP,dsh_work,dsh_work/'preflight.jsonl')
  # Prepare Rune isolated home and preflight once.
  shutil.rmtree(RUNE_ROOT,ignore_errors=True);RUNE_ROOT.mkdir(parents=True)
  if ENGINE_CACHE.exists():
   target=RUNE_ROOT/'Library/Application Support/co.anomaly.opencode/browser-engine';target.parent.mkdir(parents=True,exist_ok=True)
   subprocess.run(['/bin/cp','-cR',str(ENGINE_CACHE)+'/.',str(target)+'/'],check=False,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  sock='/tmp/three-state-rune.sock'
  try:os.unlink(sock)
  except FileNotFoundError:pass
  launch_rune(RUNE_APP,RUNE_ROOT,sock)
  stop_rune_services()

  subprocess.run([str(WARMER)],check=True,timeout=10,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

  scenarios=[
   ('purge-cold',True,False,False),
   ('app-cold-service-stopped',True,True,False),
   ('app-cold-service-running',True,True,True),
   ('warm',False,False,True),
  ]
  for state,do_purge,warm_frameworks,rune_service in scenarios:
   # DSH has no persistent service in the shipping topology, so it has no separate
   # service-running row; use the same DSH row for both service interpretations.
   if state=='warm':
    # Prime the original once so warm means an ordinary repeat launch of the same
    # installed app rather than a first launch after the preflight.
    launch_dsh(DSH_APP,dsh_work,dsh_work/'warm-prime.jsonl')
   dsh_states=[state] if not (state=='app-cold-service-running') else []
   for dstate in dsh_states:
    for i in range(1,6):
     if do_purge:purge()
     if warm_frameworks:warm_os_frameworks()
     row=launch_dsh(DSH_APP,dsh_work,dsh_work/f'{dstate}-{i}.jsonl')
     rows.append(record(out,row,'dsh',dstate,i))
   for i in range(1,6):
    if not rune_service:stop_rune_services()
    elif not rune_service_pids():
     launch_rune(RUNE_APP,RUNE_ROOT,sock)
    if do_purge:purge()
    if warm_frameworks:warm_os_frameworks()
    row=launch_rune(RUNE_APP,RUNE_ROOT,sock)
    row['service_running']=bool(rune_service)
    rows.append(record(out,row,'rune',state,i))
  stop_rune_services()
  summary={'kind':'summary'}
  for app in ('dsh','rune'):
   for state in sorted({r['state'] for r in rows if r['app']==app}):
    selected=[r for r in rows if r['app']==app and r['state']==state]
    summary[f'{app}:{state}']={'input_ms':pct([r['input_ms'] for r in selected])}
  print(json.dumps(summary),file=out,flush=True)
  print(json.dumps(summary,indent=2))
if __name__=='__main__':main()
