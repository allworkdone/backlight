import Observation

/// Guided setup. Works on a draft; nothing is saved until it is finished.
@MainActor
@Observable
public final class SetupModel {
    public enum Step: Int, CaseIterable, Sendable { case connect, lights, lineUp, permission }
    public enum BaseColor: String, CaseIterable, Sendable {
        case red, green, blue
        var rgb: RGB {
            switch self {
            case .red: RGB(255, 0, 0)
            case .green: RGB(0, 255, 0)
            case .blue: RGB(0, 0, 255)
            }
        }
        var letter: Character { rawValue.first! }
    }
    public enum LightAnswer: Equatable, Sendable {
        case expected, nothing
        case other(BaseColor)
    }
    public enum Check: Equatable, Sendable {
        case red, power, whichColor, green(first: BaseColor), confirmed, gaveUp
    }

    public var step = Step.connect
    public var draft: AppSettings
    public private(set) var check = Check.red
    /// 0 to 3 are the corners, 4 is the last light.
    public var mark = 0
    /// Shown when the lights could not be lined up.
    public private(set) var problem: String?
    private let original: AppSettings
    private var attempt = 0
    private var askedPower = false

    static let speeds = [1_000_000, 115_200, 500_000, 921_600, 2_000_000]
    static let attempts = speeds.flatMap { s in [PortKind.apple, .wch].map { (speed: s, kind: $0) } }
    /// Port kinds this controller offers; others are skipped.
    public var available: Set<PortKind> = [.apple, .wch]

    public init(settings: AppSettings, resuming: AppSettings? = nil) {
        original = settings
        draft = resuming ?? settings
        draft.source = .screen
        draft.isOn = true
        if resuming != nil {
            step = .permission
            check = .confirmed
        }
    }

    // MARK: Check the lights

    public func beginCheck() {
        check = .red
        attempt = 0
        askedPower = false
        draft.config.device.order = "rgb"
        skipMissing()
        use()
    }

    public func answer(_ a: LightAnswer) {
        switch (check, a) {
        case (.red, .expected):
            check = .confirmed
        case (.red, .other(let c)), (.whichColor, .other(let c)):
            check = c == .red ? .confirmed : .green(first: c)
        case (.green(let first), .other(let second)):
            guard first != second else { return check = .red }
            let third = BaseColor.allCases.first { $0 != first && $0 != second }!
            draft.config.device.order = String([first.letter, second.letter, third.letter])
            check = .confirmed
        case (_, .nothing):
            if !askedPower {
                askedPower = true
                check = .power
            } else {
                attempt += 1
                skipMissing()
                if attempt < Self.attempts.count {
                    check = .red
                    use()
                } else {
                    check = .gaveUp
                }
            }
        default:
            break
        }
    }

    public func pickAnotherColor() { check = .whichColor }
    /// The power was checked: look again before trying anything else.
    public func powerIsOn() { check = .red }

    private func skipMissing() {
        while attempt < Self.attempts.count, !available.contains(Self.attempts[attempt].kind) { attempt += 1 }
    }
    private func use() {
        guard attempt < Self.attempts.count else { return }
        draft.config.device.speed = Self.attempts[attempt].speed
        draft.portKind = Self.attempts[attempt].kind
    }

    // MARK: Line up

    public var position: Int {
        get { draft.marks.values[mark] }
        set { draft.marks.values[mark] = min(max(newValue, 0), draft.config.device.total - 1) }
    }

    public var total: Int {
        get { draft.config.device.total }
        set {
            draft.config.device.total = min(max(newValue, 8), 2000)
            draft.marks.values = draft.marks.values.map { min($0, draft.config.device.total - 1) }
        }
    }

    /// Turns the marks into a layout. Returns false, with a reason, if they make no sense.
    public func applyMarks() -> Bool {
        do {
            var base = draft.config.layout
            if !base.hasManualChanges || draft.marks != original.marks {
                base = try Engine.layout(marks: draft.marks, base: base)
            }
            draft.config.layout = base
            problem = nil
            return true
        } catch {
            problem = "The corners don’t follow the strip in order. Go through each one again."
            return false
        }
    }

    /// Moving the corners would discard lights placed by hand.
    public var replacesManualChanges: Bool {
        original.config.layout.hasManualChanges && draft.marks != original.marks
    }

    // MARK: What the strip shows

    public var pattern: [RGB]? {
        let total = draft.config.device.total
        switch step {
        case .connect:
            return [RGB](repeating: .black, count: total)
        case .lights:
            let color: BaseColor = if case .green = check { .green } else { .red }
            // The order may be known already; show the colour that was asked about.
            return [RGB](repeating: color.rgb, count: total)
        case .lineUp:
            return (0..<total).map { $0 == position ? RGB(255, 255, 255) : .black }
        case .permission:
            return nil
        }
    }
}
