#!/usr/bin/env python3
import json, os, pathlib, subprocess, sys, time
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-6ddbbd94/lane-results/runtime-live-acceptance-wave25')
UI=OUT/'ui_control'
PID=int((OUT/'app.pid').read_text().strip())

def run(cmd, **kw): return subprocess.run(cmd, text=True, capture_output=True, **kw)
def osa(script):
    r=run(['osascript','-e',script])
    if r.returncode: raise RuntimeError(r.stderr)
    return r.stdout.strip()
def activate(): osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {PID}) to true')
def click(x,y): subprocess.check_call([str(UI),'click',str(x),str(y)])
def move(x,y): subprocess.check_call([str(UI),'move',str(x),str(y)])
def scroll(x,y,n): subprocess.check_call([str(UI),'scroll',str(x),str(y),str(n)])
def key(code,*mods):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    osa(f'tell application "System Events" to key code {code}{using}')
def type_text(text): osa('tell application "System Events" to keystroke '+json.dumps(text))
def paste_text(text):
    subprocess.run(['pbcopy'],input=text,text=True,check=True)
    key(9,'command down')
def shot(name):
    p=OUT/'screenshots'/name
    subprocess.check_call(['/usr/sbin/screencapture','-x',str(p)])
    print(str(p))
def metrics():
    out=osa(f'''tell application "System Events"
tell (first process whose unix id is {PID})
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell''')
    return tuple(int(float(x.strip())) for x in out.split(','))
def composer_click(): click(700,920)
def submit(text, use_paste=False):
    activate(); time.sleep(.15); composer_click(); time.sleep(.2)
    if use_paste: paste_text(text)
    else: type_text(text)
    time.sleep(.2); key(36)
def measure(name):
    r=run(['python3',str(OUT/'measure_process_tree.py'),'--pid',str(PID),str(OUT/'measurements'/name)])
    print(r.stdout.strip())
if __name__=='__main__':
    cmd=sys.argv[1]
    if cmd=='shot': shot(sys.argv[2])
    elif cmd=='click': click(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='move': move(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='scroll': scroll(float(sys.argv[2]),float(sys.argv[3]),int(sys.argv[4]))
    elif cmd=='key': key(int(sys.argv[2]),*sys.argv[3:])
    elif cmd=='type': type_text(sys.argv[2])
    elif cmd=='paste': paste_text(sys.argv[2])
    elif cmd=='submit': submit(sys.argv[2], '--paste' in sys.argv)
    elif cmd=='activate': activate()
    elif cmd=='metrics': print(metrics())
    elif cmd=='measure': measure(sys.argv[2])
    elif cmd=='composer': composer_click()
    else: raise SystemExit('unknown')
