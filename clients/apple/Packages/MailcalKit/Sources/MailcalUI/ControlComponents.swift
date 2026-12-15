// The controls a page draws from the core's `ControlState` (docs/waiting.md): a switch row, a
// button, a menu, a row that opens another page, a picker, a text field and a confirmation. Each is held
// while it cannot be used and shows a spinner beside it while work it started runs, so every page
// waits the same way.

import MailcalBindings
import SwiftUI

extension ControlState {
    /// A control nothing on the core's side holds or runs: setup's own steps, which keep their
    /// waiting in the model.
    static func free(_ enabled: Bool = true) -> ControlState {
        ControlState(enabled: enabled, running: false)
    }

    /// The same control, held as well while `held`.
    func held(_ held: Bool) -> ControlState {
        ControlState(enabled: enabled && !held, running: running)
    }
}

/// The spinner beside a control whose work is running.
private struct Running: View {
    let control: ControlState

    var body: some View {
        if control.running {
            ProgressView().controlSize(.small)
        }
    }
}

/// A switch, as the copy calls it ("Switch off Contacts?"), with its note beneath. `change` is
/// told what the person switched it to.
struct ControlToggle: View {
    let title: String
    let note: String?
    let on: Bool
    let control: ControlState
    let change: (Bool) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Toggle(title, isOn: Binding(get: { on }, set: { if control.enabled { change($0) } }))
                    .toggleStyle(.switch)
                    .heldLook(control)
                Running(control: control)
            }
            if let note {
                Text(note)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A button. Its style comes from where it is drawn, as any button's does.
struct ControlButton: View {
    let title: String
    var systemImage: String?
    var role: ButtonRole?
    let control: ControlState
    /// For a button that sends a form: held, too, while the form is not ready to send.
    var ready = true
    /// The key that presses it, for a step's default or cancel action.
    var shortcut: KeyboardShortcut?
    /// Whether its label fills the width it is given, as a step's large sign-in does.
    var wide = false
    /// What a screen reader says for it, where its title alone does not say which it is.
    var spoken: String?
    let action: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Button(role: role) { if control.enabled && ready { action() } } label: {
                if wide {
                    label.frame(maxWidth: .infinity)
                } else {
                    label
                }
            }
            .keyboardShortcut(shortcut)
            .accessibilityLabel(spoken ?? title)
            .heldLook(control)
            .disabled(!ready)
            Running(control: control)
        }
    }

    @ViewBuilder private var label: some View {
        if let systemImage {
            Label(title, systemImage: systemImage)
        } else {
            Text(title)
        }
    }
}

/// A checklist row: a box ticked or not, a symbol saying what kind of item it is, and its words.
/// While `control` is enabled the row toggles; a held one is drawn as it stands, undimmed, since
/// its tick follows something else (a gap follows the reply).
struct ControlCheck: View {
    let title: String
    let done: Bool
    let control: ControlState
    let symbol: String
    var iconWidth: CGFloat = 18
    let toggle: (Bool) -> Void

    var body: some View {
        HStack(spacing: 8) {
            if control.enabled {
                Button { toggle(!done) } label: { row.contentShape(Rectangle()) }
                    .buttonStyle(.plain)
            } else {
                row
            }
            Running(control: control)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(done ? [.isToggle, .isSelected] : .isToggle)
    }

    private var row: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: done ? "checkmark.circle.fill" : "circle")
                .foregroundStyle(done ? Color.accentColor : Color.secondary)
                .frame(width: iconWidth)
                .accessibilityHidden(true)
            Image(systemName: symbol)
                .foregroundStyle(.secondary)
                .frame(width: iconWidth)
                .accessibilityHidden(true)
            Text(title)
                .strikethrough(done)
                .foregroundStyle(done ? .secondary : .primary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .font(.callout)
    }
}

/// A menu whose items start the control's work, as a phone's Attach offers the photo library and
/// Files. Its label is the caller's, so it fits the bar it is drawn in.
struct ControlMenu<Items: View, MenuLabel: View>: View {
    let control: ControlState
    @ViewBuilder let items: () -> Items
    @ViewBuilder let label: () -> MenuLabel

    var body: some View {
        HStack(spacing: 4) {
            Menu(content: items, label: label)
                .heldLook(control)
            Running(control: control)
        }
    }
}

/// A row that opens another page and starts no work: its title, the line beneath it and a
/// disclosure chevron, as the accounts list opens an account. Held while `enabled` is false, which
/// is while a change runs on the page; it never runs anything itself, so it has no spinner.
struct ControlNavRow: View {
    let title: String
    let subtitle: String
    let enabled: Bool
    let open: () -> Void

    var body: some View {
        // One button, so assistive technology reads both lines as its name.
        Button(action: open) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
    }
}

/// A form's fields, held while `control` is, without a spinner: the spinner is the form's send
/// button's.
struct HeldFields<Content: View>: View {
    let control: ControlState
    @ViewBuilder let content: Content

    var body: some View {
        content.heldAtOnce(control)
    }
}

/// A Form row: a menu picker labelled with its title, and `note` under it when there is one:
/// `labels` listed, `selected` shown. `pick` is told the position the person picked, and only when
/// it differs from `selected`. `segmented` draws every position at once under the title, for a
/// choice of a few short ones.
///
/// The row takes the Form's width and the chosen label is cut short in it, in the middle: a
/// picker that drew its whole label (an address with "Rules not available" after it) made the
/// page wider than an iPhone (docs/client-traps.md).
struct ControlPicker: View {
    let title: String
    var note: String?
    let labels: [String]
    let selected: Int
    var segmented = false
    let control: ControlState
    let pick: (Int) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if segmented {
                Text(title)
                HStack(spacing: 8) {
                    picker
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .heldLook(control)
                    Running(control: control)
                }
            } else {
                HStack(spacing: 8) {
                    menu.heldLook(control)
                    Running(control: control)
                }
            }
            if let note {
                Text(note)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var current: String {
        labels.indices.contains(selected) ? labels[selected] : ""
    }

    /// The Mac's pop-up button cuts its label short by itself. iOS draws a menu picker's label
    /// in UIKit, which wraps it, past three lines out of the row, and takes no line limit; a
    /// `Menu`'s label is SwiftUI's own, and keeps to one.
    @ViewBuilder
    private var menu: some View {
        #if os(iOS)
        LabeledContent {
            Menu {
                picker.pickerStyle(.inline).labelsHidden()
            } label: {
                HStack(spacing: 4) {
                    Text(current).lineLimit(1).truncationMode(.middle)
                    Image(systemName: "chevron.up.chevron.down").imageScale(.small)
                }
            }
            .accessibilityLabel(title)
            .accessibilityValue(current)
        } label: {
            Text(title).layoutPriority(1)
        }
        #else
        picker.pickerStyle(.menu)
        #endif
    }

    private var picker: some View {
        Picker(
            title,
            selection: Binding(
                get: { selected },
                set: { if $0 != selected, control.enabled { pick($0) } }
            )
        ) {
            ForEach(labels.indices, id: \.self) { index in
                Text(labels[index]).tag(index)
            }
        }
    }
}

/// A text field, which tells `commit` what was typed on return and when it loses focus, and only
/// when it differs from `text`: never on every keystroke, which would store a half-typed value and
/// redraw the page under the cursor.
struct ControlTextField: View {
    let title: String
    let text: String
    let control: ControlState
    /// `.vertical` grows the field to several lines, where Return still sends what was typed.
    var axis: Axis = .horizontal
    var maxWidth: CGFloat = 320
    let commit: (String) -> Void

    @State private var draft = ""
    /// What was last told to `commit` since the core drew `text`, so one edit is told once.
    @State private var sent: String?
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 8) {
            // The Form's own style: borderless in an iOS row, bordered on the Mac.
            TextField(title, text: $draft, axis: axis)
                .labelsHidden()
                .lineLimit(axis == .vertical ? 3...8 : 1...1)
                .focused($focused)
                .frame(maxWidth: maxWidth, alignment: .leading)
                .heldAtOnce(control)
                .onSubmit(send)
                // Also when another change holds the field and takes its focus: the core runs
                // what was typed once that change ends.
                .onChange(of: focused) { _, isFocused in
                    if !isFocused { send() }
                }
            Running(control: control)
        }
        .onAppear { draft = text }
        // The core drew another value: adopt it, unless the field is being typed in.
        .onChange(of: text) { _, latest in
            sent = nil
            if !focused { draft = latest }
        }
    }

    private func send() {
        guard draft != (sent ?? text) else { return }
        sent = draft
        commit(draft)
    }
}

/// Asks before a change that deletes something, while `item` holds what it would change: `action`
/// does it, Cancel does not. An `alert`, not a `confirmationDialog`: iPadOS presents the latter as
/// a popover, which drops the `.cancel` button.
struct ConfirmAlert<Item>: ViewModifier {
    @Binding var item: Item?
    let title: (Item) -> String
    let message: (Item) -> String
    let action: String
    let confirm: (Item) -> Void

    func body(content: Content) -> some View {
        content.alert(
            item.map(title) ?? "",
            isPresented: Binding(get: { item != nil }, set: { if !$0 { item = nil } }),
            presenting: item
        ) { item in
            Button(action, role: .destructive) { confirm(item) }
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: { item in
            Text(message(item))
        }
    }
}

extension View {
    /// Asks before a change that deletes something; see `ConfirmAlert`.
    func confirmAlert<Item>(
        _ item: Binding<Item?>, action: String, title: @escaping (Item) -> String,
        message: @escaping (Item) -> String, confirm: @escaping (Item) -> Void
    ) -> some View {
        modifier(ConfirmAlert(
            item: item, title: title, message: message, action: action, confirm: confirm))
    }
}
