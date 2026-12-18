// What a change in the search field asks the core for (docs/search.md, rules 10 to 13), and when
// it offers the recent searches under it.
//
// The search itself is the core's: the query, the scope, which searches are recent and what the
// form's fields mean as a query. This only decides which intent a change in the field is, so the
// field cannot ask twice for the text it already asked for: a picked search or a submitted form is
// written into the field, and the field's own debounce then reports that same text again.

import MailcalBindings

/// What a change in the search field asks the core for.
enum SearchAsk: Equatable {
    /// Nothing: the core already has this text, or there was no search to leave.
    case nothing
    /// `Intent.search(query)`: typing, once it has settled.
    case search
    /// `Intent.search(nil)`: the field is blank, so search is left.
    case leave
    /// `Intent.submitSearch(query)`: run now and remember it.
    case submit
}

/// The search field's state: the text the core was last asked about, or last started itself.
struct SearchField {
    private(set) var query = ""
    /// Whether `query` is one the core started (a label pressed) rather than one typed here.
    private var fromCore = false

    /// Whether a search is running. Blank, not empty: the core reads a whitespace-only query as no
    /// search at all.
    var isActive: Bool { !query.allSatisfy(\.isWhitespace) }

    /// The field holds `text` once typing has settled, or at once when it was emptied.
    mutating func typed(_ text: String) -> SearchAsk {
        guard text != query else { return .nothing }
        let wasActive = isActive
        query = text
        fromCore = false
        if isActive { return .search }
        return wasActive ? .leave : .nothing
    }

    /// Follows the query the core says is in force, on every mailbox snapshot, and returns the text
    /// the field is to show, or `nil` to leave it. One the core started (a label pressed,
    /// docs/search.md rule 15) is shown as already running; when the core has left such a search
    /// the field empties. A query typed here is never emptied this way, since the core may not
    /// have run it yet.
    mutating func followCore(_ inForce: String?) -> String? {
        switch inForce {
        case let core? where core != query:
            query = core
            fromCore = true
            return core
        case nil where fromCore && isActive:
            query = ""
            fromCore = false
            return ""
        default:
            return nil
        }
    }

    /// Return in the field, a recent search picked, or the form's Search, with `text`. A blank
    /// one is the field emptied, not a search to remember.
    mutating func submitted(_ text: String) -> SearchAsk {
        guard !text.allSatisfy(\.isWhitespace) else { return typed(text) }
        query = text
        fromCore = false
        return .submit
    }

    /// Whether the recent searches show under the field: it has the focus, it is empty, and
    /// there is one to show.
    static func offersRecent(focused: Bool, text: String, recent: Int) -> Bool {
        focused && text.isEmpty && recent > 0
    }

    /// A scope's name, in the menu and on the control that opens it.
    static func label(_ scope: SearchScope) -> String {
        switch scope {
        case .currentFolder: L10n.search_scope_current_folder()
        case .subfolders: L10n.search_scope_subfolders()
        case .currentMailbox: L10n.search_scope_current_mailbox()
        case .allMailboxes: L10n.search_scope_all_mailboxes()
        }
    }

    /// A date preset's name, in the form's Date.
    static func label(_ date: SearchDate) -> String {
        switch date {
        case .any: L10n.search_date_any()
        case .today: L10n.search_date_today()
        case .last7Days: L10n.search_date_last_7_days()
        case .last30Days: L10n.search_date_last_30_days()
        case .last12Months: L10n.search_date_last_12_months()
        }
    }
}
