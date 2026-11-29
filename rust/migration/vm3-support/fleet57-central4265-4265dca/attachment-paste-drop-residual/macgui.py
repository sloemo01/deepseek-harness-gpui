#!/usr/bin/env python3
import ctypes, subprocess, sys, time, json
CG = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure): _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]
CG.CGEventCreateMouseEvent.restype=ctypes.c_void_p
CG.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
CG.CGEventCreateScrollWheelEvent.restype=ctypes.c_void_p
CG.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
CG.CFRelease.argtypes=[ctypes.c_void_p]
def post_mouse(kind,x,y):
    p=CGPoint(float(x),float(y)); ev=CG.CGEventCreateMouseEvent(None,kind,p,0)
    if not ev: raise RuntimeError('CGEventCreateMouseEvent failed')
    CG.CGEventPost(0,ev); CG.CFRelease(ev)
def move(x,y): post_mouse(5,x,y)
def click(x,y):
    move(x,y); time.sleep(.03); post_mouse(1,x,y); time.sleep(.06); post_mouse(2,x,y)
def drag(x1,y1,x2,y2,steps=32):
    move(x1,y1); time.sleep(.08); post_mouse(1,x1,y1); time.sleep(.18)
    for i in range(1,steps+1):
        x=float(x1)+(float(x2)-float(x1))*i/steps
        y=float(y1)+(float(y2)-float(y1))*i/steps
        post_mouse(6,x,y); time.sleep(.025)
    time.sleep(.12); post_mouse(2,x2,y2)
def wheel(x,y,delta,count=8,delay=.04):
    move(x,y); time.sleep(.08)
    for _ in range(count):
        ev=CG.CGEventCreateScrollWheelEvent(None,0,1,int(delta),0,0)
        if not ev: raise RuntimeError('scroll event failed')
        CG.CGEventPost(0,ev); CG.CFRelease(ev); time.sleep(delay)
def osa(script):
    r=subprocess.run(['osascript','-e',script],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()
def keystroke(text): osa('tell application "System Events" to keystroke '+json.dumps(text))
def key(code,mods=()):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    osa(f'tell application "System Events" to key code {code}{using}')
def activate(pid): osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')
def window_metrics(pid):
    script=f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return tuple(int(float(x)) for x in osa(script).split(','))
def shot(path): subprocess.run(['/usr/sbin/screencapture','-x',path],check=True)
def shot_region(path,x,y,w,h): subprocess.run(['/usr/sbin/screencapture','-x','-R',f'{int(x)},{int(y)},{int(w)},{int(h)}',path],check=True)
def main():
    cmd=sys.argv[1]
    if cmd=='click': click(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='drag': drag(float(sys.argv[2]),float(sys.argv[3]),float(sys.argv[4]),float(sys.argv[5]))
    elif cmd=='move': move(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='wheel': wheel(float(sys.argv[2]),float(sys.argv[3]),int(sys.argv[4]),int(sys.argv[5]) if len(sys.argv)>5 else 8)
    elif cmd=='type': keystroke(sys.argv[2])
    elif cmd=='key': key(int(sys.argv[2]),sys.argv[3:])
    elif cmd=='activate': activate(int(sys.argv[2]))
    elif cmd=='metrics': print(window_metrics(int(sys.argv[2])))
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='shotregion': shot_region(sys.argv[2],*map(float,sys.argv[3:7]))
    else: raise SystemExit('unknown')
if __name__=='__main__': main()
