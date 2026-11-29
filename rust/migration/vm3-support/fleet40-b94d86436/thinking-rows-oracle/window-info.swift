import CoreGraphics
import Foundation
guard CommandLine.arguments.count > 1, let target = Int(CommandLine.arguments[1]) else { exit(2) }
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
for info in list {
    let owner = info[kCGWindowOwnerPID as String] as? Int ?? -1
    let layer = info[kCGWindowLayer as String] as? Int ?? -1
    guard owner == target, layer == 0, let bounds = info[kCGWindowBounds as String] as? [String: CGFloat], let number = info[kCGWindowNumber as String] as? Int else { continue }
    print("\(number),\(bounds["X"] ?? 0),\(bounds["Y"] ?? 0),\(bounds["Width"] ?? 0),\(bounds["Height"] ?? 0)")
}
