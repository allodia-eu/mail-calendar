// The quick-create flyout (docs/event-editor.md §2): a popover beside the slot drawn on the grid,
// or under New event, holding what most events need. More options and the expand button hand the
// draft as it stands to the editor window; Discard and a click outside drop it.

#if os(macOS)
import MailcalBindings
import SwiftUI

struct EventFlyoutView: View {
    @Binding var editor: EventDraftEditor
    let model: MailboxModel
    let moreOptions: () -> Void
    let discard: () -> Void
    /// Saves the draft; the flyout has already checked it can be.
    let save: () -> Void

    /// The people, behind a button until asked for.
    @State private var people = false
    /// Why the last Save was refused.
    @State private var refusal: String?
    @FocusState private var titleFocused: Bool

    var body: some View {
        let view = editor.view
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top) {
                EventCalendarHeader(editor: $editor)
                Spacer()
                Button(action: handOver) {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                }
                .buttonStyle(.borderless)
                .help(L10n.event_more_options())
                .accessibilityLabel(L10n.event_more_options())
            }
            EventIconRow(systemImage: "textformat") {
                TextField(
                    L10n.event_title_label(),
                    text: Binding(get: { editor.view.title }, set: { editor.send(.title(title: $0)) }),
                    prompt: Text(L10n.event_title_placeholder())
                )
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .focused($titleFocused)
                .accessibilityIdentifier("event-title")
            }
            if view.offersInvitees {
                EventIconRow(systemImage: "person.2") {
                    if people {
                        VStack(alignment: .leading, spacing: 6) {
                            EventInviteesSection(editor: $editor, suggestionsFor: model.recipientSuggestions)
                        }
                    } else {
                        Button(L10n.event_add_attendees()) { people = true }
                            .buttonStyle(.link)
                            .accessibilityIdentifier("event-add-attendees")
                    }
                }
            }
            EventIconRow(systemImage: "clock") {
                EventTimeRow(editor: $editor, use24Hour: model.use24Hour)
            }
            if view.meeting != nil {
                EventIconRow(systemImage: "video") { EventMeetingPicker(editor: $editor).labelsHidden() }
            }
            EventIconRow(systemImage: "mappin.and.ellipse") {
                TextField(
                    L10n.event_location(),
                    text: Binding(
                        get: { editor.view.location }, set: { editor.send(.location(location: $0)) }
                    ),
                    prompt: Text(L10n.event_location())
                )
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("event-location")
            }
            EventIconRow(systemImage: "note.text") {
                // A few lines; the window's editor takes longer notes.
                TextField(
                    L10n.event_notes(),
                    text: Binding(get: { editor.view.notes }, set: { editor.send(.notes(notes: $0)) }),
                    prompt: Text(L10n.event_notes_placeholder()),
                    axis: .vertical
                )
                .lineLimit(2...5)
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("event-notes")
            }
            if let refusal {
                Text(refusal).font(.footnote).foregroundStyle(.red)
            }
            HStack {
                Button(L10n.event_more_options(), action: handOver)
                    .buttonStyle(.link)
                    .accessibilityIdentifier("event-more-options")
                Spacer()
                Button(L10n.action_discard(), action: discard)
                    .accessibilityIdentifier("event-discard")
                Button(L10n.action_save(), action: trySave)
                    .keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("event-save")
            }
        }
        .padding(14)
        .frame(width: 460)
        .recipientSuggestionLayer()
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("event-flyout")
        .onAppear { titleFocused = true }
    }

    /// More options: an address typed and not added goes with the draft, as Save would take it.
    private func handOver() {
        guard editor.takeTypedInvitee() else {
            people = true
            return
        }
        moreOptions()
    }

    private func trySave() {
        guard editor.takeTypedInvitee() else {
            people = true
            return
        }
        if let problem = editor.problem {
            refusal = problem
            if editor.view.problems.first == .title { titleFocused = true }
            return
        }
        save()
    }
}
#endif
