// The "older mail on the server" notice's decisions (docs/folder-pane.md, rule 36), kept pure so
// they are tested without drawing a list.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct MoreOnServerNoticeTests {

    private func more(canFetchOlder: Bool = true, fetching: Bool = false) -> MoreOnServer {
        MoreOnServer(
            account: "acct", folder: "inbox", months: 3,
            canFetchOlder: canFetchOlder, fetching: fetching)
    }

    @Test func footerIsHiddenWithoutMoreOnServer() {
        #expect(!MoreOnServerNotice.footerShown(more: nil, rowCount: 5, total: 5))
    }

    @Test func footerIsHiddenWhileLocalRowsRemain() {
        #expect(!MoreOnServerNotice.footerShown(more: more(), rowCount: 5, total: 9))
    }

    @Test func footerIsHiddenWithNoRows() {
        #expect(!MoreOnServerNotice.footerShown(more: more(), rowCount: 0, total: 0))
    }

    @Test func footerIsShownAtTheEndOfTheRows() {
        #expect(MoreOnServerNotice.footerShown(more: more(), rowCount: 5, total: 5))
    }

    @Test func fetchIsAbsentWhenTheFolderCannotBeDeepened() {
        #expect(!MoreOnServerNotice.offersFetch(more(canFetchOlder: false)))
        #expect(MoreOnServerNotice.offersFetch(more()))
    }

    @Test func fetchIsDisabledAndSpinsWhileFetching() {
        #expect(MoreOnServerNotice.fetchEnabled(more()))
        #expect(!MoreOnServerNotice.fetchEnabled(more(fetching: true)))
        #expect(MoreOnServerNotice.fetchSpins(more(fetching: true)))
        #expect(!MoreOnServerNotice.fetchSpins(more()))
    }

    /// The spinner says nothing to VoiceOver, so the button's name says the fetch is running.
    @Test func fetchSaysItIsRunningToVoiceOver() {
        #expect(MoreOnServerNotice.fetchAccessibilityLabel(more(fetching: true)) == L10n.mailbox_more_fetching())
        #expect(MoreOnServerNotice.fetchAccessibilityLabel(more()) == L10n.mailbox_more_fetch())
    }

    @Test func emptyStateOffersFetchAndFolderCopyWhenTheFolderCanBeDeepened() {
        #expect(MoreOnServerNotice.emptyStateFetch(more()) != nil)
        #expect(MoreOnServerNotice.emptyBody(more()) == L10n.mailbox_empty_windowed_folder_body())
    }

    @Test func emptyStateIsUnchangedWithoutAFetch() {
        let cases: [MoreOnServer?] = [nil, more(canFetchOlder: false)]
        for m in cases {
            #expect(MoreOnServerNotice.emptyStateFetch(m) == nil)
            #expect(MoreOnServerNotice.emptyBody(m) == L10n.mailbox_empty_windowed_body())
        }
    }
}
