import Testing

@testable import BacklightKit

@MainActor @Suite struct SetupTests {
    func model(_ change: (inout AppSettings) -> Void = { _ in }) -> SetupModel {
        var s = AppSettings()
        change(&s)
        let m = SetupModel(settings: s)
        m.step = .lights
        m.beginCheck()
        return m
    }

    @Test func nothingLitAsksPowerThenTriesEverything() {
        let m = model()
        m.answer(.nothing)
        #expect(m.check == .power && m.draft.config.device.speed == 1_000_000)
        m.powerIsOn()
        var tried = [[m.draft.config.device.speed, m.draft.portKind == .apple ? 0 : 1]]
        while true {
            m.answer(.nothing)
            if m.check == .gaveUp { break }
            tried.append([m.draft.config.device.speed, m.draft.portKind == .apple ? 0 : 1])
        }
        #expect(tried == [1_000_000, 115_200, 500_000, 921_600, 2_000_000].flatMap { [[$0, 0], [$0, 1]] })
        m.beginCheck()
        #expect(m.check == .red && m.draft.config.device.speed == 1_000_000)
    }

    @Test func skipsPortsThatAreNotThere() {
        let m = model()
        m.available = [.wch]
        m.beginCheck()
        #expect(m.draft.portKind == .wch && m.draft.config.device.speed == 1_000_000)
    }

    @Test func colourOrder() {
        let m = model()
        m.pickAnotherColor()
        m.answer(.other(.green))
        #expect(m.pattern?.first == RGB(0, 255, 0))
        m.answer(.other(.red))
        #expect(m.check == .confirmed && m.draft.config.device.order == "grb")
        m.beginCheck()
        m.answer(.other(.blue))
        m.answer(.other(.blue))
        #expect(m.check == .red)
        m.answer(.expected)
        #expect(m.check == .confirmed && m.draft.config.device.order == "rgb")
    }

    @Test func marks() {
        let m = model()
        m.step = .lineUp
        #expect(m.pattern?.firstIndex(of: RGB(255, 255, 255)) == 21)
        #expect(m.applyMarks() && m.draft.config.layout == Config.Layout())
        m.mark = 4
        m.position = 500
        #expect(m.position == 149)
        m.mark = 1
        m.position = 90
        #expect(!m.applyMarks() && m.problem != nil)
    }

    @Test func typingATotalKeepsTheCorners() {
        let m = model()
        m.step = .lineUp
        for typed in [6, 60] { m.total = typed }
        #expect(m.marks == Marks() && !m.applyMarks() && m.problem != nil)
        m.total = 150
        #expect(m.applyMarks())
    }

    @Test func rerunKeepsALayoutChangedInSettings() {
        let m = model { $0.config.layout.top = 38 }
        #expect(m.applyMarks() && m.draft.config.layout.top == 38)
    }

    @Test func manualChanges() {
        let m = model { $0.config.layout.off = [3] }
        #expect(!m.replacesManualChanges && m.applyMarks())
        #expect(m.draft.config.layout.off == [3])
        m.mark = 4
        m.position = 110
        #expect(m.replacesManualChanges && m.applyMarks())
        #expect(m.draft.config.layout.off.isEmpty && m.draft.config.layout.gapLen == 3)
    }
}

@MainActor @Suite struct LayoutEditorTests {
    @Test func moveAndResize() {
        let m = LayoutEditorModel(layout: Config.Layout())
        m.select(37)
        let before = m.rect(37)!
        m.move(dh: 0.01, dv: -1)
        let r = m.rect(37)!
        #expect(abs(r.hmin - before.hmin - 0.01) < 0.0002 && r.vmin == 0 && abs(r.vmax - before.vmax) < 0.0002)
        m.resize(.right, by: -1)
        #expect(abs(m.rect(37)!.hmax - m.rect(37)!.hmin - 0.005) < 0.0002)
        m.setEdge(.bottom, to: 0.5)
        #expect(m.rect(37)!.vmax == 0.5)
        #expect(m.layout.overrides.count == 1)
    }

    @Test func selectingSeveral() {
        let m = LayoutEditorModel(layout: Config.Layout())
        m.select(30)
        m.select(32, extending: true)
        #expect(m.selection == [30, 31, 32])
        m.move(dh: 0, dv: 0.1)
        #expect(Set(m.layout.overrides.keys) == [30, 31, 32])
        m.select(113)
        m.step(1)
        #expect(m.selection == [0])
        m.step(-1)
        #expect(m.selection == [113])
    }

    @Test func undoResetOff() {
        let m = LayoutEditorModel(layout: Config.Layout())
        m.select(10)
        m.beginGesture()
        for _ in 0..<5 { m.move(dh: 0.01, dv: 0) }
        m.endGesture()
        m.undo()
        #expect(m.layout == Config.Layout() && !m.canUndo)
        m.redo()
        #expect(m.layout.overrides.count == 1)
        m.toggleOff()
        #expect(m.rects[10] == nil && m.rect(10) != nil && m.selectionIsOff)
        m.toggleOff()
        #expect(m.rects[10] != nil)
        m.resetSelection()
        #expect(m.layout == Config.Layout())
    }

    @Test func refusedLayoutsAreNotShown() {
        let m = LayoutEditorModel(layout: Config.Layout())
        m.onChange = { $0.top <= 40 }
        m.changeLayout { $0.top = 100 }
        #expect(m.layout.top == 36 && m.problem != nil && !m.canUndo)
        m.changeLayout { $0.top = 38 }
        #expect(m.layout.top == 38 && m.problem == nil && m.canUndo)
    }

    @Test func layoutChangeAsksFirst() {
        let m = LayoutEditorModel(layout: Config.Layout())
        m.select(10)
        m.toggleOff()
        #expect(!m.changeLayout { $0.hdepth = 0.1 } && m.layout.off == [10])
        let before = m.layout
        #expect(m.changeLayout { $0.top = 30 })
        #expect(m.layout == before)
        m.cancelPending()
        #expect(m.layout == before && m.pending == nil)
        m.changeLayout { $0.top = 30 }
        m.confirmPending()
        m.toggleOff()
        #expect(m.changeLayout { $0 = Config.Layout() } == true)
        m.cancelPending()
        m.toggleOff()
        #expect(m.layout.top == 30 && !m.layout.hasManualChanges)
    }
}
