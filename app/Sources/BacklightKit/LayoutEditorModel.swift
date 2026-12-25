import Observation

/// Edits where single lights look, on top of the generated layout.
@MainActor
@Observable
public final class LayoutEditorModel {
    public enum Edge: Sendable { case left, right, top, bottom }

    public private(set) var layout: Config.Layout
    public private(set) var selection: Set<Int> = []
    /// A layout change waiting for the user to agree to lose manual changes.
    public private(set) var pending: Config.Layout?
    private var anchor = 0
    private var undoStack: [Config.Layout] = []
    private var redoStack: [Config.Layout] = []
    private var inGesture = false
    /// Why the last change was refused.
    public private(set) var problem: String?
    /// Returns false to refuse a layout.
    @ObservationIgnored public var onChange: ((Config.Layout) -> Bool)?

    static let minimum = 0.005

    public init(layout: Config.Layout) { self.layout = layout }

    /// Follows changes made elsewhere, such as Restore Defaults.
    public func sync(_ new: Config.Layout) {
        guard new != layout else { return }
        layout = new
        selection = selection.filter { $0 < count }
        (undoStack, redoStack) = ([], [])
    }

    // MARK: Reading

    public var rects: [LEDRect?] { (try? Engine.layout(layout)) ?? [] }
    public var count: Int { rects.count }

    /// Position of a light, including lights that are switched off.
    public func rect(_ led: Int) -> LEDRect? {
        var l = layout
        l.off = []
        guard let all = try? Engine.layout(l), all.indices.contains(led) else { return nil }
        return all[led]
    }

    // MARK: Selecting

    public func select(_ led: Int?, extending: Bool = false) {
        guard let led, (0..<count).contains(led) else { return selection = [] }
        if extending, !selection.isEmpty {
            selection.formUnion(min(anchor, led)...max(anchor, led))
        } else {
            selection = [led]
            anchor = led
        }
    }

    /// Moves the selection along the strip, wrapping at the ends.
    public func step(_ by: Int, extending: Bool = false) {
        guard count > 0 else { return }
        guard let from = by > 0 ? selection.max() : selection.min() else { return select(0) }
        select(((from + by) % count + count) % count, extending: extending)
    }

    // MARK: Editing

    public func beginGesture() {
        undoStack.append(layout)
        redoStack = []
        inGesture = true
    }
    public func endGesture() {
        inGesture = false
        if undoStack.last == layout { undoStack.removeLast() }
    }

    public func move(dh: Double, dv: Double) {
        edit { r in
            let h = min(max(dh, -r.hmin), 1 - r.hmax), v = min(max(dv, -r.vmin), 1 - r.vmax)
            r = LEDRect(hmin: r.hmin + h, hmax: r.hmax + h, vmin: r.vmin + v, vmax: r.vmax + v)
        }
    }

    public func resize(_ edge: Edge, by d: Double) {
        edit { r in
            switch edge {
            case .left: r.hmin = min(max(r.hmin + d, 0), r.hmax - Self.minimum)
            case .right: r.hmax = max(min(r.hmax + d, 1), r.hmin + Self.minimum)
            case .top: r.vmin = min(max(r.vmin + d, 0), r.vmax - Self.minimum)
            case .bottom: r.vmax = max(min(r.vmax + d, 1), r.vmin + Self.minimum)
            }
        }
    }

    /// Puts one edge of every selected light at an exact place.
    public func setEdge(_ edge: Edge, to v: Double) {
        edit { r in
            switch edge {
            case .left: r.hmin = min(max(v, 0), r.hmax - Self.minimum)
            case .right: r.hmax = max(min(v, 1), r.hmin + Self.minimum)
            case .top: r.vmin = min(max(v, 0), r.vmax - Self.minimum)
            case .bottom: r.vmax = max(min(v, 1), r.vmin + Self.minimum)
            }
        }
    }

    public var selectionIsOff: Bool { !selection.isEmpty && selection.allSatisfy(layout.off.contains) }

    public func toggleOff() {
        let turnOn = selectionIsOff
        var l = layout
        l.off.removeAll(where: selection.contains)
        if !turnOn { l.off = (l.off + selection).sorted() }
        commit(l)
    }

    public func resetSelection() {
        var l = layout
        selection.forEach { l.overrides[$0] = nil }
        l.off.removeAll(where: selection.contains)
        commit(l)
    }

    public func resetAll() { commit(cleared(layout)) }

    private func edit(_ change: (inout LEDRect) -> Void) {
        var l = layout
        for led in selection {
            guard var r = rect(led) else { continue }
            let before = r
            change(&r)
            r = LEDRect(hmin: round4(r.hmin), hmax: round4(r.hmax), vmin: round4(r.vmin), vmax: round4(r.vmax))
            if r != before { l.overrides[led] = r }
        }
        commit(l)
    }
    private func round4(_ v: Double) -> Double { (v * 10_000).rounded() / 10_000 }

    // MARK: Changing the generated layout

    /// Returns true if the change is waiting for `confirmPending`.
    @discardableResult
    public func changeLayout(_ change: (inout Config.Layout) -> Void) -> Bool {
        var l = layout
        change(&l)
        guard layout.hasManualChanges, renumbers(l) || !l.hasManualChanges else {
            commit(l)
            return false
        }
        pending = l
        return true
    }
    public func confirmPending() {
        if let p = pending { commit(cleared(p)) }
        pending = nil
    }
    public func cancelPending() { pending = nil }

    /// True if light numbers would end up somewhere else on the screen.
    private func renumbers(_ l: Config.Layout) -> Bool {
        func shape(_ l: Config.Layout) -> [Int] {
            [l.top, l.bottom, l.left, l.right, l.gapLen, l.gapPos, l.position, l.reverse ? 1 : 0]
        }
        return shape(l) != shape(layout) || l.corners != layout.corners
    }
    private func cleared(_ l: Config.Layout) -> Config.Layout {
        var l = l
        l.off = []
        l.overrides = [:]
        return l
    }

    // MARK: Undo

    public var canUndo: Bool { !undoStack.isEmpty }
    public var canRedo: Bool { !redoStack.isEmpty }

    public func undo() {
        guard let l = undoStack.last else { return }
        let now = layout
        guard replace(l) else { return }
        undoStack.removeLast()
        redoStack.append(now)
    }
    public func redo() {
        guard let l = redoStack.last else { return }
        let now = layout
        guard replace(l) else { return }
        redoStack.removeLast()
        undoStack.append(now)
    }

    private func commit(_ l: Config.Layout) {
        let before = layout
        guard l != before, replace(l), !inGesture else { return }
        undoStack.append(before)
        redoStack = []
    }

    /// Shows a layout only if it was accepted, so the picture always matches the strip.
    private func replace(_ l: Config.Layout) -> Bool {
        guard (try? Engine.layout(l)) != nil, onChange?(l) != false else {
            problem = "That doesn’t fit this strip. Check the number of lights under Device."
            return false
        }
        problem = nil
        layout = l
        selection = selection.filter { $0 < count }
        return true
    }
}
