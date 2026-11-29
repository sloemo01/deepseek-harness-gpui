import Foundation
import Vision
import AppKit

guard CommandLine.arguments.count > 1 else { fatalError("usage: ocr.swift image.png") }
let path = CommandLine.arguments[1]
guard let image = NSImage(contentsOfFile: path) else { fatalError("image load failed") }
var rect = NSRect(origin: .zero, size: image.size)
guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else { fatalError("cgimage failed") }
let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = false
let handler = VNImageRequestHandler(cgImage: cg, options: [:])
try handler.perform([request])
let width = Double(cg.width), height = Double(cg.height)
for obs in (request.results ?? []) {
    guard let top = obs.topCandidates(1).first else { continue }
    let b = obs.boundingBox
    let x = Double(b.origin.x) * width
    let y = (1.0 - Double(b.origin.y + b.size.height)) * height
    let w = Double(b.size.width) * width
    let h = Double(b.size.height) * height
    print("\(top.string)\t\(x),\(y),\(w),\(h)")
}
