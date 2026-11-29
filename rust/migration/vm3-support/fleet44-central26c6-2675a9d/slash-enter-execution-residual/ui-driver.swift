import CoreGraphics
import Foundation
func click(_ x: CGFloat, _ y: CGFloat) {
    let p = CGPoint(x:x,y:y)
    CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
    usleep(70000)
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
        usleep(9000)
    }
}
func key(_ code: UInt16) {
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: true)?.post(tap: .cghidEventTap)
    usleep(40000)
    CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: false)?.post(tap: .cghidEventTap)
}
let a = CommandLine.arguments
guard a.count >= 2 else { print("usage"); exit(2) }
switch a[1] {
case "click": click(CGFloat(Double(a[2])!), CGFloat(Double(a[3])!))
case "type": typeString(a[2])
case "key": key(UInt16(a[2])!)
default: print("unknown"); exit(2)
}
