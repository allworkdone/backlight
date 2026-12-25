import BacklightKit
import SwiftUI

struct DevicePane: View {
    @Environment(AppModel.self) private var model
    private let speeds = [115_200, 230_400, 460_800, 500_000, 921_600, 1_000_000, 1_500_000, 2_000_000]

    var body: some View {
        let controller = model.controller(for: model.settings)
        PaneForm(restore: {
            $0.config.device = Config.Device()
            $0.portKind = .apple
        }) {
            Section {
                if model.controllers.count > 1 {
                    Picker("Controller", selection: model.binding(\.controllerKey)) {
                        ForEach(Array(model.controllers.enumerated()), id: \.element.id) { i, c in
                            Text("Controller \(i + 1)").tag(Optional(c.id))
                        }
                    }
                }
                Picker("Driver", selection: model.binding(\.portKind)) {
                    Text("Built into macOS").tag(PortKind.apple)
                    Text("From the controller’s maker").tag(PortKind.wch)
                }
                LabeledContent("Port", value: controller?.path(preferring: model.settings.portKind) ?? "Not connected")
                Picker("Speed", selection: model.binding(\.config.device.speed)) {
                    ForEach(Set(speeds + [model.settings.config.device.speed]).sorted(), id: \.self) {
                        Text("\($0.formatted()) baud").tag($0)
                    }
                }
            } header: {
                Text("Connection")
            } footer: {
                Text("Setup finds these for you. A wrong speed leaves the strip dark.")
            }
            Section("Strip") {
                NumberField("Lights on the strip", value: model.binding(\.config.device.total), in: 1...2000)
                Picker("Colour order", selection: model.binding(\.config.device.order)) {
                    ForEach(["rgb", "rbg", "grb", "gbr", "brg", "bgr"], id: \.self) { Text($0.uppercased()).tag($0) }
                }
            }
            Section("Timing") {
                ValueSlider("Repeat at least every", value: model.binding(\.config.device.rewriteMs), in: 100...10_000, step: 100) { "\($0) ms" }
                ValueSlider("Wait between updates", value: model.binding(\.config.device.latchMs), in: 0...200, step: 5) { "\($0) ms" }
            }
        }
    }
}
