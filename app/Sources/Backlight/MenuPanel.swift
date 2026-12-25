import BacklightKit
import SwiftUI

struct MenuPanel: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Toggle(isOn: Binding { model.settings.isOn } set: { model.setOn($0) }) {
                Text("Backlight").font(.headline).frame(maxWidth: .infinity, alignment: .leading)
            }
            .toggleStyle(.switch)
            .disabled(!model.settings.setupDone)

            if model.settings.setupDone {
                controls
            }
            status
            Divider()
            HStack {
                Button("Settings…") {
                    openSettings()
                    NSApp.activate()
                    dismiss()
                }
                .keyboardShortcut(",")
                Spacer()
                Button("Quit") { NSApp.terminate(nil) }.keyboardShortcut("q")
            }
        }
        .padding(16)
        .frame(width: 300)
    }

    @ViewBuilder private var controls: some View {
        Group {
            Picker("Light source", selection: model.binding(\.source)) {
                Text("Screen").tag(BacklightKit.Source.screen)
                Text("Colour").tag(BacklightKit.Source.color)
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            if model.settings.source == .color {
                ColorPicker("Colour", selection: model.colorBinding(\.fixedColor), supportsOpacity: false)
            }
            LabeledContent("Brightness") {
                Slider(
                    value: Binding {
                        Double(model.settings.config.color.brightness)
                    } set: { v in
                        model.update { $0.config.color.brightness = Int(v.rounded()) }
                    }, in: 0...100
                ) {
                    Text("Brightness")
                }
                .labelsHidden()
            }
        }
        .disabled(!model.settings.isOn)
    }

    private var status: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                    if let advice = model.state.advice {
                        Text(advice).font(.callout).foregroundStyle(.secondary)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: model.state.symbol)
                    .foregroundStyle(model.state == .running ? .green : .secondary)
            }
            .accessibilityElement(children: .combine)

            switch model.state {
            case .needsSetup:
                Button("Set Up…") {
                    openWindow(id: "setup")
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
            case .portBusy(hyperion: true):
                QuitHyperionButton()
            case .needsPermission:
                Button("Open System Settings") { SystemSettings.openScreenRecording() }
            default:
                EmptyView()
            }
        }
    }

    private var title: String {
        guard model.state == .running, model.settings.source == .screen, let d = model.chosenDisplay else {
            return model.state.title
        }
        return "\(d.name) – Connected"
    }
}

struct QuitHyperionButton: View {
    @Environment(AppModel.self) private var model
    @State private var working = false
    @State private var stuck = false

    var body: some View {
        Button("Quit Hyperion") {
            working = true
            Task {
                stuck = await !HyperionConflict.quit()
                working = false
                model.refresh()
            }
        }
        .disabled(working)
        if stuck {
            Text("Hyperion is still running. Quit it from its own menu bar icon.")
                .font(.callout).foregroundStyle(.secondary)
        }
    }
}

enum SystemSettings {
    @MainActor static func openScreenRecording() {
        let link = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        if let url = URL(string: link) { NSWorkspace.shared.open(url) }
    }
}
