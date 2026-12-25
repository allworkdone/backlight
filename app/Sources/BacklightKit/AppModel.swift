import AppKit
import Observation

public enum AppState: Equatable, Sendable {
    case needsSetup, off, running, notConnected
    case portBusy(hyperion: Bool)
    case displayMissing, needsPermission, failed

    public struct Inputs {
        public var setupDone = true
        public var isOn = true
        public var source = Source.screen
        public var hasController = true
        public var hyperionRunning = false
        public var engine = EngineStatus.connected
        public var allowed = true
        public var hasDisplay = true
        public init() {}
    }

    public static func resolve(_ i: Inputs) -> AppState {
        if !i.setupDone { return .needsSetup }
        if !i.isOn { return .off }
        if !i.hasController { return .notConnected }
        if i.hyperionRunning { return .portBusy(hyperion: true) }
        if i.engine == .busy { return .portBusy(hyperion: false) }
        if i.engine == .error { return .failed }
        if i.source == .screen {
            if !i.allowed { return .needsPermission }
            if !i.hasDisplay { return .displayMissing }
        }
        return .running
    }
}

/// Ties settings, controller, capture and engine together.
@MainActor
@Observable
public final class AppModel {
    public private(set) var settings: AppSettings
    public private(set) var state = AppState.off
    public private(set) var controllers: [Controller] = []
    public private(set) var displays: [Display] = []
    public private(set) var hyperionRunning = false
    public private(set) var screenAllowed = false
    public private(set) var previewLEDs: [RGB] = []
    /// Why the last change was not accepted.
    public private(set) var rejected: String?
    public private(set) var setup: SetupModel?

    @ObservationIgnored public var isQuitting = false
    /// Views that show live colours raise this while visible.
    @ObservationIgnored public var previewUsers = 0
    @ObservationIgnored private let store: SettingsStore
    @ObservationIgnored private var engine: Engine?
    @ObservationIgnored private let finder = ControllerFinder()
    @ObservationIgnored private let capture = ScreenCapture()
    @ObservationIgnored private var captured: CaptureKey?
    @ObservationIgnored private var captureTask: Task<Void, Never>?
    @ObservationIgnored private var pauses: Set<Pause> = []
    @ObservationIgnored private var testing: [RGB]?
    @ObservationIgnored private var applied: Config?

    enum Pause { case sleep, screens, lock }
    private struct CaptureKey: Equatable {
        var display: Display
        var capture: Config.Capture
    }

    public init(store: SettingsStore = SettingsStore()) {
        self.store = store
        settings = store.settings
        engine = Engine()
    }

    // MARK: Life cycle

    public func start() {
        finder.onChange = { [weak self] in
            self?.controllers = $0
            self?.refresh()
        }
        finder.start()
        capture.onStop = { [weak self] in
            self?.captured = nil
            Task {
                try? await Task.sleep(for: .seconds(2))
                self?.refresh()
            }
        }
        displays = Display.all()
        observe(.default, NSApplication.didChangeScreenParametersNotification) { $0.displays = Display.all() }
        let w = NSWorkspace.shared.notificationCenter
        observe(w, NSWorkspace.didLaunchApplicationNotification) { _ in }
        observe(w, NSWorkspace.didTerminateApplicationNotification) { _ in }
        observe(w, NSWorkspace.willSleepNotification) { $0.pauses.insert(.sleep) }
        observe(w, NSWorkspace.didWakeNotification) { $0.pauses.remove(.sleep) }
        observe(w, NSWorkspace.screensDidSleepNotification) { $0.pauses.insert(.screens) }
        observe(w, NSWorkspace.screensDidWakeNotification) { $0.pauses.remove(.screens) }
        let d = DistributedNotificationCenter.default()
        observe(d, Notification.Name("com.apple.screenIsLocked")) { $0.pauses.insert(.lock) }
        observe(d, Notification.Name("com.apple.screenIsUnlocked")) { $0.pauses.remove(.lock) }
        if store.setupDraft != nil { beginSetup() }
        refresh()
        Task { [weak self] in
            var beat = 0
            while let self {
                if self.previewUsers > 0 { self.updatePreview() }
                if beat % 10 == 0 { self.refresh() }
                beat += 1
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
    }

    private func observe(_ center: NotificationCenter, _ name: Notification.Name, _ change: @escaping @MainActor (AppModel) -> Void) {
        center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                change(self)
                self.refresh()
            }
        }
    }

    /// Turns the strip off and lets go of the controller.
    public func shutdown() {
        engine = nil
    }

    func setPaused(_ reason: Pause, _ on: Bool) {
        if on { pauses.insert(reason) } else { pauses.remove(reason) }
        refresh()
    }

    // MARK: Changes

    public func setOn(_ on: Bool) { update { $0.isOn = on } }

    /// Applies a change if the engine accepts it.
    public func update(_ change: (inout AppSettings) -> Void) {
        var next = settings
        change(&next)
        guard next != settings else { return }
        if next.config != settings.config {
            do {
                _ = try Engine.layout(next.config.layout)
                try engine?.apply(engineConfig(next.config))
                applied = engineConfig(next.config)
            } catch {
                rejected = "That value can’t be used, so the previous setting was kept."
                return
            }
        }
        rejected = nil
        settings = next
        store.settings = next
        refresh()
    }

    /// Lights exactly these colours on the strip until called with `nil`.
    public func test(_ leds: [RGB]?) {
        testing = leds
        refresh()
    }

    public func beginSetup() {
        guard setup == nil else { return }
        setup = SetupModel(settings: settings, resuming: store.setupDraft)
        refresh()
    }

    public func finishSetup() {
        guard let s = setup else { return }
        store.setupDraft = nil
        setup = nil
        update {
            $0 = s.draft
            $0.setupDone = true
            $0.isOn = true
        }
        refresh()
    }

    public func cancelSetup() {
        // macOS restarts the app for the screen permission; setup carries on afterwards.
        guard !isQuitting else { return }
        store.setupDraft = nil
        setup = nil
        refresh()
    }

    public func saveSetupDraft() { store.setupDraft = setup?.draft }

    // MARK: Keeping everything in step

    private func engineConfig(_ c: Config) -> Config {
        guard ControllerFinder.fakePort != nil else { return c }
        var c = c
        c.device.speed = 0  // A pseudo-terminal has no speed.
        return c
    }

    public func controller(for s: AppSettings) -> Controller? {
        controllers.first { $0.id == s.controllerKey } ?? (controllers.count == 1 ? controllers.first : nil)
    }

    public func refresh() {
        guard let engine else { return }
        let s = setup?.draft ?? settings
        set(\.hyperionRunning, HyperionConflict.isRunning)
        if !screenAllowed { set(\.screenAllowed, ScreenCapture.isAllowed) }

        let config = engineConfig(s.config)
        if applied != config, (try? engine.apply(config)) != nil { applied = config }

        let controller = controller(for: s)
        let ready = setup != nil || settings.setupDone
        let display = displays.first { $0.id == s.displayKey }
        engine.setPort(ready && !hyperionRunning ? controller?.path(preferring: s.portKind) : nil)

        var i = AppState.Inputs()
        i.setupDone = settings.setupDone
        i.isOn = s.isOn
        i.source = s.source
        i.hasController = controller != nil
        i.hyperionRunning = hyperionRunning
        i.engine = engine.status
        i.allowed = screenAllowed
        i.hasDisplay = display != nil
        set(\.state, AppState.resolve(i))

        // Finishing setup shows the live picture before anything is saved.
        let live = setup.map { $0.step == .permission } ?? (ready && s.isOn)
        let awake = pauses.isEmpty
        engine.test(awake ? setup?.pattern ?? testing : nil)
        let follow = live && awake && s.source == .screen && screenAllowed
        if live && awake && s.source == .color {
            engine.setMode(.color(s.fixedColor))
        } else {
            engine.setMode(follow && display != nil ? .screen : .off)
        }
        follow ? capture(display, s.config.capture) : capture(nil, s.config.capture)
    }

    private func set<T: Equatable>(_ path: ReferenceWritableKeyPath<AppModel, T>, _ value: T) {
        if self[keyPath: path] != value { self[keyPath: path] = value }
    }

    private func capture(_ display: Display?, _ config: Config.Capture) {
        let key = display.map { CaptureKey(display: $0, capture: config) }
        guard key != captured, let engine else { return }
        captured = key
        let previous = captureTask
        captureTask = Task { [weak self, capture] in
            await previous?.value
            guard let self, self.captured == key else { return }
            guard let key else { return await capture.stop() }
            do {
                try await capture.start(display: key.display, capture: key.capture) { engine.push($0) }
            } catch {
                try? await Task.sleep(for: .seconds(2))
                if self.captured == key { self.captured = nil }
            }
        }
    }

    var currentLEDs: [RGB] { engine?.leds ?? [] }
    private func updatePreview() { set(\.previewLEDs, currentLEDs) }
}
