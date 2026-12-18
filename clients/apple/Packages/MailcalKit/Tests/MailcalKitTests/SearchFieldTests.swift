// Which intent a change in the search field is (docs/search.md, rules 10 to 13), and when the
// recent searches show under it. Kept pure so it is tested without drawing a field.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct SearchFieldTests {

    @Test func typingSearchesOnceTheTextSettles() {
        var field = SearchField()
        #expect(field.typed("plan") == .search)
        #expect(field.query == "plan")
    }

    /// A picked search or a submitted form is written into the field, and the field's own
    /// debounce then reports that text again: the core is not asked twice.
    @Test func theTextAlreadyAskedForAsksNothing() {
        var field = SearchField()
        #expect(field.submitted("from:bob") == .submit)
        #expect(field.typed("from:bob") == .nothing)
    }

    /// A search the core started (a label pressed) is shown as already run: the field's debounce
    /// reporting it asks nothing, and emptying the field leaves it (docs/search.md rule 15).
    @Test func aSearchTheCoreStartedIsShownNotAskedAgain() {
        var field = SearchField()
        field.adopted("label:\"keyword:work\"")
        #expect(field.typed("label:\"keyword:work\"") == .nothing)
        #expect(field.typed("") == .leave)
    }

    @Test func emptyingAnActiveSearchLeavesIt() {
        var field = SearchField()
        _ = field.typed("plan")
        #expect(field.typed("") == .leave)
        #expect(!field.isActive)
    }

    /// The core reads a blank query as no search, so spaces leave search as emptying does.
    @Test func blankIsNoSearch() {
        var field = SearchField()
        _ = field.typed("plan")
        #expect(field.typed("   ") == .leave)
        #expect(field.typed("") == .nothing)
    }

    @Test func emptyingAFieldWithNoSearchAsksNothing() {
        var field = SearchField()
        #expect(field.typed("") == .nothing)
    }

    /// Enter on what is already on screen still records it.
    @Test func submittingTheSearchOnScreenStillRemembersIt() {
        var field = SearchField()
        _ = field.typed("plan")
        #expect(field.submitted("plan") == .submit)
    }

    @Test func submittingNothingIsEmptyingTheField() {
        var field = SearchField()
        _ = field.typed("plan")
        #expect(field.submitted(" ") == .leave)
        #expect(field.submitted("") == .nothing)
    }

    @Test func recentSearchesShowOnlyUnderAnEmptyFocusedField() {
        #expect(SearchField.offersRecent(focused: true, text: "", recent: 2))
        #expect(!SearchField.offersRecent(focused: false, text: "", recent: 2))
        #expect(!SearchField.offersRecent(focused: true, text: "p", recent: 2))
        #expect(!SearchField.offersRecent(focused: true, text: "", recent: 0))
    }

    @Test func everyScopeHasItsOwnName() {
        let scopes: [SearchScope] = [.currentFolder, .subfolders, .currentMailbox, .allMailboxes]
        #expect(scopes.map(SearchField.label) == [
            L10n.search_scope_current_folder(), L10n.search_scope_subfolders(),
            L10n.search_scope_current_mailbox(), L10n.search_scope_all_mailboxes(),
        ])
    }

    @Test func everyDatePresetHasItsOwnName() {
        #expect(searchDates().map(SearchField.label) == [
            L10n.search_date_any(), L10n.search_date_today(), L10n.search_date_last_7_days(),
            L10n.search_date_last_30_days(), L10n.search_date_last_12_months(),
        ])
    }
}
