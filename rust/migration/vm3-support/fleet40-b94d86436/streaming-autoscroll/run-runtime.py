#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time, hashlib, datetime, signal
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/streaming-autoscroll')
TMP=pathlib.Path('/tmp/dsh40-streaming-autoscroll')
GUI=ART/'macgui.py'
LOCK=pathlib.Path('/tmp/dsh40-ui-lock')
ACTIONS=ART/'runtime-actions.jsonl'
PROMPT1='STREAMING_AUTOSCROLL_FIRST produce the numbered fixture response. Do not use tools.'
PROMPT2='STREAMING_AUTOSCROLL_SECOND continue the numbered fixture response. Do not use tools.'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def log(action,**kw):
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def gui(*args):
    r=subprocess.run(['python3',str(GUI),*map(str,args)],text=True,capture_output=True,timeout=20)
    if r.returncode: raise RuntimeError(f'gui {args}: {r.stderr.strip()}')
    return r.stdout.strip()
def metrics(pid):
    raw=gui('metrics',pid).strip().strip('(){}')
    return tuple(int(float(x.strip())) for x in raw.split(','))
def rel(pid,rx,ry):
    x,y,w,h=metrics(pid); return round(x+w*rx),round(y+h*ry)
def shot(pid,name):
    x,y,w,h=metrics(pid)
    raw=ART/(name+'.png')
    # Capture only this lane's window. Screen-region captures are invalid while parallel
    # lanes leave overlapping windows behind.
    out=subprocess.run(['swift',str(ART/'find-window.swift'),str(pid)],text=True,capture_output=True)
    wid=(out.stdout.split('|') or [''])[0].strip()
    if wid:
        subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(raw)],check=True)
    else:
        gui('shotregion',raw,x+w*.18,y+h*.04,w*.78,h*.88)
    data=raw.read_bytes() if raw.exists() else b''
    log('screenshot',file=name+'.png',sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window=[x,y,w,h],window_id=wid)
def type_prompt(text,label):
    log('type',label=label,text=text); gui('type',text); time.sleep(.15); gui('key',36); log('submit_enter',label=label)
def wheel(pid,delta,count,label):
    x,y=rel(pid,.58,.48); log('wheel',label=label,x=x,y=y,delta=delta,count=count); gui('wheel',x,y,delta,count)
def mock_completes():
    p=ART/'mock-server.log'
    if not p.exists(): return 0
    return sum(1 for line in p.read_text().splitlines() if 'request complete' in line)
def wait_complete(n,timeout=75):
    end=time.time()+timeout
    while time.time()<end:
        if mock_completes()>=n: return True
        time.sleep(.5)
    return False

def main():
    owner=(LOCK/'owner').read_text() if (LOCK/'owner').exists() else ''
    if 'streaming-autoscroll' not in owner:
        print('lock not owned by streaming-autoscroll; owner='+owner); return 3
    log('runtime_start')
    reuse=os.environ.get('REUSE_GPUI_PID','').strip()
    if reuse and subprocess.run(['kill','-0',reuse],capture_output=True).returncode==0:
        pid=int(reuse); log('reuse_launched',pid=pid)
    else:
        subprocess.run([str(ART/'launch-validated.sh')],check=True)
        pid=int((ART/'gpui.pid').read_text().strip())
        log('launched',pid=pid)
    # wait for backend ready; symlinked immutable payload cache avoids another payload copy
    end=time.time()+90; ready=False
    while time.time()<end:
        try: txt=(ART/'gpui-stderr.log').read_text(errors='replace')
        except FileNotFoundError: txt=''
        if 'backend Ready' in txt: ready=True; break
        if not pathlib.Path(f'/proc/{pid}').exists() and subprocess.run(['kill','-0',str(pid)],capture_output=True).returncode: break
        time.sleep(1)
    log('backend_ready_wait',ready=ready)
    time.sleep(2)
    try: gui('activate',pid)
    except Exception as e: log('activate_error',error=str(e))
    time.sleep(.7)
    shot(pid,'01-initial')
    # First launch presents the Preview Notice with title focus. Enter is the oracle shell's
    # keyboard path to its default continue action; then explicitly focus the composer.
    gui('key',48); time.sleep(.2); gui('key',36); log('dismiss_preview_tab_enter'); time.sleep(1.2); shot(pid,'01b-after-preview-dismiss')
    x,y=rel(pid,.55,.42); log('click',label='composer-focus',x=x,y=y); gui('click',x,y); time.sleep(.25)
    type_prompt(PROMPT1,'first')
    time.sleep(2.5); shot(pid,'02-first-early-reasoning')
    # positive native delta decreases scrollTop in GPUI list.rs, i.e. reader moves upward/away
    wheel(pid,120,8,'scroll-away-during-reasoning')
    time.sleep(.7); shot(pid,'03-after-scroll-away')
    time.sleep(8); shot(pid,'04-after-reasoning-text-transition')
    time.sleep(8); shot(pid,'05-continued-stream-after-release')
    wheel(pid,-160,14,'manual-return-down')
    time.sleep(.8); shot(pid,'06-after-manual-return')
    done1=wait_complete(1,80); log('first_complete_wait',complete=done1)
    shot(pid,'07-first-complete')
    type_prompt(PROMPT2,'second')
    time.sleep(4); shot(pid,'08-second-streaming')
    done2=wait_complete(2,80); log('second_complete_wait',complete=done2)
    shot(pid,'09-second-complete')
    log('runtime_done')
    return 0
if __name__=='__main__': sys.exit(main())
