// Where the calendar opens its event surfaces: on a Mac the flyout and the peek, each a popover
// pointing at what opened it, and the detail with Edit and Delete scoped as asked
// (docs/event-editor.md); elsewhere the detail sheet.

import MailcalBindings
import SwiftUI

#if os(macOS)
extension CalendarScreenView {
    /// The flyout under New event, at the next whole hour.
    func newEventFlyout(today: Date) {
        guard let surfaces, let draft = model.eventDraftNow(today) else { return }
        surfaces.point(at: .newEvent)
        surfaces.showFlyout(draft, at: .newEvent)
    }

    /// The flyout beside the slot a drag drew, which the grid holds drawn until it closes.
    func createFlyout(_ drag: CalendarDragState, anchor: Date) {
        guard let surfaces else { return }
        let preview = drag.preview()
        let days = model.calendarPage(from: anchor, columns: daysInWeek)?.days ?? []
        guard
            preview.day >= 0, preview.day < days.count,
            let draft = model.eventDraftNew(.slot(
                date: days[preview.day].date,
                startMinutes: UInt32(max(preview.startMinutes, 0)),
                endMinutes: UInt32(max(preview.endMinutes, 0))
            ))
        else {
            surfaces.dismiss()
            return
        }
        surfaces.showFlyout(draft, at: .newEvent)
    }

    /// The flyout over a month day a click picked: a whole-day event on that day.
    func dayFlyout(_ date: String) {
        guard let surfaces, let draft = model.eventDraftNew(.day(date: date)) else { return }
        surfaces.point(at: .day(date))
        surfaces.showFlyout(draft, at: .day(date))
    }

    /// Opens the scheduling screenshot's event in the editor window once the calendar holds it,
    /// and stops asking once it has.
    func continueShowcaseEdit() {
        guard let surfaces, let ref = ShowcaseMode.editingEvent,
              let draft = model.eventDraftEdit(ref, scope: .allEvents)
        else { return }
        ShowcaseMode.editingEvent = nil
        openEditorWindow(EventDraftEditor(draft), surfaces: surfaces, openWindow: openWindow)
    }

    /// The meeting screenshot's event, in the peek beside its block, as a click opens it.
    func openShowcaseEvent(_ ref: EventRefID) {
        surfaces?.peekWhenDrawn = ref
    }

    var detailOpen: Bool { surfaces?.detail != nil }

    /// The detail the peek's expand button opened.
    var detailBinding: Binding<EventRefID?> {
        Binding(get: { surfaces?.detail }, set: { surfaces?.detail = $0 })
    }

    /// Edit and Delete in the detail, as in the peek: on one occurrence, menus of *This event ·
    /// All events*, the editor opening in its window already scoped.
    func scopedDetailActions(_ ref: EventRefID) -> EventScopedActions? {
        guard let surfaces else { return nil }
        let openWindow = openWindow
        return EventScopedActions(
            edit: { scope in
                surfaces.detail = nil
                editEvent(ref, scope: scope, surfaces: surfaces, openWindow: openWindow)
            },
            delete: { scope in
                surfaces.detail = nil
                guard let detail = model.eventDetail(ref.account, ref.key, ref.occurrence) else { return }
                model.deleteEvent(
                    detail.account, detail.key,
                    occurrence: scope == .thisEvent ? detail.occurrenceStart : nil
                )
            }
        )
    }
}
#else
extension CalendarScreenView {
    /// The meeting screenshot's event, in the detail sheet a tap opens.
    func openShowcaseEvent(_ ref: EventRefID) {
        openEvent = ref
    }

    var detailOpen: Bool { false }

    var detailBinding: Binding<EventRefID?> { $openEvent }

    /// A phone asks the scope at Save and at Delete, so its detail's buttons are plain.
    func scopedDetailActions(_ ref: EventRefID) -> EventScopedActions? { nil }
}
#endif
