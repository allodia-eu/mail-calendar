// The desktop's three event surfaces (docs/event-editor.md §2): the flyout and the peek, each a
// popover pointing at what opened it, and the editor window. One object for the main window and
// the editor's own window, so More options and Edit hand a draft from one to the other.

#if os(macOS)
import MailcalBindings
import SwiftUI

@MainActor
@Observable
public final class EventSurfaces {
    /// Where the surfaces read the store and send their writes.
    let model: MailboxModel

    /// What a popover points at.
    enum Anchor: Equatable {
        /// A rectangle in one week of the time grid, in that week's own coordinates: the slot a
        /// drag drew, or the block a click opened.
        case grid(week: Int, rect: CGRect)
        /// An event's block in one week of the time grid, found again on every frame: a peek
        /// opened without a click, which may open before the grid has settled its zoom.
        case block(week: Int, EventRefID)

        /// Whether the time grid draws the popover pointing here.
        var isInGrid: Bool {
            switch self {
            case .grid, .block: true
            case .event, .newEvent, .day: false
            }
        }
        /// An event drawn as a view of its own: an all-day bar, a month chip, an agenda row.
        case event(EventRefID)
        /// The New event button.
        case newEvent
        /// A day of the month grid, by its ISO date.
        case day(String)
    }

    /// The quick-create flyout's draft, while it is open.
    var flyout: EventDraftEditor?
    /// The event the peek is about, while it is open.
    private(set) var peek: EventRefID?
    /// What the open popover points at.
    private(set) var anchor: Anchor?
    /// Where the next popover points, set by the surface a click landed on before it asks for one.
    private var pointed: Anchor?
    /// The slot a drag drew, kept drawn until the flyout pointing at it closes.
    private(set) var heldSlot: (week: Int, drag: CalendarDragState)?
    /// The draft the editor window opens on, from More options or Edit; `nil` while none is open.
    private(set) var window: EventDraftEditor?
    /// Whether the editor window is up, so a second draft does not replace the first.
    private(set) var windowOpen = false
    /// The event the full detail is open on, from the peek's expand button.
    var detail: EventRefID?
    /// An event to open the peek on once the grid has drawn its block: the meeting screenshot's.
    var peekWhenDrawn: EventRefID?

    init(model: MailboxModel) {
        self.model = model
    }

    /// Notes where the popover a click is about to ask for should point.
    func point(at anchor: Anchor) {
        pointed = anchor
    }

    /// Holds the slot a drag drew, and points the flyout at it.
    func hold(slot drag: CalendarDragState, week: Int, rect: CGRect) {
        heldSlot = (week, drag)
        pointed = .grid(week: week, rect: rect)
    }

    func showFlyout(_ draft: EventDraft, at fallback: Anchor) {
        peek = nil
        flyout = EventDraftEditor(draft)
        anchor = pointed ?? fallback
        pointed = nil
    }

    func showPeek(_ ref: EventRefID) {
        flyout = nil
        heldSlot = nil
        peek = ref
        anchor = pointed ?? .event(ref)
        pointed = nil
    }

    /// Whether a popover points at `anchor`.
    func presents(at anchor: Anchor) -> Bool {
        self.anchor == anchor && (flyout != nil || peek != nil)
    }

    /// Closes the open popover, and lets go of the slot it pointed at.
    func dismiss() {
        flyout = nil
        peek = nil
        anchor = nil
        pointed = nil
        heldSlot = nil
    }

    /// Hands `editor` to the editor window, unless one is already open; `false` then, and the
    /// window in front is brought forward instead.
    func handToWindow(_ editor: EventDraftEditor) -> Bool {
        guard !windowOpen else { return false }
        window = editor
        return true
    }

    /// The editor window takes the draft handed to it; `nil` when there is none.
    func windowOpened() -> EventDraftEditor? {
        guard let window else { return nil }
        windowOpen = true
        self.window = nil
        return window
    }

    func windowClosed() {
        windowOpen = false
        window = nil
    }
}

extension View {
    /// Shows the flyout or the peek here while it points at `anchor`; `rect`, in this view's
    /// coordinates, is where the arrow goes, the whole view when it is `nil`.
    func eventSurfacePopover(
        _ anchor: EventSurfaces.Anchor, rect: CGRect? = nil, edge: Edge = .trailing
    ) -> some View {
        modifier(EventSurfacePopover(anchor: anchor, rect: rect, edge: edge))
    }
}

private struct EventSurfacePopover: ViewModifier {
    let anchor: EventSurfaces.Anchor
    let rect: CGRect?
    let edge: Edge

    @Environment(EventSurfaces.self) private var surfaces: EventSurfaces?

    func body(content: Content) -> some View {
        if let surfaces {
            content.popover(
                isPresented: Binding(
                    get: { surfaces.presents(at: anchor) },
                    set: { if !$0, surfaces.anchor == anchor { surfaces.dismiss() } }
                ),
                attachmentAnchor: rect.map { .rect(.rect($0)) } ?? .rect(.bounds),
                arrowEdge: edge
            ) {
                EventSurfaceContent(surfaces: surfaces)
            }
        } else {
            content
        }
    }
}
#endif
