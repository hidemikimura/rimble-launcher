// Draws the Rimble Launcher app icon and writes resources/AppIcon.icns.
// Usage: swift scripts/make_icon.swift   (run from the repository root)
//
// Design: a violet-to-coral gradient squircle (Apple's macOS icon grid:
// 824 pt body on a 1024 pt canvas), a white magnifying glass, and a small
// spark inside the lens — "search that feels quick".

import AppKit

let canvas: CGFloat = 1024
let bodyInset: CGFloat = 100          // macOS icon grid margin
let bodyRadius: CGFloat = 185         // squircle corner radius on the 824 body

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
        green: CGFloat((hex >> 8) & 0xFF) / 255,
        blue: CGFloat(hex & 0xFF) / 255,
        alpha: alpha
    )
}

func drawBody(in rect: NSRect) {
    let body = NSBezierPath(roundedRect: rect, xRadius: bodyRadius, yRadius: bodyRadius)

    // Drop shadow under the body.
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowColor = color(0x000000, 0.35)
    shadow.shadowBlurRadius = 28
    shadow.shadowOffset = NSSize(width: 0, height: -12)
    shadow.set()
    color(0x5A3CF0).setFill()
    body.fill()
    NSGraphicsContext.restoreGraphicsState()

    // Diagonal gradient: indigo → violet → coral.
    let gradient = NSGradient(colors: [color(0x3D5AFE), color(0x8E3CF7), color(0xFF6A88)],
                              atLocations: [0, 0.55, 1], colorSpace: .sRGB)!
    gradient.draw(in: body, angle: -55)

    // Soft glass highlight across the top half.
    NSGraphicsContext.saveGraphicsState()
    body.addClip()
    let highlight = NSGradient(colors: [color(0xFFFFFF, 0.28), color(0xFFFFFF, 0)])!
    let top = NSRect(x: rect.minX, y: rect.midY, width: rect.width, height: rect.height / 2)
    highlight.draw(in: top, angle: -90)
    NSGraphicsContext.restoreGraphicsState()

    // Thin inner edge.
    color(0xFFFFFF, 0.18).setStroke()
    let edge = NSBezierPath(roundedRect: rect.insetBy(dx: 2, dy: 2), xRadius: bodyRadius - 2, yRadius: bodyRadius - 2)
    edge.lineWidth = 4
    edge.stroke()
}

func drawMagnifier(center: NSPoint, radius: CGFloat) {
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowColor = color(0x2A0F6B, 0.35)
    shadow.shadowBlurRadius = 18
    shadow.shadowOffset = NSSize(width: 0, height: -8)
    shadow.set()
    // One layer so ring and handle cast a single shadow and merge cleanly.
    let cg = NSGraphicsContext.current!.cgContext
    cg.beginTransparencyLayer(auxiliaryInfo: nil)

    // Handle, pointing to the lower right. It starts inside the ring stroke
    // so its rounded end is hidden by the ring.
    let angle = -CGFloat.pi / 4
    let start = NSPoint(x: center.x + cos(angle) * (radius + 14), y: center.y + sin(angle) * (radius + 14))
    let end = NSPoint(x: center.x + cos(angle) * radius * 1.95, y: center.y + sin(angle) * radius * 1.95)
    let handle = NSBezierPath()
    handle.move(to: start)
    handle.line(to: end)
    handle.lineWidth = 78
    handle.lineCapStyle = .round
    NSColor.white.setStroke()
    handle.stroke()

    // Lens ring.
    let ring = NSBezierPath(ovalIn: NSRect(x: center.x - radius, y: center.y - radius,
                                           width: radius * 2, height: radius * 2))
    ring.lineWidth = 58
    ring.stroke()
    cg.endTransparencyLayer()
    NSGraphicsContext.restoreGraphicsState()

    // Faint lens glass.
    color(0xFFFFFF, 0.14).setFill()
    NSBezierPath(ovalIn: NSRect(x: center.x - radius + 29, y: center.y - radius + 29,
                                width: (radius - 29) * 2, height: (radius - 29) * 2)).fill()
}

/// Four-pointed spark with concave sides.
func drawSpark(center: NSPoint, size: CGFloat, alpha: CGFloat = 1) {
    let path = NSBezierPath()
    let inner = size * 0.16
    path.move(to: NSPoint(x: center.x, y: center.y + size))
    path.curve(to: NSPoint(x: center.x + size, y: center.y),
               controlPoint1: NSPoint(x: center.x + inner, y: center.y + inner),
               controlPoint2: NSPoint(x: center.x + inner, y: center.y + inner))
    path.curve(to: NSPoint(x: center.x, y: center.y - size),
               controlPoint1: NSPoint(x: center.x + inner, y: center.y - inner),
               controlPoint2: NSPoint(x: center.x + inner, y: center.y - inner))
    path.curve(to: NSPoint(x: center.x - size, y: center.y),
               controlPoint1: NSPoint(x: center.x - inner, y: center.y - inner),
               controlPoint2: NSPoint(x: center.x - inner, y: center.y - inner))
    path.curve(to: NSPoint(x: center.x, y: center.y + size),
               controlPoint1: NSPoint(x: center.x - inner, y: center.y + inner),
               controlPoint2: NSPoint(x: center.x - inner, y: center.y + inner))
    path.close()
    color(0xFFFFFF, alpha).setFill()
    path.fill()
}

func renderIcon(pixels: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
                               bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: canvas, height: canvas)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current?.imageInterpolation = .high

    let body = NSRect(x: bodyInset, y: bodyInset, width: canvas - bodyInset * 2, height: canvas - bodyInset * 2)
    drawBody(in: body)
    let lens = NSPoint(x: 462, y: 566)
    drawMagnifier(center: lens, radius: 178)
    drawSpark(center: lens, size: 92)
    drawSpark(center: NSPoint(x: lens.x + 72, y: lens.y + 74), size: 26, alpha: 0.8)

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

// iconset entries: (file name, pixel size)
let entries: [(String, Int)] = [
    ("icon_16x16", 16), ("icon_16x16@2x", 32),
    ("icon_32x32", 32), ("icon_32x32@2x", 64),
    ("icon_128x128", 128), ("icon_128x128@2x", 256),
    ("icon_256x256", 256), ("icon_256x256@2x", 512),
    ("icon_512x512", 512), ("icon_512x512@2x", 1024),
]

let fm = FileManager.default
let iconset = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("AppIcon.iconset")
try? fm.removeItem(at: iconset)
try! fm.createDirectory(at: iconset, withIntermediateDirectories: true)
for (name, size) in entries {
    try! renderIcon(pixels: size).write(to: iconset.appendingPathComponent("\(name).png"))
}
try! renderIcon(pixels: 1024).write(to: URL(fileURLWithPath: "resources/AppIcon.png"))

let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", iconset.path, "-o", "resources/AppIcon.icns"]
try! iconutil.run()
iconutil.waitUntilExit()
guard iconutil.terminationStatus == 0 else {
    FileHandle.standardError.write("iconutil failed\n".data(using: .utf8)!)
    exit(1)
}
try? fm.removeItem(at: iconset)
print("Wrote resources/AppIcon.icns and resources/AppIcon.png")
