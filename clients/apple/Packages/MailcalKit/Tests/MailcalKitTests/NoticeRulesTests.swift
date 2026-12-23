// Which of the core's notices each screen draws, what an account carries, what is announced, and
// the words (docs/notices.md). The core ranks; these hold the client to its order.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct NoticeRulesTests {
    private func notice(
        _ id: String,
        _ screens: NoticeScreens,
        account: String? = nil,
        severity: NoticeSeverity = .degraded,
        failed: Bool = false,
        detail: NoticeText? = nil,
        kind: NoticeKind = .offline,
        action: NoticeAction? = nil,
        actionOnPage: Bool = true
    ) -> Notice {
        Notice(
            id: id,
            kind: kind,
            title: NoticeText(key: "notice_offline", args: [:]),
            detail: detail,
            severity: severity,
            screens: screens,
            account: account,
            mark: account.map { _ in NoticeText(key: "notice_mark_signin_expired", args: [:]) },
            action: action,
            actionLabel: action.map { _ in NoticeText(key: "notice_action_retry", args: [:]) },
            actionOnPage: actionOnPage,
            dismissible: false,
            remedyFailed: failed
        )
    }

    @Test func aScreenShowsItsOwnAndEverywhereNoticesInTheCoresOrder() {
        let ranked = [
            notice("calendar", .calendar),
            notice("mail", .mail),
            notice("everywhere", .everywhere),
            notice("contacts", .contacts),
        ]
        #expect(NoticeRules.shown(ranked, on: .mail).map(\.id) == ["mail", "everywhere"])
        #expect(NoticeRules.shown(ranked, on: .calendar).map(\.id) == ["calendar", "everywhere"])
        #expect(NoticeRules.shown(ranked, on: .contacts).map(\.id) == ["everywhere", "contacts"])
    }

    @Test func anAccountsPageLeavesOffOnlyTheButtonTheCoreSaysItDoesNotOffer() {
        let opens = notice(
            "a-signin", .everywhere, account: "a", action: .openAccountSettings, actionOnPage: false)
        let signs = notice("b-signin", .everywhere, account: "b", action: .signInAgain)
        #expect(NoticeRules.action(opens, onAccountPage: true) == nil)
        #expect(NoticeRules.action(opens, onAccountPage: false) == .openAccountSettings)
        #expect(NoticeRules.action(signs, onAccountPage: true) == .signInAgain)
    }

    /// A Zoom sign-in Zoom refused names no mail account: it is drawn on every screen, in words the
    /// generated lookup has, with Connect Zoom on an account's page too.
    @Test func aZoomSignInThatEndedReadsAndOffersConnectZoomEverywhere() {
        let ended = notice(
            "zoom", .everywhere, kind: .zoomSignInEnded(address: "a@example.com"),
            action: .connectZoom)
        for screen in [AppDestination.mail, .calendar, .contacts] {
            #expect(NoticeRules.shown([ended], on: screen).map(\.id) == ["zoom"])
        }
        #expect(NoticeRules.action(ended, onAccountPage: false) == .connectZoom)
        #expect(NoticeRules.action(ended, onAccountPage: true) == .connectZoom)
        #expect(
            NoticeRules.text(NoticeText(key: "notice_zoom_sign_in_ended", args: ["address": "a@example.com"]))
                == L10n.notice_zoom_sign_in_ended(address: "a@example.com"))
        #expect(
            NoticeRules.text(NoticeText(key: "notice_detail_zoom_sign_in_ended", args: [:]))
                == L10n.notice_detail_zoom_sign_in_ended())
        #expect(
            NoticeRules.text(NoticeText(key: "notice_action_connect_zoom", args: [:]))
                == L10n.notice_action_connect_zoom())
    }

    /// A sign-in the Keychain was refused for: drawn on every screen and on its account's page, in
    /// words the generated lookup has, with Try again on both.
    @Test func aSignInThatIsNotSavedReadsAndOffersTryAgainEverywhere() {
        let unsaved = notice(
            "not-saved", .everywhere, account: "a",
            kind: .signInNotSaved(address: "a@example.com"), action: .retry)
        for screen in [AppDestination.mail, .calendar, .contacts] {
            #expect(NoticeRules.shown([unsaved], on: screen).map(\.id) == ["not-saved"])
        }
        #expect(NoticeRules.action(unsaved, onAccountPage: false) == .retry)
        #expect(NoticeRules.action(unsaved, onAccountPage: true) == .retry)
        #expect(
            NoticeRules.text(NoticeText(key: "notice_sign_in_not_saved", args: ["address": "a@example.com"]))
                == L10n.notice_sign_in_not_saved(address: "a@example.com"))
        #expect(
            NoticeRules.text(NoticeText(key: "notice_detail_sign_in_not_saved", args: [:]))
                == L10n.notice_detail_sign_in_not_saved())
        #expect(
            NoticeRules.text(NoticeText(key: "notice_mark_sign_in_not_saved", args: [:]))
                == L10n.notice_mark_sign_in_not_saved())
    }

    @Test func anAccountCarriesEveryNoticeAboutItWhateverItsScreen() {
        let ranked = [
            notice("a-calendar", .calendar, account: "a"),
            notice("b-mail", .mail, account: "b"),
            notice("app", .everywhere),
            notice("a-mail", .mail, account: "a"),
        ]
        #expect(NoticeRules.about("a", in: ranked).map(\.id) == ["a-calendar", "a-mail"])
        #expect(NoticeRules.about("c", in: ranked).isEmpty)
    }

    @Test func settingsDrawsTheFirstEverywhereNoticeLeavingOutTheOpenAccountsOwn() {
        let ranked = [
            notice("a-mail", .mail, account: "a"),
            notice("a-everywhere", .everywhere, account: "a"),
            notice("not-saved", .everywhere, kind: .settingsNotSaved),
        ]
        #expect(NoticeRules.settings(ranked, openAccount: nil)?.id == "a-everywhere")
        #expect(NoticeRules.settings(ranked, openAccount: "b")?.id == "a-everywhere")
        #expect(NoticeRules.settings(ranked, openAccount: "a")?.id == "not-saved",
                "the account's page lists its own notices")
        #expect(NoticeRules.settings([notice("mail", .mail)], openAccount: nil) == nil,
                "a notice for one screen stays on that screen")
    }

    @Test func anAccountRowSaysTheFewWordsOrHowManyThereAre() {
        let one = [notice("a-mail", .mail, account: "a")]
        #expect(NoticeRules.rowLabel(one) == L10n.notice_mark_signin_expired())
        let two = one + [notice("a-calendar", .calendar, account: "a")]
        #expect(NoticeRules.rowLabel(two) == L10n.notices_account_count(count: 2))
        #expect(NoticeRules.rowLabel([]) == nil)
    }

    @Test func onlyANoticeNotInForceBeforeIsAnnounced() {
        let before = [notice("a", .mail), notice("b", .mail)]
        let after = [notice("b", .mail), notice("c", .mail)]
        #expect(NoticeRules.raised(after, since: before).map(\.id) == ["c"])
        #expect(NoticeRules.raised(after, since: after).isEmpty, "a redraw announces nothing")
    }

    @Test func theWordsComeFromTheGeneratedLookup() {
        let title = NoticeText(key: "notice_signin_expired", args: ["address": "anna@example.org"])
        #expect(NoticeRules.text(title) == L10n.notice_signin_expired(address: "anna@example.org"))
    }

    @Test func aFailedRemedyIsSaidInPlaceOfTheDetail() {
        let why = NoticeText(key: "notice_detail_unreachable_calendar", args: [:])
        #expect(NoticeRules.detail(notice("a", .calendar, detail: why))
            == L10n.notice_detail_unreachable_calendar())
        #expect(NoticeRules.detail(notice("a", .calendar, failed: true, detail: why))
            == L10n.notices_remedy_failed())
        #expect(NoticeRules.detail(notice("a", .calendar)) == nil)
    }

    @Test func eachSeverityHasItsOwnShapeAndOnlyBlockedTheWarningColour() {
        let severities: [NoticeSeverity] = [.blocked, .degraded, .informational]
        #expect(Set(severities.map(NoticeRules.symbol)).count == 3)
        #expect(severities.filter(NoticeRules.isWarning) == [.blocked])
    }
}
