// Draws app/icon.icns: a cherry blossom with a voice in the middle.
//   swift tools/icon.swift
import AppKit

func color(_ v: Int) -> CGColor { CGColor(srgbRed: CGFloat(v >> 16) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1) }

func icon(_ size: Int) -> Data {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: image)!.cgContext
    context.scaleBy(x: CGFloat(size) / 1024, y: CGFloat(size) / 1024)

    // Apple's grid: the tile fills 824 of 1024.
    context.addPath(CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerWidth: 186, cornerHeight: 186, transform: nil))
    context.setFillColor(color(0x3d1ba8))
    context.fillPath()

    context.translateBy(x: 512, y: 500)
    let petal = CGMutablePath()
    petal.move(to: .zero)
    petal.addCurve(to: CGPoint(x: -58, y: 330), control1: CGPoint(x: -150, y: 90), control2: CGPoint(x: -200, y: 262))
    petal.addLine(to: CGPoint(x: 0, y: 276))
    petal.addLine(to: CGPoint(x: 58, y: 330))
    petal.addCurve(to: .zero, control1: CGPoint(x: 200, y: 262), control2: CGPoint(x: 150, y: 90))
    for i in 0..<5 {
        context.saveGState()
        context.rotate(by: CGFloat(i) * 2 * .pi / 5)
        context.addPath(petal)
        context.setFillColor(color(0xffb8da))
        context.setStrokeColor(color(0x3d1ba8))
        context.setLineWidth(12)
        context.setLineJoin(.round)
        context.drawPath(using: .fillStroke)
        context.restoreGState()
    }
    context.setFillColor(color(0x3d1ba8))
    context.fillEllipse(in: CGRect(x: -168, y: -168, width: 336, height: 336))
    context.setFillColor(color(0xddfb4b))
    for (i, height) in [64, 136, 200, 136, 64].enumerated() {
        let bar = CGRect(x: CGFloat(i - 2) * 52 - 16, y: -CGFloat(height) / 2, width: 32, height: CGFloat(height))
        context.addPath(CGPath(roundedRect: bar, cornerWidth: 16, cornerHeight: 16, transform: nil))
        context.fillPath()
    }
    return image.representation(using: .png, properties: [:])!
}

let folder = FileManager.default.temporaryDirectory.appending(path: "InfoTransfer.iconset")
try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
for (name, size) in [("16x16", 16), ("16x16@2x", 32), ("32x32@2x", 64), ("128x128", 128), ("128x128@2x", 256), ("256x256@2x", 512)] {
    try icon(size).write(to: folder.appending(path: "icon_\(name).png"))
}
let pack = Process()
(pack.executableURL, pack.arguments) = (URL(filePath: "/usr/bin/iconutil"), ["-c", "icns", folder.path, "-o", "app/icon.icns"])
try pack.run()
pack.waitUntilExit()
try FileManager.default.removeItem(at: folder)
