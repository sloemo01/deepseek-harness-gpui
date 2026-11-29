import CoreGraphics
import Foundation
let opts: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
if let arr = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] {
  for w in arr {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    let name = w[kCGWindowName as String] as? String ?? ""
    let pid = w[kCGWindowOwnerPID as String] as? Int ?? 0
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    if owner.lowercased().contains("dsh") || name.lowercased().contains("deepseek") || name.lowercased().contains("dsh") {
      print("\(pid)|\(owner)|\(name)|\(b["X"] ?? "")|\(b["Y"] ?? "")|\(b["Width"] ?? "")|\(b["Height"] ?? "")")
    }
  }
}
