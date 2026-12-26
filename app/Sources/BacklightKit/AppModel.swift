import AppKit
import Observation

public enum AppState: Equatable, Sendable {
    case needsSetup, off, running, notConnected
    case portBusy(hyperion: Bool)
    case displayMissing, needsPermission, captureFailed, failed
    /// Waiting for a display or a recording that is expected any moment.
    case starting

    public struct Inputs {
        public var setupDone = true
        public var isOn = true
        public var source = Source.screen
        public var hasController = true
        public var hyperionRunning = false
        public var engine = EngineStatus.connected
        public var allowed = true
        public var hasDisplay = true
        public var captureFailed = false
        /// Whether trouble with the display or the recording has lasted long enough to report.
        public var settled = true
        public init() {}
    }

    public static func resolve(_ i: Inputs) -> AppState {
        if !i.setupDone { return .needsSetup }
        if !i.isOn { return .off }
        if !i.hasController { return .notConnected }
        if i.hyperionRunning { return .portBusy(hyperion: true) }
        if i.engine == .busy { return .portBusy(hyperion: false) }
        if i.engine == .error { return .failed }
        if i.source == .screen || i.source == .music {
            if !i.settled, !i.allowed || !i.hasDisplay || i.captureFailed { return .starting }
            if !i.allowed { return .needsPermission }
            if !i.hasDisplay { return .displayMissing }
            if i.captureFailed { return .captureFailed }
        }
        return .running
    }
}

/// Tells trouble that lasts from the few seconds macOS needs after a display is connected or woken.
struct Trouble {
    private var since: ContinuousClock.Instant?

    mutating func hasLasted(_ present: Bool, now: ContinuousClock.Instant = .now) -> Bool {
        guard present else { since = nil; return false }
        let start = since ?? now
        since = start
        return now - start >= .seconds(5)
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
    /// The connection to the controller, also during setup.
    public private(set) var link = EngineStatus.noPort
    /// Why the last change was not accepted.
    public private(set) var rejected: String?
    public private(set) var setup: SetupModel?

    @ObservationIgnored public var isQuitting = false
    /// Views that show live colours raise this while visible.
    @ObservationIgnored public var previewUsers = 0 {
        didSet { if oldValue == 0, previewUsers > 0 { showPreview() } }
    }
    @ObservationIgnored private let store: SettingsStore
    @ObservationIgnored private var engine: Engine?
    @ObservationIgnored private let finder = ControllerFinder()
    @ObservationIgnored private let capture = ScreenCapture()
    @ObservationIgnored private var captureFailed = false
    @ObservationIgnored private var trouble = Trouble()
    @ObservationIgnored private var captured: Recording?
    @ObservationIgnored private var captureTask: Task<Void, Never>?
    @ObservationIgnored private var pauses: Set<Pause> = []
    @ObservationIgnored private var testing: [RGB]?
    @ObservationIgnored private var applied: Config?

    enum Pause { case sleep, screens, lock }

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
            self?.captureFailed = true
            Task {
                try? await Task.sleep(for: .seconds(2))
                self?.refresh()
            }
        }
        observe(.default, NSApplication.didChangeScreenParametersNotification) { _ in }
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
            while let self {
                self.refresh()
                // The slack lets macOS combine this with other work and save power.
                try? await Task.sleep(for: .seconds(1), tolerance: .milliseconds(200))
            }
        }
    }

    private func showPreview() {
        Task { [weak self] in
            while let self, self.previewUsers > 0 {
                self.set(\.previewLEDs, self.currentLEDs)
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
        // Capture may still hold the engine, so stopping cannot wait for it to be released.
        engine?.stop()
        engine = nil
    }

    func setPaused(_ reason: Pause, _ on: Bool) {
        if on { pauses.insert(reason) } else { pauses.remove(reason) }
        refresh()
    }

    // MARK: Changes

    public func setOn(_ on: Bool) { update { $0.isOn = on } }

    /// Applies a change if the engine accepts it.
    @discardableResult
    public func update(_ change: (inout AppSettings) -> Void) -> Bool {
        var next = settings
        change(&next)
        guard next != settings else { return true }
        if next.config != settings.config {
            do {
                try Engine.check(next.config)
                try engine?.apply(engineConfig(next.config))
                applied = engineConfig(next.config)
            } catch {
                rejected = "That value can’t be used, so the previous setting was kept."
                return false
            }
        }
        rejected = nil
        settings = next
        store.settings = next
        refresh()
        return true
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

    /// Returns false, and keeps setup open, if the result cannot be used.
    @discardableResult
    public func finishSetup() -> Bool {
        guard let s = setup else { return false }
        let saved = update {
            $0 = s.draft
            $0.setupDone = true
            $0.isOn = true
        }
        guard saved else { return false }
        store.setupDraft = nil
        setup = nil
        refresh()
        return true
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
        // Read every time: the list can still be incomplete when macOS announces a change.
        set(\.displays, Display.all())

        var config = engineConfig(s.config)
        // Until the corners are set, the old layout may not fit the strip being set up.
        if let setup, setup.step != .permission { config.layout = .placeholder }
        if applied != config, (try? engine.apply(config)) != nil { applied = config }

        let controller = controller(for: s)
        let ready = setup != nil || settings.setupDone
        let chosen = displays.first { $0.id == s.displayKey }
        // Sound does not belong to a display, so any will do.
        let display = s.source == .music ? chosen ?? displays.first : chosen
        engine.setPort(ready && !hyperionRunning ? controller?.path(preferring: s.portKind) : nil)

        var i = AppState.Inputs()
        i.setupDone = settings.setupDone
        i.isOn = s.isOn
        i.source = s.source
        i.hasController = controller != nil
        i.hyperionRunning = hyperionRunning
        set(\.link, engine.status)
        i.engine = link
        i.allowed = screenAllowed
        i.hasDisplay = display != nil
        i.captureFailed = captureFailed

        // Finishing setup shows the live picture before anything is saved.
        let live = setup.map { $0.step == .permission } ?? (ready && s.isOn)
        let awake = pauses.isEmpty
        i.settled = trouble.hasLasted(live && awake && (!i.allowed || !i.hasDisplay || captureFailed))
        set(\.state, AppState.resolve(i))
        engine.test(awake ? setup?.pattern ?? testing : nil)
        let recording: Recording? = display.flatMap {
            guard live, awake, screenAllowed else { return nil }
            return switch s.source {
            case .screen: .picture($0, s.config.capture)
            case .music: .sound($0)
            case .color, .effect: nil
            }
        }
        let mode: EngineMode = switch s.source {
        case _ where !live || !awake: .off
        case .color: .color(s.fixedColor)
        case .effect: .effect
        case .screen: recording != nil && !captureFailed ? .screen : .off
        case .music: recording != nil && !captureFailed ? .music : .off
        }
        engine.setMode(mode)
        record(recording)
    }

    private func set<T: Equatable>(_ path: ReferenceWritableKeyPath<AppModel, T>, _ value: T) {
        if self[keyPath: path] != value { self[keyPath: path] = value }
    }

    private func record(_ key: Recording?) {
        guard key != captured, let engine else { return }
        captured = key
        let previous = captureTask
        captureTask = Task { [weak self, capture] in
            await previous?.value
            guard let self, self.captured == key else { return }
            guard let key else {
                // Nothing to record, so an earlier failure no longer matters.
                self.captureFailed = false
                return await capture.stop()
            }
            do {
                try await capture.start(key, into: engine)
                self.captureFailed = false
            } catch {
                // The display may have gone while this was starting.
                guard self.captured == key else { return }
                self.captureFailed = true
                try? await Task.sleep(for: .seconds(2))
                if self.captured == key { self.captured = nil }
            }
        }
    }

    var currentLEDs: [RGB] { engine?.leds ?? [] }
}
