// Where each layout puts the search controls (SearchControls.swift, docs/search.md). The Mac's field
// is in the window toolbar (Mailcal.Toolbar.swift): the scope menu at its start, the form's button
// at its end, the recent searches in a panel under it. A touch screen's is `.searchable` over the
// list: the scope menu and the form's button on a strip under it, the recent searches as the
// field's own suggestions, the form as a sheet.

import MailcalBindings
import SwiftUI

/// The search form's starting fields, one value per opening, so the sheet or popover reads the
/// fields it was opened with and never the previous opening's.
struct SearchFormSeed: Identifiable {
    let id = UUID()
    let form: SearchForm
}

extension ContentView {
    /// A search the person meant: Return in the field, a recent one picked, the form's Search.
    func runSearch(_ query: String) {
        model.submitSearch(query)
        searchText = query
    }

    /// Opens the form on what is in the field.
    func openSearchForm() {
        guard let form = model.app?.searchForm(query: searchText) else { return }
        searchFormSeed = SearchFormSeed(form: form)
    }

    func searchFormView(_ seed: SearchFormSeed) -> some View {
        SearchFormView(form: seed.form, scopes: model.searchScopes, onScope: model.setSearchScope) { form in
            searchFormSeed = nil
            runSearch(model.app?.searchQuery(form: form) ?? "")
        }
    }

    /// The recent searches, newest first, for as long as the field is empty and focused.
    @ViewBuilder var recentSearchRows: some View {
        ForEach(model.recentSearches, id: \.self) { query in
            RecentSearchRow(
                query: query,
                onPick: { runSearch(query) },
                onForget: { model.forgetSearch(query) }
            )
        }
    }

    #if os(macOS)
    @ViewBuilder var recentSearchesPanel: some View {
        if model.destination == .mail,
           SearchField.offersRecent(
               focused: searchFocused, text: searchText, recent: model.recentSearches.count)
        {
            VStack(alignment: .leading, spacing: 2) { recentSearchRows }
                .padding(8)
                .frame(width: 360)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator))
                .shadow(radius: 8, y: 2)
                .padding(.top, 4)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("search.recents")
        }
    }
    #endif

    #if os(iOS)
    /// The field's suggestions: the recent searches, while it is empty.
    @ViewBuilder var recentSearchSuggestions: some View {
        if SearchField.offersRecent(
            focused: searchPresented, text: searchText, recent: model.recentSearches.count)
        {
            recentSearchRows
        }
    }

    /// Under the field while search is up: the scope in force (`offersScopeMenu`), and the form
    /// at the end. One strip rather than the system scope bar, whose segments cut four scope names
    /// short on a phone.
    @ViewBuilder var searchScopeStrip: some View {
        if searchPresented || !searchText.isEmpty, let scopes = model.searchScopes,
           !scopes.offered.isEmpty
        {
            HStack {
                if Self.offersScopeMenu(text: searchText) {
                    SearchScopeMenuButton(menu: scopes, onChoose: model.setSearchScope)
                }
                Spacer()
                SearchOptionsButton(action: openSearchForm)
            }
            .padding(.horizontal, 16)
        }
    }

    /// On an iPad the scope menu waits for the first letter: opening a menu takes the focus from
    /// an empty field, its search ends, and the strip goes with the menu's pick. The form's Search
    /// in, opened by a button, chooses a scope before anything is typed there.
    static func offersScopeMenu(text: String) -> Bool {
        UIDevice.current.userInterfaceIdiom != .pad || !text.isEmpty
    }
    #endif
}
