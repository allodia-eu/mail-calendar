// The sheets of Settings → Labels (docs/labels.md rules 11, 14 and 16): a name, checked by the core
// as it is typed, with a colour for a new label; and a label's colour, from the colours the page
// offers, each spoken by its place in the palette and never by its value.

import MailcalBindings
import SwiftUI

/// New label, or Rename on one.
struct LabelNameRequest: Identifiable {
    let id = UUID()
    let account: String
    /// The label renamed; `nil` for a new one.
    let renaming: LabelLook?
    /// The colours a new label may take.
    let colours: [LabelPaletteColour]

    init(account: String, page: LabelsPage) {
        self.account = account
        renaming = nil
        colours = page.colours
    }

    init(page: LabelsPage, renaming: LabelLook) {
        account = page.selected ?? ""
        self.renaming = renaming
        colours = []
    }
}

/// Colour on a label.
struct LabelColourRequest: Identifiable {
    let id = UUID()
    let label: LabelLook
    let colours: [LabelPaletteColour]
}

struct LabelNameSheet: View {
    let request: LabelNameRequest
    let check: (String) -> LabelNameCheck
    let submit: (String, String?) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var colour: String?
    @FocusState private var focused: Bool

    init(
        request: LabelNameRequest, check: @escaping (String) -> LabelNameCheck,
        submit: @escaping (String, String?) -> Void
    ) {
        self.request = request
        self.check = check
        self.submit = submit
        _name = State(initialValue: request.renaming?.name ?? "")
    }

    var body: some View {
        let verdict = check(name)
        // A rename to the name it already has is no change.
        let usable = verdict == .valid && name != request.renaming?.name
        NavigationStack {
            Form {
                Section {
                    TextField(L10n.labels_name(), text: $name)
                        .focused($focused)
                        .onSubmit { if usable { confirm() } }
                        .accessibilityIdentifier("labels-name")
                    // Said once something is typed: an empty field is where a name starts, not a
                    // mistake.
                    if !name.isEmpty, case let .refused(problem) = verdict {
                        Text(LabelsWords.problem(problem))
                            .font(.caption)
                            .foregroundStyle(.red)
                            .accessibilityIdentifier("labels-name-problem")
                    }
                }
                if !request.colours.isEmpty {
                    Section(L10n.labels_colour()) {
                        LabelColourGrid(colours: request.colours, selected: colour) { colour = $0 }
                    }
                }
            }
            .formStyle(.grouped)
            .sheetTitle(request.renaming == nil ? L10n.labels_new() : L10n.labels_rename())
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel()) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(request.renaming == nil ? L10n.labels_create() : L10n.action_save()) { confirm() }
                        .disabled(!usable)
                        .accessibilityIdentifier("labels-name-confirm")
                }
            }
        }
        .onAppear { focused = true }
        #if os(macOS)
        .frame(minWidth: 360, minHeight: 240)
        #else
        .presentationDetents([.medium, .large])
        #endif
    }

    private func confirm() {
        submit(name, colour)
        dismiss()
    }
}

struct LabelColourSheet: View {
    let request: LabelColourRequest
    let choose: (String?) -> Void

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabelChip(look: request.label, font: .body)
                    LabelColourGrid(colours: request.colours, selected: request.label.colour) { colour in
                        choose(colour)
                        dismiss()
                    }
                }
            }
            .formStyle(.grouped)
            .sheetTitle(L10n.labels_colour())
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel()) { dismiss() }
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 360, minHeight: 220)
        #else
        .presentationDetents([.medium])
        #endif
    }
}

private extension View {
    /// A sheet's title: the navigation bar's on a touch screen; a heading above the form on the
    /// Mac, where a navigation title would also retitle the window the sheet is over.
    @ViewBuilder
    func sheetTitle(_ title: String) -> some View {
        #if os(macOS)
        safeAreaInset(edge: .top, spacing: 0) {
            Text(title)
                .font(.headline)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding([.top, .horizontal], 20)
                .accessibilityAddTraits(.isHeader)
        }
        #else
        navigationTitle(title).navigationBarTitleDisplayMode(.inline)
        #endif
    }
}

/// The colours a label may take, and No colour first. A swatch is spoken by its place in the
/// palette (`labels_colour_number`); the chosen one says it is selected.
struct LabelColourGrid: View {
    let colours: [LabelPaletteColour]
    let selected: String?
    let choose: (String?) -> Void

    @Environment(\.colorScheme) private var colorScheme

    #if os(iOS)
    private let side: CGFloat = 44
    #else
    private let side: CGFloat = 28
    #endif

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: side, maximum: side), spacing: 8)], spacing: 8) {
            swatch(nil, title: L10n.labels_colour_none())
            ForEach(Array(colours.enumerated()), id: \.element.colour) { index, colour in
                swatch(colour, title: LabelsWords.colour(index: index, of: colours.count))
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("labels-colours")
    }

    private func swatch(_ colour: LabelPaletteColour?, title: String) -> some View {
        let chosen = colour?.colour == selected
        return Button { choose(colour?.colour) } label: {
            ZStack {
                if let colour {
                    LabelSwatchDot(light: colour.light, dark: colour.dark, diameter: side - 8)
                } else {
                    Circle().strokeBorder(.secondary).frame(width: side - 8, height: side - 8)
                    Image(systemName: "slash.circle").foregroundStyle(.secondary)
                }
                if chosen {
                    // A colour's own text colour, which the core keeps legible on it.
                    Image(systemName: "checkmark")
                        .font(.caption.weight(.bold))
                        .foregroundStyle(colour.map {
                            parseHexColor((colorScheme == .dark ? $0.dark : $0.light).text)
                        } ?? Color.primary)
                }
            }
            .frame(width: side, height: side)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}
