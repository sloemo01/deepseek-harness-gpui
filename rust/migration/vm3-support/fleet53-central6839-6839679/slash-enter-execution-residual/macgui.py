#!/usr/bin/env python3
"""Minimal macOS GUI helpers for fleet53 validation (no persisted runtime state)."""
import ctypes
import json
import pathlib
import subprocess
import sys
import time

CG = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
CF = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")

class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]

CG.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
CG.CGEventCreateMouseEvent.restype = ctypes.c_void_p
CG.CGEventPost.argtypes = [ctypes.c_int, ctypes.c_void_p]
CG.CGEventPostToPid.argtypes = [ctypes.c_int32, ctypes.c_void_p]
CG.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
CG.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
CG.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
CF.CFRelease.argtypes = [ctypes.c_void_p]

def post_keycode(keycode, down=True, pid=None):
    event = CG.CGEventCreateKeyboardEvent(None, int(keycode), bool(down))
    if not event:
        raise RuntimeError("CGEventCreateKeyboardEvent failed")
    if pid is None:
        CG.CGEventPost(0, event)
    else:
        CG.CGEventPostToPid(int(pid), event)
    CF.CFRelease(event)

def key(code, *mods, pid=None):
    flags = 0
    if "command down" in mods: flags |= 0x100000
    if "shift down" in mods: flags |= 0x20000
    if "control down" in mods: flags |= 0x40000
    if "option down" in mods: flags |= 0x80000
    for down in (True, False):
        event = CG.CGEventCreateKeyboardEvent(None, int(code), down)
        if not event: raise RuntimeError("CGEventCreateKeyboardEvent failed")
        CG.CGEventSetFlags(event, flags)
        if pid is None: CG.CGEventPost(0, event)
        else: CG.CGEventPostToPid(int(pid), event)
        CF.CFRelease(event)

KEYCODES = {
    "a": 0, "b": 11, "c": 8, "d": 2, "e": 14, "f": 3, "g": 5, "h": 4,
    "i": 34, "j": 38, "k": 40, "l": 37, "m": 46, "n": 45, "o": 31, "p": 35,
    "q": 12, "r": 15, "s": 1, "t": 17, "u": 32, "v": 9, "w": 13, "x": 7,
    "y": 16, "z": 6, "0": 29, "1": 18, "2": 19, "3": 20, "4": 21, "5": 23,
    "6": 22, "7": 26, "8": 28, "9": 25, " ": 49, "/": 44, "-": 27, "_": 27,
}

def type_keycodes(text, pid=None):
    for ch in text.lower():
        keycode = KEYCODES.get(ch)
        if keycode is None: raise RuntimeError(f"no keycode mapping for {ch!r}")
        post_keycode(keycode, True, pid)
        post_keycode(keycode, False, pid)
        time.sleep(0.018)

def osa(script):
    result = subprocess.run(["osascript", "-e", script], text=True, capture_output=True)
    if result.returncode: raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()

def post_mouse(kind, x, y, pid=None):
    event = CG.CGEventCreateMouseEvent(None, kind, CGPoint(float(x), float(y)), 0)
    if not event: raise RuntimeError("CGEventCreateMouseEvent failed")
    if pid is None: CG.CGEventPost(0, event)
    else: CG.CGEventPostToPid(int(pid), event)
    CF.CFRelease(event)

def click(x, y, pid=None):
    post_mouse(5, x, y, pid)
    time.sleep(0.03)
    post_mouse(1, x, y, pid)
    time.sleep(0.06)
    post_mouse(2, x, y, pid)

def activate(pid):
    osa('tell application "System Events" to set frontmost of '
        f"(first process whose unix id is {pid}) to true")

def metrics(pid):
    script = f'''tell application "System Events"
tell (first process whose unix id is {pid})
if (count of windows) is 0 then return "0,0,0,0"
set p to position of window 1
set s to size of window 1
return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
end tell
end tell'''
    return tuple(int(float(v.strip().strip("()"))) for v in osa(script).split(","))

def shot(path):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["/usr/sbin/screencapture", "-x", str(path)], check=True)

def main():
    cmd = sys.argv[1]
    if cmd == "click":
        click(float(sys.argv[2]), float(sys.argv[3]), int(sys.argv[4]) if len(sys.argv) > 4 else None)
    elif cmd == "key":
        pid = None
        args = list(sys.argv[3:])
        if args and args[-1].startswith("pid="):
            pid = int(args.pop().split("=",1)[1])
        key(int(sys.argv[2]), *args, pid=pid)
    elif cmd == "typekeys":
        type_keycodes(sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else None)
    elif cmd == "activate":
        activate(int(sys.argv[2]))
    elif cmd == "metrics":
        print(metrics(int(sys.argv[2])))
    elif cmd == "shot":
        shot(sys.argv[2])
    else:
        raise SystemExit(f"unknown command {cmd}")

if __name__ == "__main__":
    main()
