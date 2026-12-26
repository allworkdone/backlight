import AppKit

extension RGB {
    /// The full-brightness colour with this hue and saturation, each 0 to 1.
    public init(hue: Double, saturation: Double) {
        // Six straight ramps around the colour wheel, a third of a turn apart per channel.
        func channel(_ offset: Double) -> UInt8 {
            let k = (offset + hue * 6).truncatingRemainder(dividingBy: 6)
            return UInt8(((1 - saturation * max(0, min(k, 4 - k, 1))) * 255).rounded())
        }
        self.init(channel(5), channel(3), channel(1))
    }

    /// Hue and saturation, each 0 to 1. Greys have no hue and report 0.
    public var hueAndSaturation: (hue: Double, saturation: Double) {
        let c = NSColor(srgbRed: Double(r) / 255, green: Double(g) / 255, blue: Double(b) / 255, alpha: 1)
        return (c.hueComponent, c.saturationComponent)
    }
}
