import BacklightKit
import SwiftUI

struct CapturePane: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        PaneForm(restore: {
            $0.config.capture = Config.Capture()
            $0.config.bars = Config.Bars()
        }) {
            Section {
                ValueSlider("Pictures per second", value: model.binding(\.config.capture.fps), in: 1...60) { "\($0)" }
                Picker("Detail", selection: model.binding(\.config.capture.width)) {
                    Text("Low").tag(160)
                    Text("Normal").tag(320)
                    Text("High").tag(640)
                    Text("Highest").tag(1280)
                }
            } header: {
                Text("Screen")
            } footer: {
                Text("Higher values react faster and more precisely, and use more power.")
            }
            Section("Ignore the edges") {
                crop("Left", \.config.capture.crop.left)
                crop("Right", \.config.capture.crop.right)
                crop("Top", \.config.capture.crop.top)
                crop("Bottom", \.config.capture.crop.bottom)
            }
            Section {
                Toggle("Skip black bars around films", isOn: model.binding(\.config.bars.enabled))
                Group {
                    Picker("Look for", selection: model.binding(\.config.bars.mode)) {
                        Text("Bars on any side").tag(Config.BarMode.default)
                        Text("Bars above and below only").tag(Config.BarMode.letterbox)
                        Text("Bars, ignoring on-screen menus").tag(Config.BarMode.osd)
                        Text("From the top left corner").tag(Config.BarMode.classic)
                    }
                    ValueSlider("Counts as black up to", value: model.binding(\.config.bars.threshold), in: 0...0.5, step: 0.01, text: percent)
                    NumberField("Updates before bars are skipped", value: model.binding(\.config.bars.holdFrames), in: 1...1000)
                    NumberField("Odd updates to ignore", value: model.binding(\.config.bars.maxInconsistent), in: 0...100)
                    NumberField("Extra pixels to skip", value: model.binding(\.config.bars.blur), in: 0...20)
                    Toggle("Keep lights in place along their edge", isOn: model.binding(\.config.bars.keepAxis))
                }
                .disabled(!model.settings.config.bars.enabled)
            } header: {
                Text("Black bars")
            }
        }
    }

    private func crop(_ name: String, _ path: WritableKeyPath<AppSettings, Double>) -> some View {
        ValueSlider(name, value: model.binding(path), in: 0...0.45, step: 0.005, text: percent)
    }
}
