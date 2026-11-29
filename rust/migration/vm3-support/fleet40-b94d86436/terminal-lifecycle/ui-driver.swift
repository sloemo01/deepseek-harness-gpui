import CoreGraphics
import Foundation

// UI driver for hover/navigation soak: moves the mouse through a series of
// points (hover), optionally clicks, optionally types keys.
// Usage: swift ui-driver.swift <mode> [args]
//   mode "hover-grid": hover over a grid covering the screen area of the front window
//   mode "click": click x y
//   mode "mousemove": move x y
//   mode "type": type a string
//   mode "key": press a keycode (decimal)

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
let mode = args[1]
switch mode {
case "hover-grid":
    // args: x0 y0 x1 y1 steps delay_ms — sweep a grid of hover points
    let x0 = Double(args[2])!, y0 = Double(args[3])!
    let x1 = Double(args[4])!, y1 = Double(args[5])!
    let steps = Int(args[6])!
    let delay = useconds_t(Int(args[7])! * 1000)
    for i in 0...steps {
        for j in 0...steps {
            let x = x0 + (x1 - x0) * Double(i) / Double(steps)
            let y = y0 + (y1 - y0) * Double(j) / Double(steps)
            postMouseMove(CGFloat(x), CGFloat(y))
            usleep(delay)
        }
    }
    print("hover-grid done")
case "click":
    click(CGFloat(Double(args[2])!), CGFloat(Double(args[3])!))
    print("click done")
case "mousemove":
    postMouseMove(CGFloat(Double(args[2])!), CGFloat(Double(args[3])!))
    print("move done")
case "type":
    typeString(args[2])
    print("type done")
case "key":
    let code = CGKeyCode(UInt16(args[2])!)
    if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true) {
        down.post(tap: .cghidEventTap)
    }
    usleep(40000)
    if let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
        up.post(tap: .cghidEventTap)
    }
    print("key done")
case "ctrlkey":
    let code = CGKeyCode(UInt16(args[2])!)
    if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true) {
        down.flags = .maskControl
        down.post(tap: .cghidEventTap)
    }
    usleep(50000)
    if let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
        up.flags = .maskControl
        up.post(tap: .cghidEventTap)
    }
    print("ctrlkey done")
case "cmdkey":
    let code = CGKeyCode(UInt16(args[2])!)
    if let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true) {
        down.flags = .maskCommand
        down.post(tap: .cghidEventTap)
    }
    usleep(50000)
    if let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) {
        up.flags = .maskCommand
        up.post(tap: .cghidEventTap)
    }
    print("cmdkey done")
default:
    print("unknown mode")
    exit(2)
}
