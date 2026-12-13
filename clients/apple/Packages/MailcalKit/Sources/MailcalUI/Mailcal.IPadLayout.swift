// The iPad shell: the three-column and two-column splits. Split from Mailcal.Layout.swift, which
// holds the shared pane and the macOS split.

#if os(iOS)
import MailcalBindings
import SwiftUI

extension ContentView {
    /// iPad: sidebar | message list | reading, all visible at regular width, except on the
    /// calendar, which takes the whole width beside the sidebar (as on macOS) rather than being
    /// penned into the middle column with an empty reading pane beside it.
    @ViewBuilder var iPadLayout: some View {
        switch model.destination {
        case .calendar: iPadCalendarLayout
        case .contacts: iPadContactsLayout
        case .mail: iPadMailLayout
        }
    }

    /// Contacts as the three-column split, sidebar | people | detail. The same shape as mail,
    /// because it is the same kind of screen: a list you pick one row of.
    private var iPadContactsLayout: some View {
        NavigationSplitView {
            sidebarList(showsCalendarAndContacts: true)
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } content: {
            // The list carries its own title and search field, so the navigation bar stays out of
            // its way rather than showing the heading twice.
            contactsList
                .tracksSidebar(model)
                .navigationBarTitleDisplayMode(.inline)
                .navigationSplitViewColumnWidth(min: 300, ideal: 360, max: 460)
        } detail: {
            // The detail column for the banners, as on every split here: iPadOS shows it in every
            // orientation, so a banner there is on screen once and always.
            bannered(contactsDetailPane)
        }
    }

    /// The calendar as a two-column split, sidebar | full-width grid. Mirrors the macOS layout,
    /// where opening the calendar replaces both the list and the reading pane: a grid squeezed into
    /// the middle column, next to a "select a message" placeholder, wastes half an iPad.
    private var iPadCalendarLayout: some View {
        NavigationSplitView {
            sidebarList(showsCalendarAndContacts: true)
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } detail: {
            // The calendar puts its own title (the period on screen) and items in this bar.
            bannered(calendarDetail)
                .tracksSidebar(model)
                .navigationBarTitleDisplayMode(.inline)
        }
    }

    /// Mail as the three-column split, sidebar | message list | reading.
    private var iPadMailLayout: some View {
        NavigationSplitView {
            sidebarList(showsCalendarAndContacts: true)
                // Keep the accounts/folders sidebar compact so the message list gets more room.
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } content: {
            compactMessageList
                .tracksSidebar(model)
                .navigationTitle(currentFolderName)
                // Large, for the reason the iPhone's is: see phoneMail.
                .navigationBarTitleDisplayMode(.large)
                // The default content-column width is too narrow for a mail list (hard-truncated
                // subjects, wrapping dates), give it a comfortable width; the reading pane takes
                // whatever is left.
                .navigationSplitViewColumnWidth(min: 340, ideal: 420, max: 560)
                .toolbar {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        listViewMenuButton
                        // A phone has no modifier keys, so picking several messages is a mode:
                        // Select enters it, Done leaves it (`docs/list-selection.md`).
                        selectToggleButton
                        Button { beginNewMessage() } label: { Image(systemName: "square.and.pencil") }
                            .accessibilityLabel(L10n.action_compose())
                    }
                }
        } detail: {
            bannered(readingPane)
        }
    }
}

private extension View {
    /// Records whether the sidebar is beside this column, the one that follows it: the column sits
    /// at the window's leading edge exactly when the split view has hidden the sidebar, as it does
    /// in portrait. The sidebar cannot say so itself, because a hidden column keeps the frame it
    /// has when shown. While it is hidden the detail column draws the notice row (`bannered`).
    func tracksSidebar(_ model: MailboxModel) -> some View {
        onGeometryChange(for: Bool.self) { $0.frame(in: .global).minX < 1 } action: { atEdge in
            model.sidebarShown = !atEdge
        }
    }
}
#endif
