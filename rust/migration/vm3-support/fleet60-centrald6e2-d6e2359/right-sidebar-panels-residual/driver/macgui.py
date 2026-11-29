#!/usr/bin/env python3
"""Minimal macOS GUI helpers for fleet55 validation; writes no persistent state."""
import ctypes
import json
import pathlib
import subprocess
import sys
import time

CG = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')

class CGPoint(ctypes.Structure):
    _fields_ = [('x', ctypes.c_double), ('y', ctypes.c_double)]

CG.CGEventCreateMouseEvent.restype = ctypes.c_void_p
CG.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
CG.CGEventPost.argtypes = [ctypes.c_int, ctypes.c_void_p]
CG.CFRelease.argtypes = [ctypes.c_void_p]
CG.CGEventCreateScrollWheelEvent.restype = ctypes.c_void_p
CG.CGEventCreateScrollWheelEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_int32]

def osa(script):
    result = subprocess.run(['osascript', '-e', script], text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()

def post_mouse(kind, x, y):
    event = CG.CGEventCreateMouseEvent(None, kind, CGPoint(float(x), float(y)), 0)
    if not event:
        raise RuntimeError('CGEventCreateMouseEvent failed')
    CG.CGEventPost(0, event)
    CG.CFRelease(event)

def move(x, y):
    post_mouse(5, x, y)

def click(x, y):
    move(x, y)
    time.sleep(0.05)
    post_mouse(1, x, y)
    time.sleep(0.05)
    post_mouse(2, x, y)

def key(code, *mods):
    using = ''
    if mods:
        using = ' using {' + ','.join(mods) + '}'
    osa(f'tell application "System Events" to key code {code}{using}')

def type_text(text):
    osa('tell application "System Events" to keystroke ' + json.dumps(text))

def activate(pid):
    osa('tell application "System Events" to set frontmost of (first process whose unix id is ' + str(pid) + ') to true')

def metrics(pid):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return tuple(int(float(v.strip().strip('()'))) for v in osa(script).split(','))

def shot(path):
    pathlib.Path(path).parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(['/usr/sbin/screencapture', '-x', path], check=True)

def scroll(x, y, delta):
    move(x, y)
    event = CG.CGEventCreateScrollWheelEvent(None, 0, 1, int(delta))
    if not event:
        raise RuntimeError('CGEventCreateScrollWheelEvent failed')
    CG.CGEventPost(0, event)
    CG.CFRelease(event)

def main():
    cmd = sys.argv[1]
    if cmd == 'click':
        click(float(sys.argv[2]), float(sys.argv[3]))
    elif cmd == 'move':
        move(float(sys.argv[2]), float(sys.argv[3]))
    elif cmd == 'key':
        key(int(sys.argv[2]), *sys.argv[3:])
    elif cmd == 'type':
        type_text(sys.argv[2])
    elif cmd == 'activate':
        activate(int(sys.argv[2]))
    elif cmd == 'metrics':
        print(metrics(int(sys.argv[2])))
    elif cmd == 'shot':
        shot(sys.argv[2])
    elif cmd == 'scroll':
        scroll(float(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]))
    else:
        raise SystemExit('unknown command ' + cmd)

if __name__ == '__main__':
    main()
