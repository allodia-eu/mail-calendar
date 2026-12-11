// The core's event draft, as the desktop's flyout and editor window open and save it
// (docs/event-editor.md §1).

import Foundation
import MailcalBindings

extension MailboxModel {
    /// A new event at `at`, on the default calendar; `nil` when no calendar can take one.
    func eventDraftNew(_ at: EventDraftAt) -> EventDraft? {
        app?.eventDraftNew(at: at)
    }

    /// A new event from the New event button: the core puts it at the next whole hour.
    func eventDraftNow(_ now: Date) -> EventDraft? {
        let parts = gridCalendar.dateComponents([.hour, .minute], from: now)
        return eventDraftNew(.now(
            date: isoDate(now, calendar: gridCalendar),
            minutes: UInt32((parts.hour ?? 0) * 60 + (parts.minute ?? 0))
        ))
    }

    /// An edit of the event `ref` names, already scoped; `nil` when it is gone or cannot be
    /// written.
    func eventDraftEdit(_ ref: EventRefID, scope: EventEditScope) -> EventDraft? {
        app?.eventDraftEdit(
            account: ref.account, key: ref.key,
            occurrence: ref.occurrence.isEmpty ? nil : ref.occurrence, scope: scope
        )
    }

    /// What saving `editor` over its whole series would cost the occurrences changed on their own,
    /// or `nil` when there is nothing to say.
    func eventDraftSeriesWarning(_ editor: EventDraftEditor) -> SeriesEditWarning? {
        app?.eventDraftSeriesWarning(draft: editor.draft)
    }

    /// Dispatches what Save builds from `editor`; `false` while its view lists a problem.
    @discardableResult
    func saveEventDraft(_ editor: EventDraftEditor) -> Bool {
        guard let intent = editor.save else { return false }
        app?.dispatch(intent: intent)
        return true
    }

    /// Dispatches the action bar's Delete for `editor`: what the window edits, in the scope chosen
    /// at Edit. Nothing for a new event.
    func deleteEventDraft(_ editor: EventDraftEditor) {
        guard let intent = eventDraftDelete(draft: editor.draft) else { return }
        app?.dispatch(intent: intent)
    }
}
