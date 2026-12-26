import BacklightKit
import SwiftUI

/// Picks a colour inside the menu bar panel. ColorPicker opens a separate system window,
/// which does not reliably appear from there. Brightness has its own slider.
struct ColourControl: View {
    @Binding var color: RGB
    // Kept here because white has no hue, so reading it back from the colour would lose it.
    @State private var hue = 0.0
    @State private var saturation = 1.0

    private static let swatches: [(name: String, color: RGB)] = [
        ("White", RGB(255, 255, 255)), ("Warm white", RGB(255, 180, 107)), ("Red", RGB(255, 0, 0)),
        ("Orange", RGB(255, 128, 0)), ("Yellow", RGB(255, 255, 0)), ("Green", RGB(0, 255, 0)),
        ("Blue", RGB(0, 0, 255)), ("Purple", RGB(128, 0, 255)),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 0) {
                ForEach(Self.swatches, id: \.name) { swatch in
                    let chosen = swatch.color == color
                    Button { color = swatch.color } label: {
                        Circle().fill(shade(swatch.color))
                            .overlay { Circle().strokeBorder(.secondary.opacity(0.5)) }
                            .frame(width: 22, height: 22)
                            .padding(3)
                            .overlay { if chosen { Circle().strokeBorder(.primary, lineWidth: 2) } }
                            .contentShape(.circle)
                    }
                    .buttonStyle(.plain)
                    .help(swatch.name)
                    .accessibilityLabel(swatch.name)
                    .accessibilityAddTraits(chosen ? .isSelected : [])
                    .frame(maxWidth: .infinity)
                }
            }
            slider("Hue", $hue, through: stride(from: 0, through: 1, by: 1.0 / 6).map { RGB(hue: $0, saturation: 1) })
            slider("Saturation", $saturation, through: [RGB(hue: hue, saturation: 0), RGB(hue: hue, saturation: 1)])
        }
        .onChange(of: color, initial: true) {
            // Only a colour set elsewhere moves the sliders.
            guard RGB(hue: hue, saturation: saturation) != color else { return }
            let new = color.hueAndSaturation
            if new.saturation > 0 { hue = new.hue }
            saturation = new.saturation
        }
    }

    private func slider(_ name: String, _ value: Binding<Double>, through colors: [RGB]) -> some View {
        LabeledContent(name) {
            VStack(spacing: 2) {
                Slider(value: Binding { value.wrappedValue } set: { v in
                    value.wrappedValue = v
                    color = RGB(hue: hue, saturation: saturation)
                }, in: 0...1) { Text(name) }
                    .labelsHidden()
                    .accessibilityValue(value.wrappedValue.formatted(.percent.precision(.fractionLength(0))))
                LinearGradient(colors: colors.map(shade), startPoint: .leading, endPoint: .trailing)
                    .frame(height: 5).clipShape(.capsule).accessibilityHidden(true)
            }
        }
    }

    private func shade(_ c: RGB) -> Color {
        Color(.sRGB, red: Double(c.r) / 255, green: Double(c.g) / 255, blue: Double(c.b) / 255)
    }
}
