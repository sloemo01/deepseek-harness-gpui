#!/usr/bin/env python3
import subprocess, sys, json, ctypes
CG = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
for fn in ['CGEventCreateScrollWheelEvent','CGEventCreateMouseEvent','CGEventCreate']:
    getattr(CG,fn).restype=ctypes.c_void_p
CG.CGEventCreateScrollWheelEvent.argtypes=[ctypes.c_void_p,ctypes.c_int,ctypes.c_uint32,ctypes.c_int32]
class CGPoint(ctypes.Structure):
    _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]

CG.CGEventSetLocation.argtypes=[ctypes.c_void_p,CGPoint]
CG.CGEventPost.argtypes=[ctypes.c_int,ctypes.c_void_p]
CG.CFRelease.argtypes=[ctypes.c_void_p]
def scroll(x,y,dy):
    ev=CG.CGEventCreateScrollWheelEvent(None,0,1,dy)
    if not ev: raise RuntimeError('scroll event failed')
    p=CGPoint(float(x),float(y))
    CG.CGEventSetLocation(ev,p)
    CG.CGEventPost(0,ev)
    CG.CFRelease(ev)

def osa(script):
    r=subprocess.run(['osascript','-e',script],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()

def key(code,mods=()):
    using=''
    if mods: using=' using {'+','.join(mods)+'}'
    osa(f'tell application "System Events" to key code {code}{using}')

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

def main():
    cmd=sys.argv[1]
    if cmd=='key': key(int(sys.argv[2]),sys.argv[3:])
    elif cmd=='activate': activate(int(sys.argv[2]))
    elif cmd=='metrics': print(window_metrics(int(sys.argv[2])))
    elif cmd=='shot': shot(sys.argv[2])
    elif cmd=='scroll': scroll(float(sys.argv[2]),float(sys.argv[3]),int(sys.argv[4]))
    else: raise SystemExit('unknown')
if __name__=='__main__': main()
