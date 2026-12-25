import AppKit
import Foundation

// Draws the same artwork as native/assets/brand.svg and `emblem` in
// native/src/design/receiver.rs: the pirate magnet on Pirate Signal's acid tile.
let folder = "native/assets/Torrent.iconset"
try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)

func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
    NSColor(deviceRed: r / 255, green: g / 255, blue: b / 255, alpha: a)
}

let acid = color(198, 255, 0), magenta = color(255, 46, 166), ink = color(5, 5, 5)
func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) -> NSBezierPath {
    NSBezierPath(rect: NSRect(x: x, y: y, width: width, height: height))
}
func polygon(_ points: [(CGFloat, CGFloat)]) -> NSBezierPath {
    let path = NSBezierPath()
    path.move(to: NSPoint(x: points[0].0, y: points[0].1))
    for (x, y) in points.dropFirst() { path.line(to: NSPoint(x: x, y: y)) }
    path.close()
    return path
}

for size in [16, 32, 64, 128, 256, 512, 1024] {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let transform = NSAffineTransform()
    transform.scale(by: CGFloat(size) / 1024)
    transform.translateX(by: 0, yBy: 1024)
    transform.scaleX(by: 1, yBy: -1)
    transform.concat()

    acid.setFill()
    NSBezierPath(roundedRect: NSRect(x: 64, y: 64, width: 896, height: 896), xRadius: 200, yRadius: 200).fill()

    // The emblem's own canvas is 512 units square.
    let emblem = NSAffineTransform()
    emblem.translateX(by: 64, yBy: 81.5)
    emblem.scale(by: 1.75)
    emblem.concat()

    let skull = NSBezierPath()
    skull.move(to: NSPoint(x: 80, y: 338))
    skull.appendArc(withCenter: NSPoint(x: 256, y: 236), radius: 176, startAngle: 180, endAngle: 360)
    skull.line(to: NSPoint(x: 432, y: 338))
    skull.close()
    ink.setFill()
    skull.fill()

    NSGraphicsContext.saveGraphicsState()
    skull.addClip()
    magenta.setFill()
    polygon([(80, 139.45), (300, 177.95), (300, 204.95), (80, 166.45)]).fill()
    rect(268, 176, 144, 50).fill()
    NSBezierPath(ovalIn: NSRect(x: 268, y: 160, width: 144, height: 132)).addClip()
    rect(268, 225, 144, 70).fill()
    NSGraphicsContext.restoreGraphicsState()

    acid.setFill()
    NSBezierPath(ovalIn: NSRect(x: 122, y: 184, width: 96, height: 96)).fill()
    // The gap between the poles doubles as the nose.
    NSBezierPath(ovalIn: NSRect(x: 220, y: 270, width: 72, height: 72)).fill()
    rect(220, 306, 72, 33).fill()
    magenta.setFill()
    rect(80, 360, 140, 72).fill()
    rect(292, 360, 140, 72).fill()
    NSGraphicsContext.restoreGraphicsState()

    let data = rep.representation(using: .png, properties: [:])!
    if size == 512 { try data.write(to: URL(fileURLWithPath: "native/assets/logo-preview.png")) }
    let names: [String]
    if size == 16 { names = ["icon_16x16.png"] }
    else if size == 32 { names = ["icon_16x16@2x.png", "icon_32x32.png"] }
    else if size == 64 { names = ["icon_32x32@2x.png"] }
    else if size == 128 { names = ["icon_128x128.png"] }
    else if size == 256 { names = ["icon_128x128@2x.png", "icon_256x256.png"] }
    else if size == 512 { names = ["icon_256x256@2x.png", "icon_512x512.png"] }
    else { names = ["icon_512x512@2x.png"] }
    for name in names { try data.write(to: URL(fileURLWithPath: folder + "/" + name)) }
}
let task = Process()
task.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
task.arguments = ["-c", "icns", folder, "-o", "native/assets/Torrent.icns"]
try task.run(); task.waitUntilExit()
if task.terminationStatus != 0 { exit(1) }
