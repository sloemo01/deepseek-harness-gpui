#!/usr/bin/env python3
import ctypes, subprocess, sys, time, os, json, pathlib

CG = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]

def _event_mouse(kind,x,y):
    p=CGPoint(float(x),float(y))
    ev=CG.CGEventCreateMouseEvent(None,kind,p,0)
    if not ev: raise RuntimeError('CGEventCreateMouseEvent failed')
    CG.CGEventPost(0,ev)
    CG.CFRelease(ev)

CG.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
CG.CGEventCreateMouseEvent.restype=ctypes.c_void_p
CG.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
CG.CFRelease.argtypes=[ctypes.c_void_p]

def _post_mouse(kind,x,y):
    ev=CG.CGEventCreateMouseEvent(None,kind,CGPoint(float(x),float(y)),0)
    if not ev: raise RuntimeError('CGEventCreateMouseEvent failed')
    CG.CGEventPost(0,ev)
    CG.CFRelease(ev)

def move(x,y):
    _post_mouse(5,x,y)

def click(x,y):
    _post_mouse(5,x,y)
    time.sleep(.05)
    _post_mouse(1,x,y)
    time.sleep(.06)
    _post_mouse(2,x,y)

def osa(script):
    r=subprocess.run(['osascript','-e',script],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()

def keystroke(text):
    osa('tell application "System Events" to keystroke '+json.dumps(text))

def key(code,mods=()):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    osa(f'tell application "System Events" to key code {code}{using}')

def keytext(name,mods=()):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    osa(f'tell application "System Events" to keystroke {json.dumps(name)}{using}')

def activate(pid):
    osa(f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true')

def window_metrics(pid):
    script=f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    out=osa(script)
    return tuple(int(float(x)) for x in out.split(','))

def shot(path):
    subprocess.run(['/usr/sbin/screencapture','-x',path],check=True)

def shotregion(path,x,y,w,h):
    subprocess.run(['/usr/sbin/screencapture','-x','-R'+str(int(x))+','+str(int(y))+','+str(int(w))+','+str(int(h)),path],check=True)

def main():
    cmd=sys.argv[1]
    if cmd=='click': click(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='move': move(float(sys.argv[2]),float(sys.argv[3]))
    elif cmd=='type': keystroke(sys.argv[2])
    elif cmd=='key': key(int(sys.argv[2]),sys.argv[3:])
    elif cmd=='keytext': keytext(sys.argv[2],sys.argv[3:])
    elif cmd=='activate': activate(int(sys.argv[2]))
    elif cmd=='metrics': print(window_metrics(int(sys.argv[2])))
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='shotregion': shotregion(sys.argv[2],float(sys.argv[3]),float(sys.argv[4]),float(sys.argv[5]),float(sys.argv[6]))
    else: raise SystemExit('unknown')
if __name__=='__main__': main()
