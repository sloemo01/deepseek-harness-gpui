import CoreGraphics
import Foundation
let args = CommandLine.arguments
guard args.count >= 4, let x = Double(args[2]), let y = Double(args[3]) else { exit(2) }
let point = CGPoint(x: x, y: y)
let source = CGEventSource(stateID: .hidSystemState)
func post(_ type: CGEventType, _ button: CGMouseButton = .left) {
    guard let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: button) else { exit(3) }
    event.post(tap: .cghidEventTap)
}
if args[1] == "move" {
    post(.mouseMoved, .left)
} else if args[1] == "click" {
    post(.mouseMoved, .left)
    usleep(80000)
    post(.leftMouseDown)
    usleep(80000)
    post(.leftMouseUp)
} else if args[1] == "down" {
    post(.leftMouseDown)
} else if args[1] == "up" {
    post(.leftMouseUp)
} else { exit(2) }
