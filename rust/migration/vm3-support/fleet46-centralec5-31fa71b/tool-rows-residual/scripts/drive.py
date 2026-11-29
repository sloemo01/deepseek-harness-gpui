#!/usr/bin/env python3
"""Small timestamped GUI action/capture helper; only invoked while runtime_controller owns the lane lock."""
import hashlib, json, pathlib, subprocess, sys, time
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/tool-rows-residual')
TMP=pathlib.Path('/tmp/dsh46-tool-rows-runtime')
ACTIONS=ART/'logs/runtime-actions.jsonl'
GUI=ART/'scripts/macgui.py'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def log(action,**kw):
    ACTIONS.parent.mkdir(parents=True,exist_ok=True)
    with ACTIONS.open('a') as f: f.write(json.dumps({'utc':utc(),'action':action,**kw},sort_keys=True)+'\n')
def run(cmd,**kw): return subprocess.run(cmd,text=True,capture_output=True,**kw)
def pid():
    return str(json.loads((TMP/'controller-state.json').read_text())['pid'])
def gui(*args):
    r=run(['python3',str(GUI),*map(str,args)])
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def metrics():
    raw=gui('metrics',pid()).strip().strip('()')
    vals=tuple(int(float(v.strip().strip('()'))) for v in raw.split(','))
    log('window_metrics',x=vals[0],y=vals[1],w=vals[2],h=vals[3])
    return vals
def shot(name):
    p=ART/'screenshots'/name; p.parent.mkdir(parents=True,exist_ok=True)
    wid=''
    found=run(['swift',str(ART/'scripts/find-window.swift'),pid()],timeout=10)
    if found.returncode==0 and found.stdout.strip(): wid=found.stdout.split('|')[0].strip()
    if wid: subprocess.run(['/usr/sbin/screencapture','-x','-o','-l'+wid,str(p)],check=True)
    else: subprocess.run(['/usr/sbin/screencapture','-x',str(p)],check=True)
    data=p.read_bytes(); log('screenshot',file='screenshots/'+name,sha256=hashlib.sha256(data).hexdigest(),bytes=len(data),window_id=wid,captured_at=utc())
def click(x,y,name):
    log('click',name=name,x=round(float(x),1),y=round(float(y),1)); gui('click',x,y); time.sleep(.65)
def key(code,*mods):
    log('key',code=int(code),mods=list(mods)); gui('key',code,*mods); time.sleep(.35)
def finish():
    (TMP/'finish-request').write_text(utc()+'\n'); log('finish_requested')
def main():
    cmd=sys.argv[1]
    if cmd=='metrics': print(metrics())
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='click': click(sys.argv[2],sys.argv[3],sys.argv[4] if len(sys.argv)>4 else 'unnamed')
    elif cmd=='clickrel':
        x,y,w,h=metrics(); fx=float(sys.argv[2]); fy=float(sys.argv[3]); click(x+w*fx,y+h*fy,sys.argv[4] if len(sys.argv)>4 else 'relative')
    elif cmd=='key': key(sys.argv[2],*sys.argv[3:])
    elif cmd=='finish': finish()
    elif cmd=='note': log('note',text=' '.join(sys.argv[2:]))
    else: raise SystemExit('unknown command '+cmd)
if __name__=='__main__': main()
