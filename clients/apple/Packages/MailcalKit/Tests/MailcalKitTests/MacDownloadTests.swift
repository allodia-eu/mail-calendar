// What a copy of the Mac app says keeps it current, and what only the Mac download may do: update
// itself, and sell through Allodia's own checkout.

import Foundation
import MailcalBindings
import Observation
import Testing

@testable import MailcalUI

@MainActor
@Observable
private final class StubUpdater: MacDownloadUpdater {
    var canCheckForUpdates = true
    var checksAutomatically = false
    var installsAutomatically = false
    var waiting: MacWaitingUpdate?
    var checks = 0
    var restarts = 0
    func checkForUpdates() { checks += 1 }
    func restartToUpdate() { restarts += 1 }
}

@MainActor
struct MacDownloadTests {
    /// The store's receipt is what tells an App Store copy from one built here, and neither is the
    /// download.
    @Test func theChannelIsReadFromTheCopyItself() throws {
        let bundle = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: bundle) }
        let store = bundle.appending(path: "Contents/_MASReceipt")
        try FileManager.default.createDirectory(at: store, withIntermediateDirectories: true)

        #expect(MacUpdateChannel.resolve(hasUpdater: false, bundle: bundle) == .none)
        try Data("receipt".utf8).write(to: store.appending(path: "receipt"))
        #expect(MacUpdateChannel.resolve(hasUpdater: false, bundle: bundle) == .appStore)
        #expect(MacUpdateChannel.resolve(hasUpdater: true, bundle: bundle) == .download)
    }

    /// The shop follows the channel: a build with no updater of its own is Apple's to sell in.
    @Test func onlyTheDownloadSellsThroughAllodiasCheckout() {
        #expect(!AppSession().model.sellsThroughAllodiaCheckout)
        #expect(AppSession(updater: StubUpdater()).model.sellsThroughAllodiaCheckout)
    }

    /// Only a version already on this Mac is said to install on quit, and a restart is offered only
    /// while it would close nothing being written.
    @Test func aWaitingUpdateIsReportedAsFarAsItHasCome() {
        let ready = MacWaitingUpdate.installsOnQuit(version: "1.2")
        #expect(ready.reported(writing: false) == .installsOnQuit(version: "1.2", canRestart: true))
        #expect(ready.reported(writing: true) == .installsOnQuit(version: "1.2", canRestart: false))
        #expect(
            MacWaitingUpdate.available(version: "1.2").reported(writing: false)
                == .available(version: "1.2"))
    }

    #if os(macOS)
    /// A restart would close the message, whichever window it is written in.
    @Test func aMessageOpenInTheMainWindowIsBeingWritten() {
        let session = AppSession()
        session.drafts.inMainWindow = true
        #expect(session.writing)
        session.drafts.inMainWindow = false
        #expect(!session.writing)
    }
    #endif

    /// A notice's buttons reach the updater, and a build without one ignores them.
    @Test func theNoticesButtonsReachTheUpdater() async {
        let updater = StubUpdater()
        let notice = Notice(
            id: "update", kind: .updateWaiting(update: .installsOnQuit(version: "1.2", canRestart: true)),
            title: NoticeText(key: "notice_update_ready_version", args: ["version": "1.2"]),
            detail: nil, severity: .informational, screens: .everywhere, account: nil, mark: nil,
            action: .restartToUpdate, actionLabel: nil, dismissible: true, remedyFailed: false)
        await AppSession(updater: updater).model.runNoticeAction(notice, .viewUpdate) { _ in }
        #expect(updater.checks == 1)
        await AppSession(updater: updater).model.runNoticeAction(notice, .restartToUpdate) { _ in }
        #expect(updater.restarts == 1)
        await AppSession().model.runNoticeAction(notice, .restartToUpdate) { _ in }
        #expect(updater.restarts == 1)
    }

    /// A payment page opens once for each time the core names one, and never in a build the App
    /// Store distributes, where it would be an external purchase link.
    @Test func aPaymentPageOpensOnceAndOnlyInTheDownload() {
        let card = AllodiaSubscriptionCard(
            state: .checking, outcome: nil,
            checkoutPage: AllodiaCheckoutPage(id: 2, url: "https://pay.test.local/session"))
        #expect(allodiaCheckoutPageToOpen(card, opened: 1, sellsHere: true)?.id == 2)
        #expect(allodiaCheckoutPageToOpen(card, opened: 2, sellsHere: true) == nil)
        #expect(allodiaCheckoutPageToOpen(card, opened: 1, sellsHere: false) == nil)
        #expect(allodiaCheckoutPageToOpen(nil, opened: 0, sellsHere: true) == nil)
    }

    /// Each period carries its own price, in the currency the service named.
    @Test func eachPeriodIsPricedFromTheCard() {
        let offers = allodiaCheckoutOffers(
            AllodiaPrices(monthlyInCents: 249, yearlyInCents: 2499, currency: "EUR"))
        #expect(offers.map(\.plan) == [.yearly, .monthly])
        #expect(offers.allSatisfy { $0.store == .allodia })
        #expect(offers[0].displayPrice.contains("24"))
        #expect(offers[1].displayPrice.contains("2"))
        #expect(offers[0].displayPrice != offers[1].displayPrice)
    }
}
