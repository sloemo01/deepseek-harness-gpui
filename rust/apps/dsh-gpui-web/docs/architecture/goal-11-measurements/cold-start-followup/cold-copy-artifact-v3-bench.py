#!/usr/bin/env python3
"""Measure whether replacing dsh-native at the harness's bare copied-binary path changes purge-cold launch cost."""
import json,math,os,shutil,statistics,subprocess,tempfile,time
from pathlib import Path
APP_SOURCE=Path('/Users/devin/loader-acceptance-app/DSH.app')
BIN_SOURCE=APP_SOURCE/'Contents/MacOS/dsh-native'
STORE=Path('/Users/devin/loader-stores/count-0')
MARKS=('process.start','input.ready','frame.first.presented','focus.ready','shell.live')

def read_marks(path):
 out={}
 if path.exists():
  for line in path.read_text(errors='replace').splitlines():
   try:
    row=json.loads(line)
    if row.get('event') in MARKS and row.get('time') is not None and row['event'] not in out:out[row['event']]=int(row['time'])
   except Exception:pass
 return out

def descendants(pid):
 rows=subprocess.run(['/bin/ps','-axo','pid=,ppid='],capture_output=True,text=True,check=True).stdout
 children={}
 for row in rows.splitlines():
  p=row.split()
  if len(p)==2:children.setdefault(int(p[1]),[]).append(int(p[0]))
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

def fresh_copy(dest):
 cand=dest.with_suffix('.new')
 try:cand.unlink()
 except FileNotFoundError:pass
 if subprocess.run(['/bin/cp','-c',str(BIN_SOURCE),str(cand)],stderr=subprocess.DEVNULL).returncode:shutil.copy2(BIN_SOURCE,cand)
 os.utime(cand)
 cand.replace(dest)
 return dest

def launch(binary,trace,env,observe=5):
 start=time.time_ns()//1_000_000
 p=subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 deadline=time.monotonic()+observe
 try:
  while time.monotonic()<deadline:
   if p.poll() is not None:raise RuntimeError(f'exited status {p.returncode}')
   time.sleep(.05)
 finally:
  ds=descendants(p.pid)
  if p.poll() is None:
   p.terminate()
   try:p.wait(timeout=5)
   except subprocess.TimeoutExpired:p.kill();p.wait()
  for x in reversed(ds):stop(x)
 marks=read_marks(trace)
 if 'input.ready' not in marks:raise RuntimeError('missing input.ready')
 return {'launch_epoch_ms':start,'elapsed_ms':{k:v-start for k,v in marks.items()}}

def pct(xs):
 xs=sorted(xs)
 return {'n':len(xs),'median_ms':statistics.median(xs),'p90_ms':xs[math.ceil(len(xs)*.9)-1],'values':xs}

def main():
 out=Path('/Users/devin/cold-copy-artifact-v3-results.jsonl')
 if out.exists():raise SystemExit(f'output exists: {out}')
 with tempfile.TemporaryDirectory(prefix='.copy-artifact-',dir='/Users/devin') as td:
  work=Path(td)
  app=APP_SOURCE
  binary=work/'dsh-native'
  shutil.copy2(BIN_SOURCE,binary)
  env=os.environ.copy()
  env.update({'DSH_DESKTOP_USER_DATA_DIR':str(work/'profile'),'DSH_DESKTOP_INSTANCE_DIR':str(work/'instance'),'DSH_HOME':str(work/'home'),'DSH_WEB_STATE_DIR':str(work/'web-backend'),'DSH_DESKTOP_HOST':str(app/'Contents/Resources/dsh'),'DSH_DESKTOP_RUNTIME_DIR':str(app/'Contents/Resources'),'DSH_RUNTIME_DIR':str(app/'Contents/Resources'),'DSH_NODE_EXECUTABLE':str(app/'Contents/Resources/runtime/bin/node')})
  env.pop('DSH_NATIVE_OPEN_SESSION',None);env.pop('RUST_LOG',None)
  for d in ('home','web-backend'):shutil.copytree(STORE/d,work/d,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))
  fresh_copy(binary)
  launch(binary,work/'preflight.jsonl',env,observe=8)
  rows=[]
  with out.open('x') as f:
   for i in range(1,11):
    for mode in ('same-file','fresh-copy'):
     if mode=='fresh-copy':fresh_copy(binary)
     subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,timeout=60,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
     row=launch(binary,work/f'{mode}-{i}.jsonl',env)
     row.update(kind='sample',mode=mode,run=i)
     rows.append(row);print(json.dumps(row),file=f,flush=True)
   summary={'kind':'summary'}
   for mode in ('same-file','fresh-copy'):
    selected=[r for r in rows if r['mode']==mode]
    summary[mode]={m:pct([r['elapsed_ms'][m] for r in selected if m in r['elapsed_ms']]) for m in MARKS}
   print(json.dumps(summary),file=f,flush=True)
   print(json.dumps(summary,indent=2))
if __name__=='__main__':main()
