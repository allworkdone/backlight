import BacklightKit
import SwiftUI

struct ColourPane: View {
    @Environment(AppModel.self) private var model
    private typealias C = Config.ColorSettings

    var body: some View {
        PaneForm(restore: {
            $0.config.color = Config.ColorSettings()
            $0.config.smoothing = Config.Smoothing()
        }) {
            Section("Picture") {
                Picker("Colour of each light", selection: model.binding(\.config.color.mapping)) {
                    Text("Average").tag(Config.Mapping.mean)
                    Text("Bright average").tag(Config.Mapping.squared)
                    Text("Most common colour").tag(Config.Mapping.dominant)
                    Text("Same for all lights").tag(Config.Mapping.screen)
                }
                ValueSlider("Saturation", value: model.binding(\.config.color.saturationGain), in: 0...3, step: 0.05, text: percent)
                ValueSlider("Picture brightness", value: model.binding(\.config.color.brightnessGain), in: 0...3, step: 0.05, text: percent)
            }
            Section {
                ValueSlider("Brightness", value: model.binding(\.config.color.brightness), in: 0...100) { "\($0)%" }
                ValueSlider("Dim white and mixed colours", value: model.binding(\.config.color.compensation), in: 0...100) { "\($0)%" }
                ValueSlider("Minimum glow", value: model.binding(\.config.color.backlightThreshold), in: 0...100) { "\($0)%" }
                ValueSlider("Dark lights come on at", value: model.binding(\.config.color.turnOn), in: 0...64) { $0 == 0 ? "Off" : "\($0)" }
                ValueSlider("And go out below", value: model.binding(\.config.color.turnOff), in: 0...64) { "\($0)" }
                    .disabled(model.settings.config.color.turnOn == 0)
                Toggle("Keep the colour in the glow", isOn: model.binding(\.config.color.backlightColored))
                    .disabled(model.settings.config.color.backlightThreshold == 0)
            } header: {
                Text("Brightness")
            } footer: {
                Text("White uses all three colours at once, so it looks brighter and draws more power unless it is dimmed. If lights flicker in dark scenes, raise the level they come on at.")
            }
            Section("Gamma and white") {
                ValueSlider("White", value: model.binding(\.config.color.temperature), in: 2000...12_000, step: 100) { "\($0) K" }
                ForEach(0..<3, id: \.self) { i in
                    ValueSlider(["Red", "Green", "Blue"][i], value: model.binding(\.config.color.gamma[i]), in: 0.5...4, step: 0.05) {
                        $0.formatted(.number.precision(.fractionLength(2)))
                    }
                }
            }
            Section {
                calibration("Red", \.config.color.red)
                calibration("Green", \.config.color.green)
                calibration("Blue", \.config.color.blue)
                calibration("Cyan", \.config.color.cyan)
                calibration("Magenta", \.config.color.magenta)
                calibration("Yellow", \.config.color.yellow)
                calibration("White", \.config.color.white)
            } header: {
                Text("Calibration")
            } footer: {
                Text("What the strip shows for each pure colour. Change these if, for example, white looks blue.")
            }
            Section("Smoothing") {
                Toggle("Smooth colour changes", isOn: model.binding(\.config.smoothing.enabled))
                Group {
                    Picker("Style", selection: model.binding(\.config.smoothing.kind)) {
                        Text("Even").tag(Config.SmoothKind.linear)
                        Text("Fading").tag(Config.SmoothKind.decay)
                    }
                    ValueSlider("Duration", value: model.binding(\.config.smoothing.timeMs), in: 10...2000, step: 10) { "\($0) ms" }
                    if model.settings.config.smoothing.kind == .decay {
                        ValueSlider("Favour newer colours", value: model.binding(\.config.smoothing.decay), in: 1...20, step: 0.5) {
                            $0.formatted(.number.precision(.fractionLength(1)))
                        }
                    }
                }
                .disabled(!model.settings.config.smoothing.enabled)
                ValueSlider("Updates per second", value: model.binding(\.config.smoothing.hz), in: 1...100) { "\($0)" }
                ValueSlider("Delay", value: model.binding(\.config.smoothing.delayMs), in: 0...2000, step: 10) { "\($0) ms" }
            }
        }
    }

    private func calibration(_ name: String, _ path: WritableKeyPath<AppSettings, RGB>) -> some View {
        ColorPicker(name, selection: model.colorBinding(path), supportsOpacity: false)
    }
}
