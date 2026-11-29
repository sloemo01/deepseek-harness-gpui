#!/usr/bin/env python3
"""Minimal macOS GUI helpers for this validation lane (no persisted runtime state)."""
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


CG.CGEventCreateMouseEvent.argtypes = [
    ctypes.c_void_p,
    ctypes.c_uint32,
    CGPoint,
    ctypes.c_uint32,
]
CG.CGEventCreateMouseEvent.restype = ctypes.c_void_p
CG.CGEventPost.argtypes = [ctypes.c_int, ctypes.c_void_p]
CF.CFRelease.argtypes = [ctypes.c_void_p]

CG.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
CG.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p


def post_keycode(keycode, down=True):
    event = CG.CGEventCreateKeyboardEvent(None, int(keycode), bool(down))
    if not event:
        raise RuntimeError("CGEventCreateKeyboardEvent failed")
    CG.CGEventPost(0, event)
    CF.CFRelease(event)


def burst_enter_then_drift():
    # Queue Enter and printable key events back-to-back at the CoreGraphics layer.
    # Unlike osascript keystrokes, there is no AppleEvent round-trip between them,
    # so the mutation is ordered behind Enter but ahead of the Host IPC admission.
    post_keycode(36, True)
    post_keycode(36, False)
    # d r i f t
    for keycode in (2, 15, 34, 3, 17):
        post_keycode(keycode, True)
        post_keycode(keycode, False)


def osa(script):
    result = subprocess.run(["osascript", "-e", script], text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()


def post_mouse(kind, x, y):
    event = CG.CGEventCreateMouseEvent(None, kind, CGPoint(float(x), float(y)), 0)
    if not event:
        raise RuntimeError("CGEventCreateMouseEvent failed")
    CG.CGEventPost(0, event)
    CF.CFRelease(event)


def click(x, y):
    # kCGEventMouseMoved=5, kCGEventLeftMouseDown=1, kCGEventLeftMouseUp=2.
    post_mouse(5, x, y)
    time.sleep(0.03)
    post_mouse(1, x, y)
    time.sleep(0.06)
    post_mouse(2, x, y)


def key(code, *mods):
    using = ""
    if mods:
        using = " using {" + ",".join(mods) + "}"
    osa(f'tell application "System Events" to key code {code}{using}')


def type_text(text):
    osa('tell application "System Events" to keystroke ' + json.dumps(text))


def activate(pid):
    osa(
        'tell application "System Events" to set frontmost of '
        f"(first process whose unix id is {pid}) to true"
    )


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
        click(float(sys.argv[2]), float(sys.argv[3]))
    elif cmd == "key":
        key(int(sys.argv[2]), *sys.argv[3:])
    elif cmd == "type":
        type_text(sys.argv[2])
    elif cmd == "activate":
        activate(int(sys.argv[2]))
    elif cmd == "burst-freeze":
        burst_enter_then_drift()
    elif cmd == "metrics":
        print(metrics(int(sys.argv[2])))
    elif cmd == "shot":
        shot(sys.argv[2])
    else:
        raise SystemExit(f"unknown command {cmd}")


if __name__ == "__main__":
    main()
