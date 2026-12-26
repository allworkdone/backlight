import BacklightKit
import ServiceManagement
import SwiftUI

struct SettingsView: View {
    enum Pane: String, CaseIterable { case general, layout, colour, capture, device }
    @State var pane = Pane.general

    var body: some View {
        TabView(selection: $pane) {
            Tab("General", systemImage: "gearshape", value: .general) { GeneralPane() }
            Tab("Layout", systemImage: "rectangle.dashed", value: .layout) { LayoutPane() }
            Tab("Colour", systemImage: "paintpalette", value: .colour) { ColourPane() }
            Tab("Capture", systemImage: "display", value: .capture) { CapturePane() }
            Tab("Device", systemImage: "cable.connector", value: .device) { DevicePane() }
        }
        .frame(width: 680, height: 640)
    }
}

/// A form with an inline error and Restore Defaults.
struct PaneForm<Content: View>: View {
    @Environment(AppModel.self) private var model
    var restore: ((inout AppSettings) -> Void)?
    @ViewBuilder var content: Content

    var body: some View {
        Form {
            if let text = model.rejected {
                Label(text, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            content
            if let restore {
                Section {
                    HStack {
                        Spacer()
                        Button("Restore Defaults") { model.update(restore) }
                    }
                }
            }
        }
        .formStyle(.grouped)
    }
}

/// A slider with its value beside it.
struct ValueSlider: View {
    var title: String
    @Binding var value: Double
    var range: ClosedRange<Double>
    var step: Double
    var text: (Double) -> String

    init(_ title: String, value: Binding<Double>, in range: ClosedRange<Double>, step: Double, text: @escaping (Double) -> String) {
        (self.title, _value, self.range, self.step, self.text) = (title, value, range, step, text)
    }

    /// For whole numbers.
    init(_ title: String, value: Binding<Int>, in range: ClosedRange<Int>, step: Int = 1, text: @escaping (Int) -> String) {
        self.init(
            title, value: Binding { Double(value.wrappedValue) } set: { value.wrappedValue = Int($0.rounded()) },
            in: Double(range.lowerBound)...Double(range.upperBound), step: Double(step), text: { text(Int($0.rounded())) })
    }

    var body: some View {
        LabeledContent(title) {
            HStack {
                // Rounded here rather than with `step:`, which would draw a tick for every value.
                Slider(value: Binding { value } set: { value = min(max(($0 / step).rounded() * step, range.lowerBound), range.upperBound) }, in: range) {
                    Text(title)
                }
                .labelsHidden()
                .accessibilityValue(text(value))
                .accessibilityAdjustableAction { d in
                    let v = value + (d == .increment ? step : -step)
                    value = min(max(v, range.lowerBound), range.upperBound)
                }
                Text(text(value)).monospacedDigit().foregroundStyle(.secondary).frame(width: 64, alignment: .trailing)
            }
            .frame(width: 320)
        }
    }
}

struct NumberField: View {
    var title: String
    @Binding var value: Int
    var range: ClosedRange<Int>

    init(_ title: String, value: Binding<Int>, in range: ClosedRange<Int>) {
        (self.title, _value, self.range) = (title, value, range)
    }

    var body: some View {
        LabeledContent(title) {
            HStack(spacing: 4) {
                CommitField(title, value: Double(value)) {
                    value = min(max(Int($0.rounded().clamped(to: -1e9...1e9)), range.lowerBound), range.upperBound)
                }
                    .multilineTextAlignment(.trailing).frame(width: 90)
                Stepper(title, value: $value, in: range).labelsHidden()
            }
        }
    }
}

func percent(_ v: Double) -> String { v.formatted(.percent.precision(.fractionLength(0...1))) }

private struct GeneralPane: View {
    @Environment(AppModel.self) private var model
    @Environment(Updater.self) private var updater
    @Environment(\.openWindow) private var openWindow
    @State private var atLogin = SMAppService.mainApp.status == .enabled
    @State private var loginProblem: String?

    var body: some View {
        PaneForm {
            Section {
                Toggle("Start at login", isOn: Binding { atLogin } set: { setLogin($0) })
                if let loginProblem { Text(loginProblem).foregroundStyle(.secondary) }
            }
            Section {
                Picker("Display with the lights", selection: model.binding(\.displayKey)) {
                    if model.chosenDisplay == nil {
                        Text(model.settings.displayKey == nil ? "Choose…" : "Not connected").tag(model.settings.displayKey)
                    }
                    ForEach(model.displays) { Text($0.name).tag(Optional($0.id)) }
                }
                LabeledContent("Status") { Label(model.state.title, systemImage: model.state.symbol) }
            }
            Section {
                Toggle("Check for updates automatically", isOn: Binding { updater.isAutomatic } set: { updater.isAutomatic = $0 })
                LabeledContent("Version \(Updater.current)") {
                    Button("Check Now") { Task { await updater.check() } }
                        .disabled(updater.state == .checking || updater.state == .installing)
                }
                UpdateStatus()
            }
            Section {
                LabeledContent("Setup") { Button("Run Setup Again…") { openWindow(id: "setup") } }
            } footer: {
                Text("Your current settings stay in place until setup is finished.")
            }
        }
    }

    private func setLogin(_ on: Bool) {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            loginProblem = nil
        } catch {
            loginProblem = "macOS did not allow this change. Check Login Items in System Settings."
        }
        atLogin = SMAppService.mainApp.status == .enabled
    }
}
