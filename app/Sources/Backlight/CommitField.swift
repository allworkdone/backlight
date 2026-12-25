import SwiftUI

/// A number field that changes its value on Return or when left, not while typing.
struct CommitField: View {
    var title: String
    var value: Double
    var digits: Int
    var commit: (Double) -> Void
    @State private var text = ""
    @FocusState private var focused: Bool

    init(_ title: String, value: Double, digits: Int = 0, commit: @escaping (Double) -> Void) {
        (self.title, self.value, self.digits, self.commit) = (title, value, digits, commit)
    }

    private var format: FloatingPointFormatStyle<Double> {
        .number.grouping(.never).precision(.fractionLength(0...digits))
    }

    var body: some View {
        TextField(title, text: $text)
            .labelsHidden()
            .focused($focused)
            .onAppear { text = value.formatted(format) }
            .onChange(of: value) { text = value.formatted(format) }
            .onChange(of: focused) { if !focused { finish() } }
            .onSubmit(finish)
    }

    private func finish() {
        // Untouched text must not write a rounded value back.
        if text != value.formatted(format), let new = try? Double(text, format: format) { commit(new) }
        text = value.formatted(format)
    }
}

extension Double {
    func clamped(to r: ClosedRange<Double>) -> Double { min(max(self, r.lowerBound), r.upperBound) }
}
