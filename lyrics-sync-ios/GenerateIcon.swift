import AppKit
import CoreGraphics
import Foundation

let fm = FileManager.default
let assets = URL(fileURLWithPath: "App/Assets.xcassets", isDirectory: true)
let iconSet = assets.appendingPathComponent("AppIcon.appiconset", isDirectory: true)
let logo = assets.appendingPathComponent("BrandLogo.imageset/logo.png")
try fm.createDirectory(at: iconSet, withIntermediateDirectories: true)
guard let image = NSImage(contentsOf: logo), let logoCG = image.cgImage(forProposedRect: nil, context: nil, hints: nil),
      let ctx = CGContext(data: nil, width: 1024, height: 1024, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { fatalError("Missing icon input") }
let colors = [CGColor(red: 0.12, green: 0.075, blue: 0.20, alpha: 1), CGColor(red: 0.025, green: 0.025, blue: 0.04, alpha: 1)] as CFArray
let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors, locations: [0,1])!
ctx.drawLinearGradient(gradient, start: CGPoint(x: 0, y: 1024), end: CGPoint(x: 1024, y: 0), options: [])
ctx.setStrokeColor(CGColor(red: 0.70, green: 0.54, blue: 0.98, alpha: 0.13))
ctx.setLineWidth(2)
ctx.strokeEllipse(in: CGRect(x: 92, y: 92, width: 840, height: 840))
ctx.strokeEllipse(in: CGRect(x: 146, y: 146, width: 732, height: 732))
ctx.interpolationQuality = .high
let width: CGFloat = 465
let height = width * CGFloat(logoCG.height) / CGFloat(logoCG.width)
ctx.draw(logoCG, in: CGRect(x: (1024-width)/2, y: 555-height/2, width: width, height: height))
let bars: [CGFloat] = [32, 57, 91, 48, 73, 34, 51]
for (index, h) in bars.enumerated() {
    let x = 512 - CGFloat(bars.count-1)*23 + CGFloat(index)*46
    ctx.setFillColor(CGColor(red: 0.72, green: 0.56, blue: 0.99, alpha: 0.85))
    let rect = CGRect(x: x-8, y: 275-h/2, width: 16, height: h)
    ctx.addPath(CGPath(roundedRect: rect, cornerWidth: 8, cornerHeight: 8, transform: nil))
    ctx.fillPath()
}
let bitmap = NSBitmapImageRep(cgImage: ctx.makeImage()!)
try bitmap.representation(using: .png, properties: [:])!.write(to: iconSet.appendingPathComponent("Icon.png"))
