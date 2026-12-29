// What a copy of the Mac app says keeps it current, and what only the Mac download may do: update
// itself, and sell through Allodia's own checkout.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@MainActor
private final class StubUpdater: MacDownloadUpdater {
    var canCheckForUpdates = true
    var checksAutomatically = false
    func checkForUpdates() {}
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
