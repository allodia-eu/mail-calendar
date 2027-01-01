// The editor window's action bar (docs/event-editor.md §2), drawn as the core answers it
// (`EventDraftView.actions`): one row under the title bar, the sections in order with a divider
// between them, as many items as fit and the rest behind ⋯, as the mail command bar does
// (docs/command-bar.md, rule 4). Which items there are and which respond are the core's; a disabled
// item says why in its tooltip.

#if os(macOS)
import MailcalBindings
import SwiftUI

struct EventActionBar: View {
    let bar: EventDraftActionBar
    let run: (EventDraftAction) -> Void

    private var items: [(section: Int, item: EventDraftActionItem)] {
        bar.sections.enumerated().flatMap { index, section in section.items.map { (index, $0) } }
    }

    var body: some View {
        let items = items
        ViewThatFits(in: .horizontal) {
            ForEach((0...items.count).reversed(), id: \.self) { shown in
                row(items, showing: shown)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func row(_ items: [(section: Int, item: EventDraftActionItem)], showing shown: Int) -> some View {
        // On the text's baseline: the glyphs are not one height, and centring would lift the words
        // beside the taller ones.
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            ForEach(0..<shown, id: \.self) { at in
                if at > 0, items[at].section != items[at - 1].section {
                    Divider().frame(height: 18)
                }
                button(items[at].item)
            }
            let hidden = Array(items[shown...])
            if !hidden.isEmpty { more(hidden) }
        }
        .labelStyle(.titleAndIcon)
        .buttonStyle(.borderless)
        .fixedSize()
    }

    @ViewBuilder
    private func button(_ item: EventDraftActionItem) -> some View {
        let action = item.action
        let base = Button(role: action == .delete ? .destructive : nil) { run(action) } label: {
            Label(action.title, systemImage: action.systemImage).lineLimit(1)
        }
        .disabled(!item.enabled)
        .help(item.blocked?.text ?? action.title)
        .accessibilityIdentifier(action.identifier)
        if action == .save {
            base.keyboardShortcut("s", modifiers: .command)
        } else {
            base
        }
    }

    /// What left the bar, in bar order with its dividers.
    private func more(_ hidden: [(section: Int, item: EventDraftActionItem)]) -> some View {
        Menu {
            ForEach(Array(hidden.enumerated()), id: \.offset) { at, entry in
                if at > 0, entry.section != hidden[at - 1].section { Divider() }
                button(entry.item)
            }
        } label: {
            Image(systemName: "ellipsis")
        }
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel(L10n.a11y_more_actions())
        .help(L10n.a11y_more_actions())
    }
}

extension EventDraftAction {
    var title: String {
        switch self {
        case .save: L10n.action_save()
        case .discard: L10n.action_discard()
        case .delete: L10n.action_delete()
        case .schedulingAssistant: L10n.scheduling_title()
        }
    }

    var systemImage: String {
        switch self {
        case .save: "square.and.arrow.down"
        case .discard: "xmark"
        case .delete: "trash"
        case .schedulingAssistant: "calendar.badge.clock"
        }
    }

    var identifier: String {
        switch self {
        case .save: "event-save"
        case .discard: "event-discard"
        case .delete: "event-delete"
        case .schedulingAssistant: "scheduling-open"
        }
    }
}

extension EventDraftActionBlock {
    /// Why the item does not respond, for its tooltip.
    var text: String {
        switch self {
        case .problem(let problem): problem == .title ? L10n.event_title_missing() : L10n.event_editor_invalid()
        case .scheduling(let reason): reason.text
        }
    }
}
#endif
