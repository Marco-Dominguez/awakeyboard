// Dibuja el icono de la app. Uso: swift tools/icon.swift assets/awakeyboard.icns
import AppKit

func draw(_ px: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let context = NSGraphicsContext.current!.cgContext
    context.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)
    func color(_ hex: Int) -> NSColor {
        NSColor(red: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: 1)
    }
    func rounded(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat) -> NSBezierPath {
        NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r)
    }

    // Fondo: de noche a amanecer.
    NSGradient(colors: [color(0xFF9A5A), color(0x7A4BD8), color(0x1D1B4C)])!.draw(in: rounded(100, 100, 824, 824, 186), angle: 90)

    // Tecla: base, y cara un poco más arriba para darle relieve.
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -14 * CGFloat(px) / 1024), blur: 36 * CGFloat(px) / 1024,
                      color: NSColor.black.withAlphaComponent(0.45).cgColor)
    color(0xB9BDD6).setFill()
    rounded(232, 222, 560, 560, 120).fill()
    context.restoreGState()
    NSGradient(starting: color(0xE9EBF7), ending: .white)!.draw(in: rounded(256, 278, 512, 490, 100), angle: 90)

    // Ojo abierto.
    let eye = NSBezierPath()
    eye.move(to: NSPoint(x: 316, y: 523))
    eye.curve(to: NSPoint(x: 708, y: 523), controlPoint1: NSPoint(x: 410, y: 700), controlPoint2: NSPoint(x: 614, y: 700))
    eye.curve(to: NSPoint(x: 316, y: 523), controlPoint1: NSPoint(x: 614, y: 346), controlPoint2: NSPoint(x: 410, y: 346))
    eye.close()
    eye.lineWidth = 38
    eye.lineJoinStyle = .round
    color(0x1D1B4C).setStroke()
    eye.stroke()
    color(0x7A4BD8).setFill()
    NSBezierPath(ovalIn: NSRect(x: 434, y: 445, width: 156, height: 156)).fill()
    color(0x1D1B4C).setFill()
    NSBezierPath(ovalIn: NSRect(x: 474, y: 485, width: 76, height: 76)).fill()
    NSColor.white.setFill()
    NSBezierPath(ovalIn: NSRect(x: 528, y: 540, width: 36, height: 36)).fill()
    return rep.representation(using: .png, properties: [:])!
}

let output = CommandLine.arguments[1]
let iconset = NSTemporaryDirectory() + "awakeyboard-\(getpid()).iconset"
try! FileManager.default.createDirectory(atPath: iconset, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    try! draw(size).write(to: URL(fileURLWithPath: "\(iconset)/icon_\(size)x\(size).png"))
    try! draw(size * 2).write(to: URL(fileURLWithPath: "\(iconset)/icon_\(size)x\(size)@2x.png"))
}
let iconutil = try! Process.run(URL(fileURLWithPath: "/usr/bin/iconutil"), arguments: ["-c", "icns", iconset, "-o", output])
iconutil.waitUntilExit()
try? FileManager.default.removeItem(atPath: iconset)
exit(iconutil.terminationStatus)
