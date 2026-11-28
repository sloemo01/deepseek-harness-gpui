import CoreGraphics
import Foundation
let args = CommandLine.arguments
guard args.count >= 4, let x = Double(args[2]), let y = Double(args[3]) else { exit(2) }
let point = CGPoint(x: x, y: y)
func post(_ type: CGEventType, _ button: CGMouseButton = .left) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: button)?.post(tap: .cghidEventTap)
}
if args[1] == "move" {
    post(.mouseMoved, .left)
} else if args[1] == "click" {
    post(.mouseMoved, .left)
    usleep(25000)
    post(.leftMouseDown)
    usleep(50000)
    post(.leftMouseUp)
} else { exit(2) }
