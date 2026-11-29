#!/usr/bin/env python3
import ctypes, sys, time
x=float(sys.argv[1]); y=float(sys.argv[2])
cg=ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_=[('x',ctypes.c_double),('y',ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype=ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes=[ctypes.c_void_p,ctypes.c_uint32,CGPoint,ctypes.c_uint32]
cg.CGEventPost.argtypes=[ctypes.c_uint32,ctypes.c_void_p]
# kCGMouseEventMouseMoved=5, kCGHIDEventTap=0, mouse button left=0
pt=CGPoint(x,y)
ev=cg.CGEventCreateMouseEvent(None,5,pt,0)
if not ev: raise SystemExit('CGEventCreateMouseEvent failed')
cg.CGEventPost(0,ev)
print(f'moved_to={x},{y}')
