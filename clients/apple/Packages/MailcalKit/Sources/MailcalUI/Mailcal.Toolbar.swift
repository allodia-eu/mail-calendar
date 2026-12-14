// The macOS window toolbar: the search field centred over the window on mail, New Mail in the
// leading corner elsewhere. Its own file so Mailcal.Layout.swift stays under the repo line limit.
//
// A window toolbar rather than controls inside a pane, because it is the only surface on macOS
// that is *the window's* own top row. The traffic lights already own the leading corner, so a
// button placed at the top of the sidebar would either sit under them or be offset by hand from
// a size the system owns; the toolbar reserves that space itself. Centring is the same argument:
// the field belongs to the window, not to the message list, and only the toolbar has a centre
// that is not a pane's.

#if os(macOS)
import MailcalBindings
import SwiftUI

extension ContentView {
    @ToolbarContentBuilder var windowToolbar: some ToolbarContent {
        // Mail keeps the search field here and New Mail on the command bar beneath this row
        // (Mailcal.CommandBar.swift). The calendar and contacts keep New Mail here instead, so
        // writing a message is one click from anywhere and this row is never empty, which would
        // change the titlebar's height between surfaces.
        if model.destination == .mail {
            ToolbarItem(placement: .principal) { toolbarSearchField }
        } else {
            ToolbarItem(placement: .navigation) { toolbarNewMail }
        }
    }

    private var toolbarNewMail: some View {
        Button {
            // Mail first: on macOS the composer takes the reading pane's place, and that pane
            // exists only on the mail surface, so writing from the calendar has to bring the
            // mailbox back with it or the draft would open behind the grid.
            showMail()
            beginNewMessage()
        } label: {
            // Two nudges, both measured against the window buttons rather than judged.
            //
            // Trailing: a glyph's bounding box carries its own air and a word's does not, so the
            // toolbar's equal insets read as tight after the word.
            //
            // Bottom: SwiftUI centres the label's *line box*, which reserves descender depth that
            // "New Mail" never uses, so the ink it draws sits 1.5 pt below the capsule's centre;
            // the item's height is the toolbar's and does not grow, so padding under the label
            // lifts what you can see onto the line the close, minimise and zoom buttons are on.
            Label(L10n.action_compose(), systemImage: "square.and.pencil")
                .padding(.trailing, 2)
                .padding(.bottom, 3)
        }
        // Word and glyph together. A macOS toolbar draws a `Label` icon-only by default.
        .labelStyle(.titleAndIcon)
        .help(L10n.action_compose())
    }

    /// The search field, as it was in the message list's header: the same control, the same
    /// dispatch, in the window's centre rather than above one column.
    private var toolbarSearchField: some View {
        HStack(spacing: 6) {
            // The scope menu at the start of the field (`docs/search.md`, rule 4), up whether or
            // not anything is typed, so the scope can be chosen first.
            if let scopes = model.searchScopes, !scopes.offered.isEmpty {
                SearchScopeMenuButton(menu: scopes, onChoose: model.setSearchScope)
                Divider().frame(height: 14)
            }
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            ToolbarSearchTextField(text: $searchText) { focused in
                searchFocused = focused
                if focused { model.refreshRecentSearches() }
            } onSubmit: {
                runSearch(searchText)
            }
            .onChange(of: searchText) { _, query in model.search(query) }
            // The way out of search, and the only one this layout has: the phone's field carries
            // its own and the sidebar's back gesture is not on screen here. Emptying the field is
            // what leaves search (`onChange` above dispatches the clear), so the button has one
            // job and the core has one route in.
            if !searchText.isEmpty {
                Button { searchText = "" } label: {
                    Image(systemName: "xmark.circle.fill")
                }
                .buttonStyle(.plain)
                .foregroundStyle(.secondary)
                .accessibilityLabel(L10n.search_clear())
                .help(L10n.search_clear())
            }
            SearchOptionsButton(action: openSearchForm)
                .foregroundStyle(.secondary)
                .popover(item: $searchFormSeed, arrowEdge: .bottom) { seed in searchFormView(seed) }
        }
        // Padding only, and no background of our own: the toolbar draws the item its own
        // capsule and hugs whatever is inside it, so a second one nests a pill in a pill, and
        // with no padding at all the magnifying glass sits hard against the rounded edge.
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .frame(minWidth: 280, idealWidth: 460, maxWidth: 560)
    }
}

/// The toolbar's text field, holding its own focus state and reporting it: a `@FocusState` the
/// content view declares does not follow a field the window toolbar hosts.
private struct ToolbarSearchTextField: View {
    @Binding var text: String
    let onFocus: (Bool) -> Void
    let onSubmit: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        TextField(L10n.search_placeholder(), text: $text)
            .textFieldStyle(.plain)
            .focused($focused)
            .onSubmit(onSubmit)
            .onChange(of: focused) { _, now in onFocus(now) }
    }
}
#endif
