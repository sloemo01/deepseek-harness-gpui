import CoreGraphics
import Foundation

func move(_ x: CGFloat, _ y: CGFloat) {
    CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x:x,y:y), mouseButton: .left)?.post(tap: .cghidEventTap)
}
func click(_ x: CGFloat, _ y: CGFloat) {
    let p = CGPoint(x:x,y:y)
    CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
    usleep(70000)
    CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
}
func typeString(_ s: String) {
    for ch in s.unicodeScalars {
        var scalar = UInt16(ch.value)
        if let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true) {
            down.keyboardSetUnicodeString(stringLength: 1, unicodeString: &scalar)
            down.post(tap: .cghidEventTap)
        }
        if let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) { up.post(tap: .cghidEventTap) }
        usleep(12000)
    }
}
func key(_ code: UInt16) {
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: true)?.post(tap: .cghidEventTap)
    usleep(40000)
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: false)?.post(tap: .cghidEventTap)
}
func wheel(_ x: CGFloat, _ y: CGFloat, _ delta: Int32, _ count: Int, _ delayMs: useconds_t) {
    move(x,y)
    usleep(100000)
    for _ in 0..<count {
        if let ev = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0) {
            ev.location = CGPoint(x:x,y:y)
            ev.post(tap: .cghidEventTap)
        }
        usleep(delayMs * 1000)
    }
}
let a = CommandLine.arguments
guard a.count >= 2 else { print("usage"); exit(2) }
switch a[1] {
case "click": click(CGFloat(Double(a[2])!), CGFloat(Double(a[3])!))
case "move": move(CGFloat(Double(a[2])!), CGFloat(Double(a[3])!))
case "type": typeString(a[2])
case "key": key(UInt16(a[2])!)
case "wheel": wheel(CGFloat(Double(a[2])!), CGFloat(Double(a[3])!), Int32(a[4])!, Int(a[5])!, useconds_t(a[6])!)
default: print("unknown"); exit(2)
}
