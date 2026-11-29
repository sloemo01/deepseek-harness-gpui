#!/usr/bin/env python3
import json,pathlib,subprocess,time,hashlib,datetime,sys
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/streaming-autoscroll')
GUI=ART/'macgui.py'; ACTIONS=ART/'runtime-actions.jsonl'
P1='STREAMING_AUTOSCROLL_FIRST produce the numbered fixture response. Do not use tools.'
P2='STREAMING_AUTOSCROLL_SECOND continue the numbered fixture response. Do not use tools.'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(a,**kw):
 with ACTIONS.open('a') as f:f.write(json.dumps({'utc':utc(),'action':a,**kw},sort_keys=True)+'\n')
def gui(*a):
 r=subprocess.run(['python3',str(GUI),*map(str,a)],text=True,capture_output=True,timeout=20)
 if r.returncode:raise RuntimeError((a,r.stderr))
 return r.stdout.strip()
def metrics(pid):return tuple(int(float(x.strip())) for x in gui('metrics',pid).strip().strip('(){}').split(','))
def rel(pid,rx,ry):
 x,y,w,h=metrics(pid);return round(x+w*rx),round(y+h*ry)
def shot(pid,n):
 x,y,w,h=metrics(pid);out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True);wid=(out.stdout.split('|')or[''])[0].strip();raw=ART/(n+'.png')
 subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
 data=raw.read_bytes();log('screenshot',file=n+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid)
def submit(pid,text,label):
 x,y=rel(pid,.55,.42);log('click',label='composer-'+label,x=x,y=y);gui('click',x,y);time.sleep(.15)
 log('type',label=label,text=text);gui('type',text);time.sleep(.15);gui('key',36);log('submit_enter',label=label)
def wheel(pid,delta,count,label):
 x,y=rel(pid,.58,.48);log('wheel',label=label,x=x,y=y,delta=delta,count=count);gui('wheel',x,y,delta,count)
def completes():
 p=ART/'mock-server.log';return sum('request complete' in l for l in p.read_text().splitlines()) if p.exists() else 0
def waitcomplete(n,timeout):
 end=time.time()+timeout
 while time.time()<end:
  if completes()>=n:return True
  time.sleep(.5)
 return False
pid=20916
log('continue_seeded_start',pid=pid)
gui('activate',pid);time.sleep(.5);shot(pid,'02-seeded-initial')
submit(pid,P1,'first')
time.sleep(3);shot(pid,'03-first-early-reasoning')
wheel(pid,120,8,'scroll-away-during-reasoning')
time.sleep(.7);shot(pid,'04-after-scroll-away')
time.sleep(7);shot(pid,'05-after-reasoning-text-transition')
time.sleep(7);shot(pid,'06-continued-stream-after-release')
wheel(pid,-160,14,'manual-return-down')
time.sleep(.8);shot(pid,'07-after-manual-return')
ok=waitcomplete(1,60);log('first_complete_wait',complete=ok);shot(pid,'08-first-complete')
submit(pid,P2,'second')
time.sleep(4);shot(pid,'09-second-streaming')
ok=waitcomplete(2,60);log('second_complete_wait',complete=ok);shot(pid,'10-second-complete')
log('runtime_done')
