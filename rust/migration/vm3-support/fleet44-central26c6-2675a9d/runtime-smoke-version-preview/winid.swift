import CoreGraphics
import Foundation

// Print window id, bounds, and layer for all on-screen windows owned by a pid.
// Usage: swift winid.swift <pid>
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in list {
    if let owner = w[kCGWindowOwnerPID as String] as? Int32, owner == pid {
        let wid = w[kCGWindowNumber as String] as? Int ?? -1
        let bounds = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let layer = w[kCGWindowLayer as String] as? Int ?? -1
        print("\(wid) layer=\(layer) bounds=\(bounds)")
    }
}
