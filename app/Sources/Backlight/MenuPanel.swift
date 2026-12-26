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
            UpdateOffer()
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
                Text("Effect").tag(BacklightKit.Source.effect)
                Text("Music").tag(BacklightKit.Source.music)
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            if model.settings.source == .color {
                ColourControl(color: model.binding(\.fixedColor))
            }
            if model.settings.source == .effect {
                EffectControls()
            }
            if model.settings.source == .music {
                MusicControls()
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
            case .displayMissing:
                ForEach(model.displays) { display in
                    Button("Use \(display.name)") { model.update { $0.displayKey = display.id } }
                }
            case .needsPermission, .captureFailed:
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

private struct EffectControls: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let effect = model.settings.config.effect
        Picker("Effect", selection: Binding {
            effect.kind
        } set: { kind in
            // A colour chosen for one effect rarely suits the next.
            model.update { $0.config.effect.kind = kind; $0.config.effect.color = nil }
        }) {
            ForEach(EffectKind.Group.allCases, id: \.self) { group in
                Section(group.rawValue) {
                    ForEach(EffectKind.allCases.filter { $0.group == group }, id: \.self) { Text($0.title).tag($0) }
                }
            }
        }
        LabeledContent("Speed") {
            Slider(value: model.binding(\.config.effect.speed), in: 0.1...5) { Text("Speed") }
                .labelsHidden()
                .accessibilityValue("\(effect.speed.formatted(.number.precision(.fractionLength(1)))) times")
        }
        if let color = effect.kind.defaultColor {
            ColourControl(color: Binding {
                effect.color ?? color
            } set: { c in
                model.update { $0.config.effect.color = c }
            })
            if effect.color != nil {
                Button("Reset Colour") { model.update { $0.config.effect.color = nil } }
            }
        }
        if effect.kind.group == .flashing { FlashingWarning(what: "effect") }
    }
}

private struct FlashingWarning: View {
    let what: String
    var body: some View {
        Label("This \(what) flashes. Avoid it around anyone sensitive to flashing lights.", systemImage: "exclamationmark.triangle")
            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

private struct MusicControls: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let music = model.settings.config.music
        Picker("Style", selection: model.binding(\.config.music.style)) {
            Text("Spectrum").tag(Config.MusicStyle.spectrum)
            Text("Pulse").tag(Config.MusicStyle.pulse)
            Text("Level").tag(Config.MusicStyle.level)
        }
        LabeledContent("Sensitivity") {
            Slider(value: model.binding(\.config.music.sensitivity), in: 0.2...3) { Text("Sensitivity") }
                .labelsHidden()
                .accessibilityValue("\(music.sensitivity.formatted(.number.precision(.fractionLength(1)))) times")
        }
        Toggle("Use one colour", isOn: Binding {
            music.color != nil
        } set: { on in
            model.update { $0.config.music.color = on ? RGB(0, 120, 255) : nil }
        })
        if let color = music.color {
            ColourControl(color: Binding {
                color
            } set: { c in
                model.update { $0.config.music.color = c }
            })
        }
        Text("Follows the sound playing on this Mac. The lights go dark when it is quiet.")
            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        if music.style == .pulse { FlashingWarning(what: "style") }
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
