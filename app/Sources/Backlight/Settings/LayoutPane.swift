import BacklightKit
import SwiftUI

struct LayoutPane: View {
    @Environment(AppModel.self) private var model
    @State private var editor: LayoutEditorModel?

    var body: some View {
        ZStack {
            Color.clear  // Something to appear before the editor exists.
            if let editor { LayoutEditor(editor: editor) }
        }
        .onAppear {
            let e = LayoutEditorModel(layout: model.settings.config.layout)
            e.onChange = { l in model.update { $0.config.layout = l } }  // Refused layouts are not shown.
            editor = e
            model.previewUsers += 1
        }
        .onDisappear {
            model.previewUsers -= 1
            model.test(nil)
        }
        .onChange(of: model.settings.config.layout) { editor?.sync(model.settings.config.layout) }
        .onChange(of: editor?.selection) { light() }
        .onChange(of: model.settings.config.device.total) { light() }
    }

    /// Lights the selected LEDs on the strip, so they can be matched to the picture.
    private func light() {
        guard let s = editor?.selection, !s.isEmpty else { return model.test(nil) }
        let total = model.settings.config.device.total
        model.test((0..<total).map { s.contains($0) ? RGB(255, 255, 255) : .black })
    }
}

private struct LayoutEditor: View {
    @Environment(AppModel.self) private var model
    @Bindable var editor: LayoutEditorModel
    @State private var showGenerator = false

    var body: some View {
        VStack(spacing: 12) {
            LayoutDiagram(editor: editor, colors: model.previewLEDs)
                .aspectRatio(model.chosenDisplay?.aspect ?? 16 / 9, contentMode: .fit)
                .frame(maxHeight: showGenerator ? 200 : 370)
            if let problem = editor.problem {
                Label(problem, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            selectionBar
            DisclosureGroup("Counts, direction and depth", isExpanded: $showGenerator) {
                ScrollView { GeneratorForm(editor: editor) }.frame(height: 270)
            }
            Spacer(minLength: 0)
        }
        .padding(20)
        .alert(
            "Discard the lights you placed by hand?",
            isPresented: Binding { editor.pending != nil } set: { if !$0 { editor.cancelPending() } }
        ) {
            Button("Discard", role: .destructive) { editor.confirmPending() }
            Button("Cancel", role: .cancel) { editor.cancelPending() }
        } message: {
            Text("This change gives lights new places, so positions you set for single lights no longer fit.")
        }
    }

    private var selectionBar: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(selectionTitle).font(.headline)
                Spacer()
                Button("Undo", systemImage: "arrow.uturn.backward") { editor.undo() }
                    .keyboardShortcut("z").disabled(!editor.canUndo)
                Button("Redo", systemImage: "arrow.uturn.forward") { editor.redo() }
                    .keyboardShortcut("z", modifiers: [.command, .shift]).disabled(!editor.canRedo)
                Button("Reset All") { editor.resetAll() }.disabled(!editor.layout.hasManualChanges)
            }
            HStack(spacing: 8) {
                edge("Left", .left, \.hmin)
                edge("Right", .right, \.hmax)
                edge("Top", .top, \.vmin)
                edge("Bottom", .bottom, \.vmax)
                Spacer()
                Button(editor.selectionIsOff ? "Turn On" : "Turn Off") { editor.toggleOff() }
                Button("Reset") { editor.resetSelection() }
            }
            .disabled(editor.selection.isEmpty)
        }
    }

    private var selectionTitle: String {
        switch editor.selection.count {
        case 0: "Click a light to adjust it"
        case 1: "Light \(editor.selection.first! + 1)"
        default: "\(editor.selection.count) lights"
        }
    }

    private func edge(_ name: String, _ edge: LayoutEditorModel.Edge, _ path: KeyPath<LEDRect, Double>) -> some View {
        let value = editor.selection.min().flatMap(editor.rect).map { $0[keyPath: path] * 100 } ?? 0
        return HStack(spacing: 4) {
            Text(name).fixedSize()
            CommitField(name, value: value, digits: 2) { editor.setEdge(edge, to: $0 / 100) }
                .multilineTextAlignment(.trailing).frame(width: 46)
                .accessibilityLabel("\(name), percent")
            Text("%").foregroundStyle(.secondary).fixedSize()
        }
    }
}

/// The screen with one region per light.
private struct LayoutDiagram: View {
    @Bindable var editor: LayoutEditorModel
    var colors: [RGB]
    @FocusState private var focused: Bool
    @State private var drag: Drag?

    private struct Drag {
        var edges: [LayoutEditorModel.Edge]
        var last: CGSize
    }

    var body: some View {
        let rects = editor.rects
        GeometryReader { g in
            Canvas { context, size in
                context.fill(Path(roundedRect: CGRect(origin: .zero, size: size), cornerRadius: 6), with: .color(.black))
                let order = rects.indices.filter { !editor.selection.contains($0) } + editor.selection.sorted()
                for i in order {
                    let selected = editor.selection.contains(i)
                    guard let r = rects.indices.contains(i) ? rects[i] ?? (selected ? editor.rect(i) : nil) : nil else { continue }
                    let box = Path(Self.frame(r, size).insetBy(dx: 0.5, dy: 0.5))
                    let c = i < colors.count ? Color(colors[i]) : .black
                    context.fill(box, with: .color(selected ? Color.accentColor.opacity(0.7) : c.opacity(0.6)))
                    context.stroke(box, with: .color(selected ? .white : .gray.opacity(0.7)), lineWidth: selected ? 2 : 0.5)
                    let f = Self.frame(r, size)
                    if min(f.width, f.height) > 11 || selected {
                        context.draw(Text("\(i + 1)").font(.system(size: 8)).foregroundStyle(.white), at: CGPoint(x: f.midX, y: f.midY))
                    }
                }
            }
            .contentShape(Rectangle())
            .gesture(gesture(g.size))
            .accessibilityElement(children: .ignore)
            .accessibilityChildren {
                ForEach(rects.indices, id: \.self) { i in
                    Button { editor.select(i) } label: { Text(Self.spoken(i, rects[i])) }
                        .accessibilityAddTraits(editor.selection.contains(i) ? .isSelected : [])
                }
            }
        }
        .focusable()
        .focused($focused)
        .onKeyPress(keys: [.leftArrow, .rightArrow, .upArrow, .downArrow], phases: [.down, .repeat]) { key($0) }
        .onKeyPress(.escape) {
            editor.select(nil)
            return .handled
        }
        .accessibilityLabel("Lights around the screen")
    }

    static func spoken(_ i: Int, _ r: LEDRect?) -> String {
        guard let r else { return "Light \(i + 1), off" }
        return "Light \(i + 1), left \(percent(r.hmin)), top \(percent(r.vmin))"
    }

    private static func frame(_ r: LEDRect, _ s: CGSize) -> CGRect {
        CGRect(x: r.hmin * s.width, y: r.vmin * s.height, width: (r.hmax - r.hmin) * s.width, height: (r.vmax - r.vmin) * s.height)
    }

    /// Selected lights win, so overlapping regions stay easy to drag.
    private func hit(_ p: CGPoint, _ s: CGSize) -> Int? {
        let all = editor.rects.indices.filter { i in editor.rects[i].map { Self.frame($0, s).contains(p) } ?? false }
        return all.first(where: editor.selection.contains) ?? all.first
    }

    private func gesture(_ size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { v in
                if drag == nil {
                    focused = true
                    let led = hit(v.startLocation, size)
                    let extending = NSEvent.modifierFlags.contains(.shift)
                    if led.map(editor.selection.contains) != true || extending { editor.select(led, extending: extending) }
                    editor.beginGesture()
                    drag = Drag(edges: led.flatMap(editor.rect).map { grabbed(v.startLocation, Self.frame($0, size)) } ?? [], last: .zero)
                }
                guard let d = drag, hypot(v.translation.width, v.translation.height) > 2 || d.last != .zero else { return }
                let dh = (v.translation.width - d.last.width) / size.width
                let dv = (v.translation.height - d.last.height) / size.height
                if d.edges.isEmpty { editor.move(dh: dh, dv: dv) }
                for e in d.edges { editor.resize(e, by: e == .left || e == .right ? dh : dv) }
                drag?.last = v.translation
            }
            .onEnded { _ in
                editor.endGesture()
                drag = nil
            }
    }

    /// Edges within reach of the pointer. None means the whole region moves.
    private func grabbed(_ p: CGPoint, _ f: CGRect) -> [LayoutEditorModel.Edge] {
        let x = min(4, f.width / 4), y = min(4, f.height / 4)
        var e: [LayoutEditorModel.Edge] = []
        if p.x - f.minX < x { e.append(.left) } else if f.maxX - p.x < x { e.append(.right) }
        if p.y - f.minY < y { e.append(.top) } else if f.maxY - p.y < y { e.append(.bottom) }
        return e
    }

    private func key(_ press: KeyPress) -> KeyPress.Result {
        let dh = press.key == .leftArrow ? -1.0 : press.key == .rightArrow ? 1 : 0
        let dv = press.key == .upArrow ? -1.0 : press.key == .downArrow ? 1 : 0
        if press.modifiers.contains(.option) {
            editor.move(dh: dh * 0.001, dv: dv * 0.001)
        } else {
            editor.step(dh + dv > 0 ? 1 : -1, extending: press.modifiers.contains(.shift))
        }
        return .handled
    }
}

/// The settings that place every light at once.
private struct GeneratorForm: View {
    @Bindable var editor: LayoutEditorModel

    var body: some View {
        Form {
            Section("Lights on each side") {
                number("Top", \.top, 0...1000)
                number("Right", \.right, 0...1000)
                number("Bottom", \.bottom, 0...1000)
                number("Left", \.left, 0...1000)
            }
            Section("Wiring") {
                number("First light", \.position, 0...max(0, editor.count - 1))
                Toggle("Runs the other way", isOn: binding(\.reverse))
                number("Missing lights in a gap", \.gapLen, 0...500)
                number("Gap starts at", \.gapPos, 0...2000)
            }
            Section("Area each light looks at") {
                slider("Depth at top and bottom", \.hdepth, 0.01...0.5)
                slider("Depth at the sides", \.vdepth, 0.01...0.5)
                slider("Overlap with neighbours", \.overlap, 0...0.25)
                slider("Space at the corners", \.edgeGap, 0...0.5)
            }
            Section("Corner points") {
                corner("Top left", \.corners.tl)
                corner("Top right", \.corners.tr)
                corner("Bottom right", \.corners.br)
                corner("Bottom left", \.corners.bl)
            }
            Section {
                HStack {
                    Spacer()
                    Button("Restore Defaults") { editor.changeLayout { $0 = Config.Layout() } }
                }
            }
        }
        .formStyle(.grouped)
        .scrollDisabled(true)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func binding<T>(_ path: WritableKeyPath<Config.Layout, T>) -> Binding<T> {
        Binding { editor.layout[keyPath: path] } set: { v in editor.changeLayout { $0[keyPath: path] = v } }
    }
    private func number(_ name: String, _ path: WritableKeyPath<Config.Layout, Int>, _ range: ClosedRange<Int>) -> some View {
        NumberField(name, value: binding(path), in: range)
    }
    private func slider(_ name: String, _ path: WritableKeyPath<Config.Layout, Double>, _ range: ClosedRange<Double>) -> some View {
        ValueSlider(name, value: binding(path), in: range, step: 0.005, text: percent)
    }
    @ViewBuilder private func corner(_ name: String, _ path: WritableKeyPath<Config.Layout, [Double]>) -> some View {
        ValueSlider("\(name), across", value: binding(path.appending(path: \.[0])), in: 0...1, step: 0.005, text: percent)
        ValueSlider("\(name), down", value: binding(path.appending(path: \.[1])), in: 0...1, step: 0.005, text: percent)
    }
}
