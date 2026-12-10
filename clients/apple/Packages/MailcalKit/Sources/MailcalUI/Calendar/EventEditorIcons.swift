// The event editor's leading column of section glyphs on iOS and iPadOS: each section's first row
// carries its glyph, decorative and in secondary, and every other row of the form but the title is
// indented past the same column, so the content lines up. The Mac's editor shares the form and
// keeps its own look: there the modifier changes nothing.

import SwiftUI

extension View {
    /// Leads the row with `symbol`, or with the empty column where `symbol` is nil.
    func editorIcon(_ symbol: String?) -> some View {
        modifier(EditorIcon(symbol: symbol))
    }
}

private struct EditorIcon: ViewModifier {
    let symbol: String?

    func body(content: Content) -> some View {
        #if os(iOS)
            // Centred: a toggle's or a picker's text has no baseline the stack can reach.
            HStack(spacing: 12) {
                Image(systemName: symbol ?? "circle")
                    .foregroundStyle(.secondary)
                    .frame(width: 24)
                    .opacity(symbol == nil ? 0 : 1)
                    .accessibilityHidden(true)
                content
            }
        #else
            content
        #endif
    }
}
