#!/usr/bin/env python3
"""Minimal macOS GUI helpers for fleet60 runtime evidence.

Adds CGEventPostToPid keyboard delivery and NSRunningApplication activation attempts
because fleet58 foreground-only synthetic keyboard delivery was inconclusive.
"""
import ctypes, json, pathlib, subprocess, sys, time

CG = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
CF = ctypes.CDLL('/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation')
OBJC = ctypes.CDLL('/usr/lib/libobjc.dylib')

class CGPoint(ctypes.Structure):
    _fields_ = [('x', ctypes.c_double), ('y', ctypes.c_double)]

CG.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
CG.CGEventCreateMouseEvent.restype = ctypes.c_void_p
CG.CGEventPost.argtypes = [ctypes.c_int, ctypes.c_void_p]
CG.CGEventPostToPid.argtypes = [ctypes.c_int, ctypes.c_void_p]
CG.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
CG.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
CG.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
CF.CFRelease.argtypes = [ctypes.c_void_p]
OBJC.objc_getClass.argtypes = [ctypes.c_char_p]
OBJC.objc_getClass.restype = ctypes.c_void_p
OBJC.sel_registerName.argtypes = [ctypes.c_char_p]
OBJC.sel_registerName.restype = ctypes.c_void_p
OBJC.objc_msgSend.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
OBJC.objc_msgSend.restype = ctypes.c_void_p


def release(ev):
    CF.CFRelease(ev)


def key_event(keycode, down, command=False):
    ev = CG.CGEventCreateKeyboardEvent(None, int(keycode), bool(down))
    if not ev:
        raise RuntimeError('CGEventCreateKeyboardEvent failed')
    if command:
        CG.CGEventSetFlags(ev, 0x100000)
    return ev


def post_key_pid(pid, keycode, command=False):
    if command:
        ev = key_event(55, True)
        CG.CGEventPostToPid(int(pid), ev); release(ev)
        time.sleep(.025)
    for down in (True, False):
        ev = key_event(keycode, down, command)
        CG.CGEventPostToPid(int(pid), ev); release(ev)
        time.sleep(.012)
    if command:
        ev = key_event(55, False)
        CG.CGEventPostToPid(int(pid), ev); release(ev)


ASCII_KEYCODES = {
    'a': 0, 'b': 11, 'c': 8, 'd': 2, 'e': 14, 'f': 3, 'g': 5, 'h': 4,
    'i': 34, 'j': 38, 'k': 40, 'l': 37, 'm': 46, 'n': 45, 'o': 31, 'p': 35,
    'q': 12, 'r': 15, 's': 1, 't': 17, 'u': 32, 'v': 9, 'w': 13, 'x': 7,
    'y': 16, 'z': 6, ' ': 49,
    '0': 29, '1': 18, '2': 19, '3': 20, '4': 21, '5': 23, '6': 22, '7': 26, '8': 28, '9': 25,
}


def type_pid(pid, text):
    for ch in text.lower():
        code = ASCII_KEYCODES.get(ch)
        if code is None:
            raise RuntimeError(f'no keycode for {ch!r}')
        post_key_pid(pid, code)


def burst_freeze_pid(pid):
    post_key_pid(pid, 36)
    for code in (2, 15, 34, 3, 17):
        post_key_pid(pid, code)


def osa(script):
    r = subprocess.run(['osascript', '-e', script], text=True, capture_output=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()


def activate_ns(pid):
    cls = OBJC.objc_getClass(b'NSRunningApplication')
    sel = OBJC.sel_registerName(b'runningApplicationWithProcessIdentifier:')
    app = OBJC.objc_msgSend(cls, sel, ctypes.c_int(int(pid)))
    if not app:
        return 'no-running-application'
    act = OBJC.sel_registerName(b'activateWithOptions:')
    result = OBJC.objc_msgSend(app, act, ctypes.c_ulonglong(3))
    return f'activateWithOptions result={result}'


def activate(pid):
    errors = []
    try:
        errors.append('ns:' + activate_ns(pid))
    except Exception as e:
        errors.append('ns-error:' + str(e))
    try:
        osa('tell application "System Events" to set frontmost of (first process whose unix id is ' + str(pid) + ') to true')
        errors.append('applescript:ok')
    except Exception as e:
        errors.append('applescript-error:' + str(e))
    return ';'.join(errors)


def post_mouse(kind, x, y):
    ev = CG.CGEventCreateMouseEvent(None, kind, CGPoint(float(x), float(y)), 0)
    if not ev:
        raise RuntimeError('CGEventCreateMouseEvent failed')
    CG.CGEventPost(0, ev)
    release(ev)


def click(x, y):
    post_mouse(5, x, y); time.sleep(.03)
    post_mouse(1, x, y); time.sleep(.06)
    post_mouse(2, x, y)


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
    path = pathlib.Path(path); path.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(['/usr/sbin/screencapture', '-x', str(path)], check=True)


def main():
    cmd = sys.argv[1]
    if cmd == 'click': click(float(sys.argv[2]), float(sys.argv[3]))
    elif cmd == 'activate': print(activate(int(sys.argv[2])))
    elif cmd == 'metrics': print(metrics(int(sys.argv[2])))
    elif cmd == 'shot': shot(sys.argv[2])
    elif cmd == 'key-pid': post_key_pid(int(sys.argv[2]), int(sys.argv[3]))
    elif cmd == 'cmdkey-pid': post_key_pid(int(sys.argv[2]), int(sys.argv[3]), True)
    elif cmd == 'type-pid': type_pid(int(sys.argv[2]), sys.argv[3])
    elif cmd == 'burst-freeze-pid': burst_freeze_pid(int(sys.argv[2]))
    else: raise SystemExit(f'unknown command {cmd}')


if __name__ == '__main__':
    main()
