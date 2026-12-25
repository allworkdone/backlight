import BacklightKit
import SwiftUI

/// A small screen with its lights around it.
struct StripPreview: View {
    var rects: [LEDRect?]
    var colors: [RGB]
    /// Drawn larger and with a ring.
    var highlighted: Int?

    var body: some View {
        Canvas { context, size in
            let margin = 14.0
            let screen = CGRect(origin: .zero, size: size).insetBy(dx: margin, dy: margin)
            context.fill(Path(roundedRect: screen, cornerRadius: 6), with: .color(.black.opacity(0.85)))
            context.stroke(Path(roundedRect: screen, cornerRadius: 6), with: .color(.secondary), lineWidth: 1)
            for (i, r) in rects.enumerated() {
                guard let r else { continue }
                let on = i == highlighted
                let c = i < colors.count ? colors[i] : .black
                let d = on ? 11.0 : 5.0
                let p = Self.edgePoint(r, screen, out: 7)
                let dot = Path(ellipseIn: CGRect(x: p.x - d / 2, y: p.y - d / 2, width: d, height: d))
                context.fill(dot, with: .color(c == .black && !on ? .secondary.opacity(0.4) : Color(c)))
                if on { context.stroke(dot, with: .color(.primary), lineWidth: 2) }
            }
        }
        .accessibilityHidden(true)
    }

    /// Where a light sits: just outside the screen edge nearest to its region.
    static func edgePoint(_ r: LEDRect, _ s: CGRect, out: Double) -> CGPoint {
        let h = (r.hmin + r.hmax) / 2, v = (r.vmin + r.vmax) / 2
        let x = s.minX + h * s.width, y = s.minY + v * s.height
        // A light on a side is taller than the band it looks at is far from that side.
        let sides = [(v, CGPoint(x: x, y: s.minY - out)), (1 - v, CGPoint(x: x, y: s.maxY + out)),
                     (h, CGPoint(x: s.minX - out, y: y)), (1 - h, CGPoint(x: s.maxX + out, y: y))]
        let wide = (r.hmax - r.hmin) * s.width < (r.vmax - r.vmin) * s.height
        return (wide ? sides[0...1] : sides[2...3]).min { $0.0 < $1.0 }!.1
    }
}
