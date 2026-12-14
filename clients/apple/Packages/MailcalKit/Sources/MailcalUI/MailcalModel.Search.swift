// Searching mail (docs/search.md): the field's text as it settles, a search the person meant, the
// scope, and the recent searches. Which intent a change in the field is lives in SearchField.swift.

import Foundation
import MailcalBindings

/// How long the field stays quiet before the core is asked, matching Windows, Android and Linux
/// so a search costs the same on every platform.
private let searchDebounceMilliseconds = 250

extension MailboxModel {
    /// Run a ranked full-text search, or clear it (empty query) to return to the folder
    /// view. The engine ranks; the app maps the hits back to messages and re-notifies.
    ///
    /// **Typing does not mean searching** (`docs/search.md`). A search is a full-text query per
    /// account plus a store read per hit, so dispatching one per keystroke runs a word's worth
    /// of them at once, each slowing the others; the core drops the ones the next keystroke
    /// superseded, but they are still work nobody wanted. The core is asked once, when the
    /// typing stops.
    ///
    /// Clearing stays immediate: leaving search is a navigation, and waiting a quarter of a
    /// second to give the user their mailbox back would read as the app hesitating.
    func search(_ query: String) {
        searchDebounce?.cancel()
        searchDebounce = nil
        guard !query.isEmpty else {
            send(searchField.typed(query), query)
            return
        }
        searchDebounce = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(searchDebounceMilliseconds))
            guard !Task.isCancelled, let self else { return }
            send(searchField.typed(query), query)
        }
    }

    /// Return in the field, a recent search picked, or the form's Search: search for `query` now
    /// and remember it (rule 11). The caller writes `query` into the field too; the debounce that
    /// follows finds it already asked for.
    func submitSearch(_ query: String) {
        searchDebounce?.cancel()
        searchDebounce = nil
        send(searchField.submitted(query), query)
    }

    /// Narrow or widen search (rule 4), before or during one.
    func setSearchScope(_ scope: SearchScope) {
        app?.dispatch(intent: .setSearchScope(scope: scope))
    }

    /// Take `query` off the recent searches (rule 12): off the list on screen now, off the stored
    /// one when the core has it.
    func forgetSearch(_ query: String) {
        recentSearches.removeAll { $0 == query }
        app?.dispatch(intent: .forgetSearch(query: query))
    }

    /// Re-reads the recent searches, as the field takes the focus: one submitted since the last
    /// mailbox snapshot is not in `recentSearches` yet. Read from memory; cheap on this thread.
    func refreshRecentSearches() {
        recentSearches = app?.recentSearches() ?? []
    }

    private func send(_ ask: SearchAsk, _ query: String) {
        switch ask {
        case .nothing: break
        case .search: app?.dispatch(intent: .search(query: query))
        case .leave: app?.dispatch(intent: .search(query: nil))
        case .submit: app?.dispatch(intent: .submitSearch(query: query))
        }
    }
}
