// Synthetic input for the native walk, posted as CGEvents in screen points.
// The target app must be active: background clicks can be dropped.
//
//   native-click click <x> <y>     left mouse down/up at a screen point
//   native-click move <x> <y>      hover
//   native-click scroll <x> <y> <dy>  wheel at a screen point, dy in lines
//   native-click type <text>       unicode text input
//   native-click key <name>        enter | escape | tab | delete
import CoreGraphics
import Foundation

func eventTap() -> CGEventTapLocation { .cghidEventTap }

func post(_ event: CGEvent?) {
    guard let event else { return }
    event.post(tap: eventTap())
    usleep(30_000)
}

func click(_ x: Double, _ y: Double) {
    let point = CGPoint(x: x, y: y)
    post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: point, mouseButton: .left))
    usleep(50_000)
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: point, mouseButton: .left))
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: point, mouseButton: .left))
}

func move(_ x: Double, _ y: Double) {
    post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left))
}

func drag(_ x1: Double, _ y1: Double, _ x2: Double, _ y2: Double) {
    let start = CGPoint(x: x1, y: y1)
    post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: start, mouseButton: .left))
    usleep(50_000)
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: start, mouseButton: .left))
    usleep(50_000)
    let steps = 12
    for i in 1...steps {
        let x = x1 + (x2 - x1) * Double(i) / Double(steps)
        let y = y1 + (y2 - y1) * Double(i) / Double(steps)
        post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left))
    }
    usleep(50_000)
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: CGPoint(x: x2, y: y2), mouseButton: .left))
}

func scroll(_ x: Double, _ y: Double, _ dy: Int) {
    move(x, y)
    post(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: Int32(dy), wheel2: 0, wheel3: 0))
}

func typeText(_ text: String) {
    for scalar in text {
        let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true)
        let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false)
        var units = Array(String(scalar).utf16)
        down?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: &units)
        up?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: &units)
        post(down)
        post(up)
    }
}

func key(_ name: String) {
    let codes: [String: CGKeyCode] = [
        "enter": 36, "escape": 53, "tab": 48, "delete": 51, "space": 49,
    ]
    guard let code = codes[name.lowercased()] else {
        FileHandle.standardError.write("unknown key \(name)\n".data(using: .utf8)!)
        exit(2)
    }
    post(CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true))
    post(CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false))
}

let args = CommandLine.arguments
guard args.count >= 2 else {
    FileHandle.standardError.write("usage: native-click click|move|scroll|type|key ...\n".data(using: .utf8)!)
    exit(2)
}
switch args[1] {
case "click" where args.count == 4:
    click(Double(args[2])!, Double(args[3])!)
case "move" where args.count == 4:
    move(Double(args[2])!, Double(args[3])!)
case "drag" where args.count == 6:
    drag(Double(args[2])!, Double(args[3])!, Double(args[4])!, Double(args[5])!)
case "scroll" where args.count == 5:
    scroll(Double(args[2])!, Double(args[3])!, Int(args[4])!)
case "type" where args.count == 3:
    typeText(args[2])
case "key" where args.count == 3:
    key(args[2])
default:
    FileHandle.standardError.write("usage: native-click click|move|scroll|type|key ...\n".data(using: .utf8)!)
    exit(2)
}
