import CoreGraphics
import Foundation
let wanted = CommandLine.arguments.count > 1 ? Int(CommandLine.arguments[1]) ?? -1 : -1
let opts: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
if let arr = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] {
  for w in arr {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    let pid = w[kCGWindowOwnerPID as String] as? Int ?? 0
    let id = w[kCGWindowNumber as String] as? Int ?? 0
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    if owner == "dsh-gpui" && (wanted < 0 || pid == wanted) {
      print("\(id)|\(pid)|\(owner)|\(b["X"] ?? "")|\(b["Y"] ?? "")|\(b["Width"] ?? "")|\(b["Height"] ?? "")")
    }
  }
}
