// A label as it is drawn on a list row, in the reading header, in the picker and on Settings →
// Labels (docs/labels.md rules 6 to 9, 21 and 29): the core's swatch for the scheme the view is
// in, followed live as the appearance changes. Nothing here works out a colour or a contrast.

import MailcalBindings
import SwiftUI

/// One label: its name on the core's fill, in the core's text colour, inside the core's edge.
struct LabelChip: View {
    let look: LabelLook
    var font: Font = .caption2

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let swatch = scheme == .dark ? look.dark : look.light
        Text(look.name)
            .font(font)
            .lineLimit(1)
            .foregroundStyle(parseHexColor(swatch.text))
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background {
                // Circular, so the edge follows the fill exactly at a chip's small height.
                Capsule(style: .circular)
                    .fill(parseHexColor(swatch.background))
                    .strokeBorder(parseHexColor(swatch.border), lineWidth: 1)
            }
    }
}

/// A row of labels drawn only, wrapping as the width allows: a rule's labels under its summary.
struct LabelChips: View {
    let labels: [LabelLook]
    var font: Font = .caption

    var body: some View {
        if !labels.isEmpty {
            WrappingRow {
                ForEach(labels, id: \.id) { LabelChip(look: $0, font: font) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

extension RuleLabel {
    /// The look the core gives a rule's label, as every other label is drawn from. A label with no
    /// colour of its own carries the neutral swatches.
    var look: LabelLook {
        LabelLook(id: id, name: name, coloured: coloured, colour: colour, light: light, dark: dark)
    }
}

/// A colour of a picker as a dot, in the scheme the view is in. Decoration: what speaks it is the
/// control it sits in.
struct LabelSwatchDot: View {
    let light: Swatch
    let dark: Swatch
    var diameter: CGFloat = 12

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let swatch = scheme == .dark ? dark : light
        Circle()
            .fill(parseHexColor(swatch.background))
            .overlay(Circle().strokeBorder(parseHexColor(swatch.border)))
            .frame(width: diameter, height: diameter)
            .accessibilityHidden(true)
    }
}

/// A row's labels: the few the core gave it, then "+N" for the rest (rule 21).
///
/// On a touch screen they are drawn and not pressed: a chip this small beside the row's own press
/// would search where the row was meant. The row offers each label's search as an accessibility
/// action instead (`labelSearchActions`). On the Mac each is a pointer target that is no tab stop,
/// so the list keeps its own keyboard path (rule 29).
struct RowLabelStrip: View {
    let labels: [LabelLook]
    let more: UInt32
    let search: (LabelLook) -> Void

    var body: some View {
        if !labels.isEmpty || more > 0 {
            HStack(spacing: 4) {
                ForEach(labels, id: \.id) { look in chip(look) }
                if let more = LabelsWords.more(more) {
                    Text(more)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .accessibilityLabel(L10n.labels_more_description(count: Int(self.more)))
                }
            }
            .lineLimit(1)
        }
    }

    @ViewBuilder
    private func chip(_ look: LabelLook) -> some View {
        #if os(macOS)
        Button { search(look) } label: { LabelChip(look: look) }
            .buttonStyle(.plain)
            .focusable(false)
            .help(L10n.labels_search_action(name: look.name))
        #else
        LabelChip(look: look)
        #endif
    }
}

#if os(iOS)
extension View {
    /// One accessibility action per label of a touch row, each searching for it (rule 29). A Mac
    /// row's labels are buttons already, which assistive technology reaches as they are.
    func labelSearchActions(_ labels: [LabelLook], search: @escaping (LabelLook) -> Void) -> some View {
        accessibilityActions {
            ForEach(labels, id: \.id) { look in
                Button(L10n.labels_search_action(name: look.name)) { search(look) }
            }
        }
    }
}
#endif

/// The reading header's labels, every one of them, each pressable: a keyboard stop on the Mac and
/// a full touch target on a phone and an iPad (rule 29).
struct HeaderLabels: View {
    let labels: [LabelLook]
    let search: (LabelLook) -> Void

    var body: some View {
        if !labels.isEmpty {
            WrappingRow {
                ForEach(labels, id: \.id) { look in
                    Button { search(look) } label: {
                        LabelChip(look: look, font: .caption)
                            #if os(iOS)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                            #endif
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(look.name)
                    .accessibilityHint(L10n.labels_search_action(name: look.name))
                    #if os(macOS)
                    .help(L10n.labels_search_action(name: look.name))
                    #endif
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityIdentifier("reading-labels")
        }
    }
}
