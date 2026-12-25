// Draws the disk image window's background: swift dmg/background.swift <folder>
import AppKit

let size = NSSize(width: 660, height: 480)
let folder = URL(fileURLWithPath: CommandLine.arguments[1])

func text(_ string: String, _ font: NSFont, _ alpha: CGFloat, at point: NSPoint, centred: Bool = false) {
    let line = NSAttributedString(string: string, attributes: [
        .font: font, .foregroundColor: NSColor(white: 1, alpha: alpha),
    ])
    line.draw(at: NSPoint(x: centred ? point.x - line.size().width / 2 : point.x, y: point.y))
}

/// A light strip around the edge: hue follows the direction from the centre, as
/// in the app icon, and the light fades towards the middle.
func glow(_ image: NSBitmapImageRep, scale: Int) {
    let width = image.pixelsWide, height = image.pixelsHigh, data = image.bitmapData!
    for y in 0..<height {
        for x in 0..<width {
            let edge = Double(min(x, y, width - 1 - x, height - 1 - y)) / Double(scale)
            let light = 0.55 * exp(-edge / 9) + 0.36 * exp(-edge / 42)
            let u = Double(x) / Double(width) - 0.5, v = Double(y) / Double(height) - 0.5
            let hue = (0.36 + (atan2(v, u) + .pi) / (2 * .pi)) * 6
            for (channel, dark) in [0.075, 0.08, 0.12].enumerated() {
                let offset = (hue + [0.0, 4, 2][channel]).truncatingRemainder(dividingBy: 6)
                let colour = 0.1 + 0.9 * min(max(abs(offset - 3) - 1, 0), 1)
                data[y * image.bytesPerRow + x * 4 + channel] = UInt8(255 * (dark + (colour - dark) * light))
            }
            data[y * image.bytesPerRow + x * 4 + 3] = 255
        }
    }
}

func draw() {
    text("Drag Backlight into Applications", .systemFont(ofSize: 18, weight: .semibold), 0.95,
         at: NSPoint(x: 330, y: 28), centred: true)

    let arrow = NSBezierPath()
    arrow.move(to: NSPoint(x: 284, y: 142)); arrow.line(to: NSPoint(x: 376, y: 142))
    arrow.move(to: NSPoint(x: 358, y: 124)); arrow.line(to: NSPoint(x: 376, y: 142)); arrow.line(to: NSPoint(x: 358, y: 160))
    arrow.lineWidth = 4; arrow.lineCapStyle = .round; arrow.lineJoinStyle = .round
    NSColor(white: 1, alpha: 0.7).setStroke(); arrow.stroke()

    // Finder writes names in black over a picture, even in dark mode.
    NSColor(srgbRed: 0.80, green: 0.81, blue: 0.85, alpha: 1).setFill()
    for (x, y, width) in [(180.0, 209.0, 92.0), (480, 209, 108), (112, 387, 122)] {
        NSBezierPath(roundedRect: NSRect(x: x - width / 2, y: y - 12, width: width, height: 22), xRadius: 11, yRadius: 11).fill()
    }

    text("First time opening it?", .systemFont(ofSize: 14, weight: .semibold), 0.95, at: NSPoint(x: 194, y: 298))
    text("macOS will show a warning.", .systemFont(ofSize: 13), 0.75, at: NSPoint(x: 194, y: 320))
    text("Read me first shows how to get past it.", .systemFont(ofSize: 13), 0.75, at: NSPoint(x: 194, y: 338))

    let name = NSAttributedString(string: "allworkdone", attributes: [
        .font: NSFont(name: "SignPainter-HouseScript", size: 30) ?? .systemFont(ofSize: 22, weight: .medium),
        .foregroundColor: NSColor(white: 1, alpha: 0.95),
    ])
    let left = size.width - 28 - name.size().width
    name.draw(at: NSPoint(x: left, y: 392))
    let by = NSFont.systemFont(ofSize: 12)
    text("Built by", by, 0.75, at: NSPoint(x: left - 52, y: 405))
}

for scale in [1, 2] {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * scale, pixelsHigh: Int(size.height) * scale,
                                 bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                 colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    image.size = size
    glow(image, scale: scale)
    let base = NSGraphicsContext(bitmapImageRep: image)!.cgContext
    // Top-left origin, the same way Finder places icons.
    base.translateBy(x: 0, y: size.height); base.scaleBy(x: 1, y: -1)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: base, flipped: true)
    draw()
    NSGraphicsContext.current?.flushGraphics()
    try image.representation(using: .png, properties: [:])!
        .write(to: folder.appendingPathComponent(scale == 1 ? "background.png" : "background@2x.png"))
}
