// What the event popover holds, the flyout or the peek, and where their buttons go: a save to the
// core, a draft to the editor window, a delete with the scope picked.

#if os(macOS)
import MailcalBindings
import SwiftUI

struct EventSurfaceContent: View {
    let surfaces: EventSurfaces

    @Environment(\.openWindow) private var openWindow

    private var model: MailboxModel { surfaces.model }

    var body: some View {
        if let flyout = surfaces.flyout {
            EventFlyoutView(
                editor: Binding(
                    // The popover still draws while it closes, after the draft has gone.
                    get: { surfaces.flyout ?? flyout },
                    set: { if surfaces.flyout != nil { surfaces.flyout = $0 } }
                ),
                model: model,
                moreOptions: {
                    guard let draft = surfaces.flyout else { return }
                    surfaces.dismiss()
                    openEditorWindow(draft, surfaces: surfaces, openWindow: openWindow)
                },
                discard: { surfaces.dismiss() },
                save: {
                    if let draft = surfaces.flyout { model.saveEventDraft(draft) }
                    surfaces.dismiss()
                }
            )
        } else if let ref = surfaces.peek {
            peek(ref)
        }
    }

    @ViewBuilder
    private func peek(_ ref: EventRefID) -> some View {
        // Read again whenever the calendar changes, so an answer given here shows once the server
        // holds it.
        let _ = model.calendarVersion
        if let detail = model.eventDetail(ref.account, ref.key, ref.occurrence) {
            EventPeekView(
                detail: detail,
                use24Hour: model.use24Hour,
                saving: model.calendarWriteStatus == .saving,
                expand: {
                    surfaces.dismiss()
                    surfaces.detail = ref
                },
                edit: { scope in
                    surfaces.dismiss()
                    editEvent(ref, scope: scope, surfaces: surfaces, openWindow: openWindow)
                },
                delete: { scope in
                    surfaces.dismiss()
                    model.deleteEvent(
                        detail.account, detail.key,
                        occurrence: scope == .thisEvent ? detail.occurrenceStart : nil
                    )
                },
                answer: { response, subject in
                    if response == .decline { surfaces.dismiss() }
                    model.respondToEvent(detail.account, detail.key, response, replySubject: subject)
                }
            )
        } else {
            // Gone from the store since it was clicked: nothing to say about it.
            Color.clear.frame(width: 1, height: 1).onAppear { surfaces.dismiss() }
        }
    }
}

/// Opens the editor window on an edit of `ref`, scoped as asked.
@MainActor
func editEvent(
    _ ref: EventRefID, scope: EventEditScope, surfaces: EventSurfaces, openWindow: OpenWindowAction
) {
    guard let draft = surfaces.model.eventDraftEdit(ref, scope: scope) else { return }
    openEditorWindow(EventDraftEditor(draft), surfaces: surfaces, openWindow: openWindow)
}

/// Opens the editor window on `editor`, or brings forward the one already open.
@MainActor
func openEditorWindow(
    _ editor: EventDraftEditor, surfaces: EventSurfaces, openWindow: OpenWindowAction
) {
    _ = surfaces.handToWindow(editor)
    openWindow(id: DesktopWindow.event)
}
#endif
