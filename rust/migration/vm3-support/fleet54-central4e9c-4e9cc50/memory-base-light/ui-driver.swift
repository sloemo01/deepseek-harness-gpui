import CoreGraphics
import Foundation

// Lightweight UI driver for memory validation: hover, click, and type through
// CoreGraphics events. The compiled binary is temporary runtime state and is
// intentionally not copied into the artifact directory.
func postMouseMove(_ x: CGFloat, _ y: CGFloat) {
    if let ev = CGEvent(mouseEventSource: nil, mouseType: .mouseMoved,
                        mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left) {
        ev.post(tap: .cghidEventTap)
    }
}

func click(_ x: CGFloat, _ y: CGFloat) {
    let p = CGPoint(x: x, y: y)
    if let down = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown,
                          mouseCursorPosition: p, mouseButton: .left) {
        down.post(tap: .cghidEventTap)
    }
    usleep(60000)
    if let up = CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp,
                        mouseCursorPosition: p, mouseButton: .left) {
        up.post(tap: .cghidEventTap)
    }
}

func typeString(_ s: String) {
    for ch in s.unicodeScalars {
        if let ev = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true) {
            var scalar = UInt16(ch.value)
            ev.keyboardSetUnicodeString(stringLength: 1, unicodeString: &scalar)
            ev.post(tap: .cghidEventTap)
        }
        if let ev = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false) {
            ev.post(tap: .cghidEventTap)
        }
        usleep(20000)
    }
}

let args = CommandLine.arguments
guard args.count >= 2 else {
    print("usage: ui-driver <mode> [args]")
    exit(2)
}
switch args[1] {
case "hover-grid":
    let x0 = Double(args[2])!, y0 = Double(args[3])!
    let x1 = Double(args[4])!, y1 = Double(args[5])!
    let steps = Int(args[6])!
    let delay = useconds_t(Int(args[7])! * 1000)
    for i in 0...steps {
        for j in 0...steps {
            postMouseMove(CGFloat(x0 + (x1 - x0) * Double(i) / Double(steps)),
                          CGFloat(y0 + (y1 - y0) * Double(j) / Double(steps)))
            usleep(delay)
        }
    }
case "click":
    click(CGFloat(Double(args[2])!), CGFloat(Double(args[3])!))
case "mousemove":
    postMouseMove(CGFloat(Double(args[2])!), CGFloat(Double(args[3])!))
case "type":
    typeString(args[2])
case "key":
    let code = CGKeyCode(UInt16(args[2])!)
    if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true) {
        down.post(tap: .cghidEventTap)
    }
    usleep(40000)
    if let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
        up.post(tap: .cghidEventTap)
    }
default:
    print("unknown mode")
    exit(2)
}
