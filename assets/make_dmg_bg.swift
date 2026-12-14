// Dibuja el fondo del instalador DMG de iPodKit a @1x (660×420) y @2x (1320×840).
// Uso: swift assets/make_dmg_bg.swift <versión> <salida_1x.png> <salida_2x.png>
import AppKit

let args = CommandLine.arguments
let version = args.count > 1 ? args[1] : "0.6.0"
let out1x = args.count > 2 ? args[2] : "dmg_bg_1x.png"
let out2x = args.count > 3 ? args[3] : "dmg_bg_2x.png"

let W: CGFloat = 660
let H: CGFloat = 420

func rgb(_ h: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((h >> 16) & 0xff) / 255,
        green: CGFloat((h >> 8) & 0xff) / 255,
        blue: CGFloat(h & 0xff) / 255,
        alpha: a
    )
}

func rrect(_ r: NSRect, _ rad: CGFloat) -> NSBezierPath {
    NSBezierPath(roundedRect: r, xRadius: rad, yRadius: rad)
}

func withShadow(_ off: NSSize, _ blur: CGFloat, _ c: NSColor, _ f: () -> Void) {
    NSGraphicsContext.saveGraphicsState()
    let s = NSShadow()
    s.shadowOffset = off
    s.shadowBlurRadius = blur
    s.shadowColor = c
    s.set()
    f()
    NSGraphicsContext.restoreGraphicsState()
}

func drawRadialGlow(center: NSPoint, radius: CGFloat, color: NSColor) {
    guard let ctx = NSGraphicsContext.current?.cgContext,
          let space = CGColorSpace(name: CGColorSpace.sRGB),
          let grad = CGGradient(
              colorsSpace: space,
              colors: [color.cgColor, color.withAlphaComponent(0).cgColor] as CFArray,
              locations: [0, 1]
          ) else { return }
    ctx.saveGState()
    ctx.drawRadialGradient(
        grad,
        startCenter: center,
        startRadius: 0,
        endCenter: center,
        endRadius: radius,
        options: [.drawsAfterEndLocation]
    )
    ctx.restoreGState()
}

func render(scale: CGFloat, out: String) {
    let pw = Int(W * scale)
    let ph = Int(H * scale)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: pw,
        pixelsHigh: ph,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    // Al fijar rep.size en puntos (660×420), NSGraphicsContext(bitmapImageRep:)
    // ya escala el contexto automáticamente a pixelsWide × pixelsHigh (72 / 144 DPI).
    rep.size = NSSize(width: W, height: H)

    NSGraphicsContext.saveGraphicsState()
    let ctx = NSGraphicsContext(bitmapImageRep: rep)!
    NSGraphicsContext.current = ctx
    ctx.imageInterpolation = .high

    // 1. Fondo base vertical cálido-claro.
    let canvas = NSRect(x: 0, y: 0, width: W, height: H)
    NSGradient(
        colors: [rgb(0xFFFDFC), rgb(0xFAF7F8), rgb(0xF3EFF2)],
        atLocations: [0, 0.55, 1],
        colorSpace: .sRGB
    )!.draw(in: canvas, angle: -90)

    // 2. Resplandores radiales suaves acorde al icono coral → magenta.
    drawRadialGlow(center: NSPoint(x: 180, y: H - 190), radius: 230, color: rgb(0xFF7A59, 0.11))
    drawRadialGlow(center: NSPoint(x: 480, y: H - 210), radius: 210, color: rgb(0xF2385A, 0.07))

    // 3. Barra de acento superior de 4 pt.
    let topBar = NSRect(x: 0, y: H - 4, width: W, height: 4)
    NSGradient(
        colors: [rgb(0xFF7A59), rgb(0xF2385A), rgb(0xA3135C)],
        atLocations: [0, 0.52, 1],
        colorSpace: .sRGB
    )!.draw(in: topBar, angle: 0)

    // 4. Cabecera: título "iPodKit" + pastilla de versión + subtítulo.
    let titleStr = "iPodKit" as NSString
    let titleAttrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: 25, weight: .bold),
        .foregroundColor: rgb(0x1D1D1F),
    ]
    let titleSize = titleStr.size(withAttributes: titleAttrs)

    let badgeStr = "v\(version)" as NSString
    let badgeAttrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: 11.5, weight: .semibold),
        .foregroundColor: rgb(0xD82552),
    ]
    let badgeTextSize = badgeStr.size(withAttributes: badgeAttrs)
    let badgeW = badgeTextSize.width + 18
    let badgeH: CGFloat = 22
    let headerGap: CGFloat = 10
    let totalHeaderW = titleSize.width + headerGap + badgeW
    let headerStartX = (W - totalHeaderW) / 2
    let headerCenterY = H - 41

    titleStr.draw(
        at: NSPoint(x: headerStartX, y: headerCenterY - titleSize.height / 2),
        withAttributes: titleAttrs
    )

    let badgeRect = NSRect(
        x: headerStartX + titleSize.width + headerGap,
        y: headerCenterY - badgeH / 2 - 1,
        width: badgeW,
        height: badgeH
    )
    let badgePath = rrect(badgeRect, badgeH / 2)
    rgb(0xF2385A, 0.11).setFill()
    badgePath.fill()
    rgb(0xF2385A, 0.24).setStroke()
    badgePath.lineWidth = 1
    badgePath.stroke()
    badgeStr.draw(
        at: NSPoint(
            x: badgeRect.midX - badgeTextSize.width / 2,
            y: badgeRect.midY - badgeTextSize.height / 2
        ),
        withAttributes: badgeAttrs
    )

    let subStr = "Arrastra iPodKit a Aplicaciones para instalarlo" as NSString
    let subAttrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: 13, weight: .regular),
        .foregroundColor: rgb(0x63636A),
    ]
    let subSize = subStr.size(withAttributes: subAttrs)
    subStr.draw(
        at: NSPoint(x: (W - subSize.width) / 2, y: H - 73 - subSize.height / 2),
        withAttributes: subAttrs
    )

    // 5. Tarjetas redondeadas para iPodKit.app (izq.) y Aplicaciones (dcha.).
    let cardW: CGFloat = 176
    let cardH: CGFloat = 176
    let cardY: CGFloat = H - 290 // yTop = 114..290

    let leftCard = NSRect(x: 92, y: cardY, width: cardW, height: cardH)
    let leftPath = rrect(leftCard, 26)
    withShadow(NSSize(width: 0, height: -6), 18, rgb(0x1E0A14, 0.08)) {
        rgb(0xFFFFFF, 0.90).setFill()
        leftPath.fill()
    }
    rgb(0x000000, 0.06).setStroke()
    leftPath.lineWidth = 1
    leftPath.stroke()

    let rightCard = NSRect(x: 392, y: cardY, width: cardW, height: cardH)
    let rightPath = rrect(rightCard, 26)
    withShadow(NSSize(width: 0, height: -6), 18, rgb(0x1E0A14, 0.06)) {
        rgb(0xFFFFFF, 0.72).setFill()
        rightPath.fill()
    }
    rgb(0xF2385A, 0.36).setStroke()
    rightPath.lineWidth = 1.75
    rightPath.setLineDash([6, 5], count: 2, phase: 0)
    rightPath.stroke()

    // 6. Flecha central de arrastre dentro de un círculo flotante.
    let arrowCenter = NSPoint(x: 330, y: H - 192) // 228
    let circleD: CGFloat = 54
    let circleRect = NSRect(
        x: arrowCenter.x - circleD / 2,
        y: arrowCenter.y - circleD / 2,
        width: circleD,
        height: circleD
    )
    let circlePath = NSBezierPath(ovalIn: circleRect)
    withShadow(NSSize(width: 0, height: -4), 14, rgb(0xA3135C, 0.14)) {
        rgb(0xFFFFFF, 0.94).setFill()
        circlePath.fill()
    }
    rgb(0xF2385A, 0.16).setStroke()
    circlePath.lineWidth = 1
    circlePath.stroke()

    // Flecha con degradado coral → magenta.
    let arrow = CGMutablePath()
    arrow.move(to: CGPoint(x: 318, y: arrowCenter.y))
    arrow.addLine(to: CGPoint(x: 341, y: arrowCenter.y))
    arrow.move(to: CGPoint(x: 333, y: arrowCenter.y + 8))
    arrow.addLine(to: CGPoint(x: 342, y: arrowCenter.y))
    arrow.addLine(to: CGPoint(x: 333, y: arrowCenter.y - 8))
    let stroked = arrow.copy(
        strokingWithWidth: 3.0,
        lineCap: .round,
        lineJoin: .round,
        miterLimit: 10
    )
    NSGraphicsContext.saveGraphicsState()
    ctx.cgContext.addPath(stroked)
    ctx.cgContext.clip()
    NSGradient(
        colors: [rgb(0xFF7A59), rgb(0xF2385A), rgb(0xA3135C)],
        atLocations: [0, 0.55, 1],
        colorSpace: .sRGB
    )!.draw(in: circleRect, angle: 0)
    NSGraphicsContext.restoreGraphicsState()

    let dragStr = "ARRASTRA" as NSString
    let dragAttrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: 9.5, weight: .semibold),
        .foregroundColor: rgb(0x9A9AA2),
        .kern: 1.4,
    ]
    let dragSize = dragStr.size(withAttributes: dragAttrs)
    dragStr.draw(
        at: NSPoint(x: 330 - dragSize.width / 2, y: H - 236 - dragSize.height / 2),
        withAttributes: dragAttrs
    )

    // 7. Pie translúcido con aviso de primera apertura.
    let footerRect = NSRect(x: 0, y: 0, width: W, height: 84)
    rgb(0xFFFFFF, 0.58).setFill()
    footerRect.fill()
    rgb(0x000000, 0.07).setFill()
    NSRect(x: 0, y: 84, width: W, height: 1).fill()

    let line1 = NSMutableAttributedString(
        string: "Primera vez: ",
        attributes: [
            .font: NSFont.systemFont(ofSize: 12, weight: .regular),
            .foregroundColor: rgb(0x55555C),
        ]
    )
    line1.append(NSAttributedString(
        string: "clic derecho en iPodKit › Abrir",
        attributes: [
            .font: NSFont.systemFont(ofSize: 12, weight: .semibold),
            .foregroundColor: rgb(0x1D1D1F),
        ]
    ))
    let line1Size = line1.size()
    line1.draw(at: NSPoint(x: (W - line1Size.width) / 2, y: H - 356 - line1Size.height / 2))

    let line2Str = "Al abrirse se configura solo para arrancar al conectar el iPod  ·  Apple Silicon · macOS 13+" as NSString
    let line2Attrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: 11, weight: .regular),
        .foregroundColor: rgb(0x7A7A82),
    ]
    let line2Size = line2Str.size(withAttributes: line2Attrs)
    line2Str.draw(
        at: NSPoint(x: (W - line2Size.width) / 2, y: H - 380 - line2Size.height / 2),
        withAttributes: line2Attrs
    )

    NSGraphicsContext.restoreGraphicsState()

    let png = rep.representation(using: .png, properties: [:])!
    try! png.write(to: URL(fileURLWithPath: out))
    print("ok \(out) (\(pw)x\(ph))")
}

render(scale: 1, out: out1x)
render(scale: 2, out: out2x)
