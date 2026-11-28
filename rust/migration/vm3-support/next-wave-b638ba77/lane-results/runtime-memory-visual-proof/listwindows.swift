import CoreGraphics
import Foundation
let pid = CommandLine.arguments.count > 1 ? Int(CommandLine.arguments[1])! : 0
let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
guard let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] else { exit(1) }
for w in list {
  if (w[kCGWindowOwnerPID as String] as? Int) == pid {
    var out: [String: Any] = [:]
    for key in [kCGWindowNumber as String, kCGWindowOwnerPID as String, kCGWindowOwnerName as String, kCGWindowName as String, kCGWindowBounds as String, kCGWindowLayer as String] {
      out[key] = w[key]
    }
    if let data = try? JSONSerialization.data(withJSONObject: out), let text = String(data: data, encoding: .utf8) { print(text) }
  }
}
