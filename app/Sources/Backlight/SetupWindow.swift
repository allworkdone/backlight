import BacklightKit
import SwiftUI

struct SetupWindow: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var confirmReplace = false

    var body: some View {
        VStack(spacing: 0) {
            if let setup = model.setup {
                Group {
                    switch setup.step {
                    case .connect: ConnectStep(setup: setup)
                    case .lights: LightsStep(setup: setup)
                    case .lineUp: LineUpStep(setup: setup)
                    case .permission: PermissionStep(setup: setup)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.horizontal, 32)
                .padding(.top, 24)
                if setup.step == .lights || setup.step == .lineUp, let text = linkProblem {
                    Label(text, systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange).padding(.bottom, 12)
                }
                Divider()
                footer(setup)
            }
        }
        .frame(width: 580, height: 500)
        .onAppear { model.beginSetup() }
        .onDisappear { model.cancelSetup() }
        .alert("Replace the lights you placed by hand?", isPresented: $confirmReplace) {
            Button("Replace", role: .destructive) { lineUpDone() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The corners moved, so positions you set for single lights no longer fit.")
        }
    }

    private func footer(_ setup: SetupModel) -> some View {
        HStack {
            Text("Step \(setup.step.rawValue + 1) of \(SetupModel.Step.allCases.count)")
                .foregroundStyle(.secondary)
            Spacer()
            if setup.step != .connect {
                Button("Back") { go(setup, -1) }
            }
            Button(setup.step == .permission ? "Done" : "Continue") { next(setup) }
                .keyboardShortcut(.defaultAction)
                .disabled(!canContinue(setup))
        }
        .padding(16)
    }

    private var linkProblem: String? {
        switch model.link {
        case .connected: nil
        case .noPort: "The controller is not connected. Check its USB cable."
        case .busy: "Another app is using the lights. Quit it to continue."
        case .error: "The controller is not responding. Unplug its USB cable and plug it back in."
        }
    }

    private func canContinue(_ s: SetupModel) -> Bool {
        switch s.step {
        case .connect: model.controller(for: s.draft) != nil && !model.hyperionRunning
        case .lights: s.check == .confirmed
        case .lineUp: model.displays.contains { $0.id == s.draft.displayKey }
        case .permission: model.screenAllowed
        }
    }

    private func next(_ s: SetupModel) {
        switch s.step {
        case .connect:
            if let c = model.controller(for: s.draft) {
                s.draft.controllerKey = c.id
                s.available = Set(c.ports.keys)
            }
            s.beginCheck()
            go(s, 1)
        case .lights: go(s, 1)
        case .lineUp: s.replacesManualChanges ? confirmReplace = true : lineUpDone()
        case .permission:
            guard model.finishSetup() else { return }
            dismissWindow(id: "setup")
        }
    }

    private func lineUpDone() {
        guard let s = model.setup, s.applyMarks() else { return }
        model.saveSetupDraft()
        go(s, 1)
    }

    private func go(_ s: SetupModel, _ by: Int) {
        guard let step = SetupModel.Step(rawValue: s.step.rawValue + by) else { return }
        s.step = step
        if by < 0, step == .lights { s.beginCheck() }
        model.refresh()
    }
}

/// Heading shared by every step.
private struct StepHeader: View {
    var symbol: String
    var title: String
    var text: String

    var body: some View {
        VStack(spacing: 8) {
            Image(systemName: symbol).font(.system(size: 34)).foregroundStyle(.tint).accessibilityHidden(true)
            Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Text(text).foregroundStyle(.secondary).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct ConnectStep: View {
    @Environment(AppModel.self) private var model
    @Bindable var setup: SetupModel

    var body: some View {
        VStack(spacing: 28) {
            StepHeader(
                symbol: "cable.connector", title: "Connect your lights",
                text: "Plug the controller’s USB cable into this Mac, and its power adapter into the wall.")
            if model.controllers.isEmpty {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Looking for the controller…")
                }
            } else if model.controllers.count > 1 {
                Picker("Controller", selection: $setup.draft.controllerKey) {
                    Text("Choose…").tag(String?.none)
                    ForEach(Array(model.controllers.enumerated()), id: \.element.id) { i, c in
                        Text("Controller \(i + 1)").tag(Optional(c.id))
                    }
                }
                .fixedSize()
            } else {
                Label("Controller found", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
            }
            if model.hyperionRunning {
                GroupBox {
                    VStack(spacing: 10) {
                        Text("Hyperion is running").font(.headline)
                        Text("Quit it to continue. Only one app can control the lights. Hyperion stays installed, so you can go back to it.")
                            .multilineTextAlignment(.center).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        QuitHyperionButton().buttonStyle(.borderedProminent)
                    }
                    .padding(8)
                    .frame(maxWidth: .infinity)
                }
            }
            Spacer(minLength: 0)
        }
    }
}

private struct LightsStep: View {
    @Environment(AppModel.self) private var model
    var setup: SetupModel

    var body: some View {
        VStack(spacing: 28) {
            StepHeader(symbol: symbol, title: title, text: text)
            HStack(spacing: 12) { answers }.controlSize(.large)
            Spacer(minLength: 0)
        }
        .onChange(of: setup.check) { model.refresh() }
    }

    private var symbol: String {
        switch setup.check {
        case .confirmed: "checkmark.circle"
        case .power: "powerplug"
        case .gaveUp: "questionmark.circle"
        default: "light.strip.2"
        }
    }
    private var title: String {
        switch setup.check {
        case .red: "Is the strip red?"
        case .power: "Is the power adapter plugged in and switched on?"
        case .whichColor: "What colour is the strip?"
        case .green: "What colour is it now?"
        case .confirmed: "Your lights work"
        case .gaveUp: "The strip isn’t lighting up"
        }
    }
    private var text: String {
        switch setup.check {
        case .red: "Backlight is trying to turn every light red. This can take a few seconds."
        case .power: "USB runs the controller, but the lights need their own power."
        case .whichColor, .green: "Your answers tell Backlight how this strip is wired."
        case .confirmed: "Next, match the lights to your screen."
        case .gaveUp: "Check that the strip is firmly connected to the controller, then try again."
        }
    }

    @ViewBuilder private var answers: some View {
        switch setup.check {
        case .red:
            Button("Yes") { setup.answer(.expected) }.buttonStyle(.borderedProminent)
            Button("Another Colour") { setup.pickAnotherColor() }
            Button("Nothing Lit") { setup.answer(.nothing) }
        case .power:
            Button("Yes, It’s On") { setup.powerIsOn() }.buttonStyle(.borderedProminent)
        case .whichColor, .green:
            ForEach(SetupModel.BaseColor.allCases, id: \.self) { c in
                Button(c.rawValue.capitalized) { setup.answer(.other(c)) }
            }
            Button("Nothing Lit") { setup.answer(.nothing) }
        case .confirmed:
            Button("Check Again") { setup.beginCheck() }
        case .gaveUp:
            Button("Try Again") { setup.beginCheck() }.buttonStyle(.borderedProminent)
        }
    }
}

private struct LineUpStep: View {
    @Environment(AppModel.self) private var model
    @Bindable var setup: SetupModel
    private let names = ["Top left", "Top right", "Bottom right", "Bottom left", "Last light"]

    var body: some View {
        VStack(spacing: 14) {
            Text(setup.mark == 4 ? "Move the light to the last one before the strip overlaps or ends" : "Move the lit light to this corner")
                .font(.title2.bold()).multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
            Text(setup.mark == 4
                ? "It should sit right beside the light where the strip begins. Extra lights beyond it stay off."
                : "One light on the strip is on. The corners are named as you see them from the front.")
                .foregroundStyle(.secondary).multilineTextAlignment(.center)

            Picker("Corner", selection: $setup.mark) {
                ForEach(names.indices, id: \.self) { Text(names[$0]).tag($0) }
            }
            .pickerStyle(.segmented).labelsHidden()

            MonitorPicture(mark: setup.mark).frame(height: 130)

            HStack {
                Slider(
                    value: Binding { Double(setup.position) } set: { setup.position = Int($0.rounded()) },
                    in: 0...Double(max(setup.total - 1, 1))
                ) {
                    Text("Light")
                }
                .labelsHidden()
                .disabled(setup.total < 2)
                .accessibilityValue("Light \(setup.position + 1) of \(setup.total)")
                Text("Light \(setup.position + 1)").monospacedDigit().frame(width: 70, alignment: .trailing)
                Stepper("Move by one light", value: $setup.position, in: 0...setup.total - 1).labelsHidden()
            }

            HStack(spacing: 24) {
                Picker("Display", selection: $setup.draft.displayKey) {
                    Text("Choose…").tag(String?.none)
                    ForEach(model.displays) { Text($0.name).tag(Optional($0.id)) }
                }
                LabeledContent("Lights on the strip") {
                    TextField("Lights on the strip", value: $setup.total, format: .number)
                        .labelsHidden().frame(width: 60).multilineTextAlignment(.trailing)
                }
                .fixedSize()
            }
            if let problem = setup.problem {
                Label(problem, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            Spacer(minLength: 0)
        }
        .onAppear {
            if model.displays.count == 1, !model.displays.contains(where: { $0.id == setup.draft.displayKey }) {
                setup.draft.displayKey = model.displays[0].id
            }
        }
        .onChange(of: setup.pattern) { model.refresh() }
    }
}

/// A monitor with the corner in question marked.
private struct MonitorPicture: View {
    var mark: Int

    var body: some View {
        RoundedRectangle(cornerRadius: 8)
            .fill(.quaternary)
            .strokeBorder(.secondary, lineWidth: 2)
            .aspectRatio(16 / 9, contentMode: .fit)
            .overlay(alignment: [.topLeading, .topTrailing, .bottomTrailing, .bottomLeading, .center][mark]) {
                if mark < 4 {
                    Circle().fill(.tint).frame(width: 18, height: 18)
                        .offset(x: mark == 0 || mark == 3 ? -9 : 9, y: mark < 2 ? -9 : 9)
                } else {
                    Image(systemName: "point.bottomleft.forward.to.point.topright.scurvepath")
                        .font(.largeTitle).foregroundStyle(.tint)
                }
            }
            .padding(9)
            .accessibilityHidden(true)
    }
}

private struct PermissionStep: View {
    @Environment(AppModel.self) private var model
    var setup: SetupModel

    var body: some View {
        VStack(spacing: 22) {
            if model.screenAllowed {
                StepHeader(
                    symbol: "checkmark.circle", title: "You’re all set",
                    text: "Your lights now follow the screen. Backlight lives in the menu bar.")
                StripPreview(rects: (try? Engine.layout(setup.draft.config.layout)) ?? [], colors: model.previewLEDs)
                    .frame(width: 340, height: 200)
            } else {
                StepHeader(
                    symbol: "rectangle.dashed.badge.record", title: "Allow screen recording",
                    text: "Backlight looks at the edges of your screen to choose colours. Nothing is saved or sent anywhere.")
                Button("Allow Screen Recording") {
                    ScreenCapture.requestAccess()
                    SystemSettings.openScreenRecording()
                }
                .buttonStyle(.borderedProminent).controlSize(.large)
                Text("Turn on Backlight in the list. If macOS asks to quit and reopen the app, agree. You’ll come back to this step.")
                    .font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
            Spacer(minLength: 0)
        }
        .onAppear { model.previewUsers += 1 }
        .onDisappear { model.previewUsers -= 1 }
    }
}
