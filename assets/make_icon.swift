// Dibuja el icono de iPodKit (1024×1024): un iPod nano sobre un fondo degradado.
// Uso: swift make_icon.swift salida.png
import AppKit

let S: CGFloat = 1024
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(S), pixelsHigh: Int(S),
                           bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                           colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSGraphicsContext.current!.imageInterpolation = .high

func rgb(_ h: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat((h >> 16) & 0xff) / 255, green: CGFloat((h >> 8) & 0xff) / 255,
            blue: CGFloat(h & 0xff) / 255, alpha: a)
}
func rrect(_ r: NSRect, _ rad: CGFloat) -> NSBezierPath { NSBezierPath(roundedRect: r, xRadius: rad, yRadius: rad) }
func withShadow(_ off: NSSize, _ blur: CGFloat, _ c: NSColor, _ f: () -> Void) {
    NSGraphicsContext.saveGraphicsState()
    let s = NSShadow(); s.shadowOffset = off; s.shadowBlurRadius = blur; s.shadowColor = c; s.set()
    f()
    NSGraphicsContext.restoreGraphicsState()
}

// Fondo: rectángulo redondeado estilo macOS con degradado coral → magenta.
let bg = NSRect(x: 100, y: 100, width: 824, height: 824)
let bgPath = rrect(bg, 185)
withShadow(NSSize(width: 0, height: -10), 24, rgb(0x000000, 0.30)) {
    rgb(0xC2185B).setFill(); bgPath.fill()
}
NSGradient(colors: [rgb(0xFF7A59), rgb(0xF2385A), rgb(0xA3135C)], atLocations: [0, 0.55, 1],
           colorSpace: .sRGB)!.draw(in: bgPath, angle: -90)
// Brillo suave arriba.
NSGraphicsContext.saveGraphicsState()
bgPath.addClip()
NSGradient(starting: rgb(0xFFFFFF, 0.22), ending: rgb(0xFFFFFF, 0))!
    .draw(in: NSRect(x: 100, y: 560, width: 824, height: 364), angle: -90)
NSGraphicsContext.restoreGraphicsState()

// Cuerpo del iPod nano.
let body = NSRect(x: 352, y: 214, width: 320, height: 596)
let bodyPath = rrect(body, 64)
withShadow(NSSize(width: 0, height: -22), 46, rgb(0x3A0020, 0.45)) {
    rgb(0xE9EBEF).setFill(); bodyPath.fill()
}
NSGradient(colors: [rgb(0xFFFFFF), rgb(0xE6E8EC), rgb(0xD3D6DC)], atLocations: [0, 0.5, 1],
           colorSpace: .sRGB)!.draw(in: bodyPath, angle: -70)
rgb(0xFFFFFF, 0.9).setStroke(); bodyPath.lineWidth = 3; bodyPath.stroke()

// Pantalla con un ecualizador.
let screen = NSRect(x: body.minX + 34, y: body.maxY - 34 - 262, width: body.width - 68, height: 262)
let scrPath = rrect(screen, 16)
NSGradient(starting: rgb(0x23232B), ending: rgb(0x0E0E12))!.draw(in: scrPath, angle: -90)
let bars: [CGFloat] = [0.45, 0.85, 0.6, 1.0, 0.7, 0.4]
let bw: CGFloat = 24, gap: CGFloat = 12
let total = CGFloat(bars.count) * bw + CGFloat(bars.count - 1) * gap
var x = screen.midX - total / 2
for h in bars {
    let r = NSRect(x: x, y: screen.minY + 46, width: bw, height: (screen.height - 92) * h)
    NSGradient(starting: rgb(0xFF8A5B), ending: rgb(0xF2385A))!.draw(in: rrect(r, 8), angle: 90)
    x += bw + gap
}
// Reflejo diagonal en la pantalla.
NSGraphicsContext.saveGraphicsState()
scrPath.addClip()
let gl = NSBezierPath()
gl.move(to: NSPoint(x: screen.minX, y: screen.maxY))
gl.line(to: NSPoint(x: screen.maxX, y: screen.maxY))
gl.line(to: NSPoint(x: screen.maxX, y: screen.maxY - 70))
gl.line(to: NSPoint(x: screen.minX, y: screen.maxY - 150))
gl.close()
rgb(0xFFFFFF, 0.07).setFill(); gl.fill()
NSGraphicsContext.restoreGraphicsState()

// Rueda de clic.
let c = NSPoint(x: body.midX, y: body.minY + 160)
let R: CGFloat = 118
let wheel = NSBezierPath(ovalIn: NSRect(x: c.x - R, y: c.y - R, width: 2 * R, height: 2 * R))
NSGradient(starting: rgb(0xFFFFFF), ending: rgb(0xEEF0F3))!.draw(in: wheel, angle: -90)
rgb(0xC9CDD3).setStroke(); wheel.lineWidth = 3; wheel.stroke()
let r2: CGFloat = 44
let center = NSBezierPath(ovalIn: NSRect(x: c.x - r2, y: c.y - r2, width: 2 * r2, height: 2 * r2))
NSGradient(starting: rgb(0xDADDE2), ending: rgb(0xEEF0F3))!.draw(in: center, angle: -90)
rgb(0xC9CDD3).setStroke(); center.lineWidth = 2.5; center.stroke()

func label(_ s: String, _ p: NSPoint, _ size: CGFloat) {
    let f = NSFont.systemFont(ofSize: size, weight: .bold)
    let a: [NSAttributedString.Key: Any] = [.font: f, .foregroundColor: rgb(0x9AA0A8)]
    let sz = (s as NSString).size(withAttributes: a)
    (s as NSString).draw(at: NSPoint(x: p.x - sz.width / 2, y: p.y - sz.height / 2), withAttributes: a)
}
label("MENU", NSPoint(x: c.x, y: c.y + 80), 24)
label("▶︎❙❙", NSPoint(x: c.x, y: c.y - 80), 22)
label("◀︎◀︎", NSPoint(x: c.x - 82, y: c.y), 20)
label("▶︎▶︎", NSPoint(x: c.x + 82, y: c.y), 20)

NSGraphicsContext.restoreGraphicsState()
let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon_1024.png"
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
print("ok \(out)")
