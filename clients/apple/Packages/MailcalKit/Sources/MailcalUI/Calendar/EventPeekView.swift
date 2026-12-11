// The peek (docs/event-editor.md §2): a popover beside the event a click opened, saying when it is,
// how it repeats and where, with Join, the answer to an invitation, and Edit and Delete. On one
// occurrence of a series, Edit and Delete each ask *This event · All events* as a menu, so the
// editor opens already scoped and a delete needs no second question (docs/calendar.md). The expand
// button opens the full detail.

#if os(macOS)
import MailcalBindings
import SwiftUI

struct EventPeekView: View {
    let detail: EventDetail
    let use24Hour: Bool
    /// Whether a calendar write is on its way, which holds the answer buttons back.
    let saving: Bool
    let expand: () -> Void
    let edit: (EventEditScope) -> Void
    let delete: (EventEditScope) -> Void
    let answer: (InvitationResponse, String) -> Void

    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top) {
                Text(detail.title.isEmpty ? L10n.event_no_title() : detail.title)
                    .font(.title3.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                Spacer()
                Button(action: expand) { Image(systemName: "arrow.up.left.and.arrow.down.right") }
                    .buttonStyle(.borderless)
                    .help(L10n.event_open_details())
                    .accessibilityLabel(L10n.event_open_details())
                    .accessibilityIdentifier("event-open-details")
            }
            EventIconRow(systemImage: "clock") {
                VStack(alignment: .leading, spacing: 2) {
                    Text(detailTime(
                        start: detail.start, end: detail.end, allDay: detail.allDay, use24Hour: use24Hour
                    ))
                    if detail.isRecurring {
                        Text(recurrenceText(detail.repeatSummary, isRecurring: true))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    }
                }
            }
            if let place = detail.displayLocation, !place.isEmpty {
                EventIconRow(systemImage: "mappin.and.ellipse") {
                    Text(place).foregroundStyle(.secondary).textSelection(.enabled)
                }
            }
            if let conference = detail.conferences.first, let join = conferenceJoinURL(conference) {
                EventIconRow(systemImage: "video") {
                    HStack {
                        Text(conferenceTitle(conference))
                        Spacer()
                        Button(L10n.event_join()) { openURL(join) }
                            .buttonStyle(.borderedProminent)
                            .accessibilityIdentifier("event-join")
                    }
                }
            }
            if let invitation = EventAnswer(detail: detail, saving: saving) {
                EventAnswerSection(answer: invitation, title: detail.title, onAnswer: answer)
            }
            if detail.canWrite {
                Divider()
                HStack {
                    Spacer()
                    EventWriteButtons(
                        asksAboutTheSeries: !detail.occurrenceStart.isEmpty,
                        isRecurring: detail.isRecurring,
                        edit: edit,
                        delete: delete
                    )
                }
            }
        }
        .padding(14)
        .frame(width: 380)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("event-peek")
    }
}

/// Edit and Delete for an event that can be written. On one occurrence of a series each is a menu
/// of *This event · All events*, the answer the editor opens scoped to or the delete writes, and
/// which replaces the confirmation a one-off delete asks for.
struct EventWriteButtons: View {
    let asksAboutTheSeries: Bool
    /// Whether the event repeats, so the one-off confirmation can say a delete takes the series.
    let isRecurring: Bool
    let edit: (EventEditScope) -> Void
    let delete: (EventEditScope) -> Void

    @State private var confirmingDelete = false

    var body: some View {
        HStack(spacing: 8) {
            if asksAboutTheSeries {
                Menu(L10n.action_delete()) {
                    Button(L10n.event_series_scope_this()) { delete(.thisEvent) }
                    Button(L10n.event_series_scope_all()) { delete(.allEvents) }
                }
                .fixedSize()
                .accessibilityIdentifier("event-delete")
                Menu(L10n.action_edit()) {
                    Button(L10n.event_series_scope_this()) { edit(.thisEvent) }
                    Button(L10n.event_series_scope_all()) { edit(.allEvents) }
                }
                .fixedSize()
                .accessibilityIdentifier("event-edit")
            } else {
                Button(L10n.action_delete(), role: .destructive) { confirmingDelete = true }
                    .accessibilityIdentifier("event-delete")
                Button(L10n.action_edit()) { edit(.allEvents) }
                    .keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("event-edit")
            }
        }
        .alert(L10n.event_delete_confirm(), isPresented: $confirmingDelete) {
            Button(L10n.action_delete(), role: .destructive) { delete(.allEvents) }
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: {
            if isRecurring { Text(L10n.event_series_note()) }
        }
    }
}
#endif
