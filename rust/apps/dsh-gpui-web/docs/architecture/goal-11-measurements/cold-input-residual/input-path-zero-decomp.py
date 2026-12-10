#!/usr/bin/env python3
"""Direct in-bundle packaged cold input measurement; no executable copy."""
import argparse,json,math,os,shutil,statistics,subprocess,tempfile,time
from pathlib import Path
APP=Path('/Users/devin/g13-app/DSH.app')
BIN=APP/'Contents/MacOS/dsh-native'
MARKS=('process.start','gpui.callback','window.open.start','window.root.start','input.construct.start','input.ready','window.opened','frame.first.presented','focus.ready','shell.live')
REQUIRED=('process.start','frame.first.presented','input.ready','focus.ready')
def read_marks(path):
 out={}
 if path.exists():
  for line in path.read_text().splitlines():
   try:
    row=json.loads(line)
    if row.get('event') and row.get('time') is not None and row['event'] not in out: out[row['event']]=int(row['time'])
   except Exception: pass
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

def launch(binary,trace,env,preflight=False,observe=4):
 launch_ms=time.time_ns()//1_000_000
 p=subprocess.Popen([str(binary),'--launch-trace',str(trace)],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 try:
  deadline=time.monotonic()+(30 if preflight else observe)
  while time.monotonic()<deadline:
   marks=read_marks(trace)
   if preflight and all(k in marks for k in REQUIRED):break
   if not preflight and time.monotonic()>=deadline:break
   if p.poll() is not None:break
   time.sleep(.05)
 finally:
  ds=descendants(p.pid)
  if p.poll() is None:
   p.terminate()
   try:p.wait(timeout=5)
   except subprocess.TimeoutExpired:p.kill();p.wait()
  for x in reversed(ds):stop(x)
 marks=read_marks(trace)
 return {'launch_epoch_ms':launch_ms,'elapsed_ms':{k:v-launch_ms for k,v in marks.items()},'marks':marks}
def pct(xs):
 xs=sorted(x for x in xs if x is not None)
 return {'n':len(xs),'median':statistics.median(xs) if xs else None,'p90':xs[math.ceil(len(xs)*.9)-1] if xs else None,'values':xs}
def main():
 ap=argparse.ArgumentParser();ap.add_argument('--store',type=Path,required=True);ap.add_argument('--jsonl',type=Path,required=True);ap.add_argument('--runs',type=int,default=5);ap.add_argument('--observe-seconds',type=float,default=4);ap.add_argument('--copy-binary',action='store_true');args=ap.parse_args()
 if args.jsonl.exists():raise SystemExit('output exists')
 with tempfile.TemporaryDirectory(dir='/Users/devin/g11p-results',prefix='.direct-input-') as td:
  work=Path(td);env=os.environ.copy();env.update({
   'DSH_DESKTOP_USER_DATA_DIR':str(work/'profile'),'DSH_DESKTOP_INSTANCE_DIR':str(work/'instance'),
   'DSH_HOME':str(work/'home'),'DSH_WEB_STATE_DIR':str(work/'web-backend'),
   'DSH_DESKTOP_HOST':str(APP/'Contents/Resources/dsh'),'DSH_DESKTOP_RUNTIME_DIR':str(APP/'Contents/Resources'),
   'DSH_RUNTIME_DIR':str(APP/'Contents/Resources'),'DSH_NODE_EXECUTABLE':str(APP/'Contents/Resources/runtime/bin/node')})
  env.pop('DSH_NATIVE_OPEN_SESSION',None);env.pop('RUST_LOG',None)
  for d in ('home','web-backend'):shutil.copytree(args.store/d,work/d,symlinks=True,ignore=shutil.ignore_patterns('.credentials.yaml'))
  binary=BIN
  if args.copy_binary:
   binary=work/BIN.name
   if subprocess.run(['/bin/cp','-c',str(BIN),str(binary)],stderr=subprocess.DEVNULL).returncode:shutil.copy2(BIN,binary)
   os.utime(binary)
  pre=launch(binary,work/'preflight.jsonl',env,preflight=True)
  rows=[]
  with args.jsonl.open('x') as f:
   for i in range(1,args.runs+1):
    subprocess.run(['sudo','-n','/usr/sbin/purge'],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    row=launch(binary,work/f'cold-{i}.jsonl',env,observe=args.observe_seconds);row.update(kind='sample',run=i,mode='cold',binary=str(BIN));rows.append(row);print(json.dumps(row),file=f,flush=True)
   summary={'kind':'summary','marks':{m:pct([r['elapsed_ms'].get(m) for r in rows]) for m in MARKS}}
   print(json.dumps(summary),file=f,flush=True)
   print(json.dumps(summary,indent=2))
if __name__=='__main__':main()
