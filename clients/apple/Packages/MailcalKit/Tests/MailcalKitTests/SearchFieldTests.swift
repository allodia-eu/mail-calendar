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
    /// A label pressed starts a search in the core (docs/search.md rule 15): the field shows the
    /// query the core runs and does not ask for it again.
    @Test func aSearchTheCoreStartedIsShownNotAskedAgain() {
        var field = SearchField()
        #expect(field.followCore("label:\"keyword:work\"") == "label:\"keyword:work\"")
        #expect(field.typed("label:\"keyword:work\"") == .nothing)
        #expect(field.typed("") == .leave)
    }

    /// The same query again, from the core or typed, changes nothing in the field.
    @Test func theQueryTheFieldHoldsIsNotShownAgain() {
        var field = SearchField()
        _ = field.typed("plan")
        #expect(field.followCore("plan") == nil)
        #expect(field.followCore("label:x") == "label:x")
        #expect(field.followCore("label:x") == nil)
    }

    /// When the core has left a search it started, the field empties; a query typed here is never
    /// emptied that way, since the core may not have run it yet.
    @Test func aSearchTheCoreLeftEmptiesTheFieldOnlyIfTheCoreStartedIt() {
        var core = SearchField()
        _ = core.followCore("label:x")
        #expect(core.followCore(nil) == "")
        #expect(!core.isActive)
        #expect(core.followCore(nil) == nil)

        var typed = SearchField()
        _ = typed.typed("plan")
        #expect(typed.followCore(nil) == nil)
        #expect(typed.isActive)
    }

    /// Typing over a query the core started makes it the field's own again.
    @Test func typingOverTheCoresQueryMakesItTheFields() {
        var field = SearchField()
        _ = field.followCore("label:x")
        #expect(field.typed("label:x plan") == .search)
        #expect(field.followCore(nil) == nil)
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
