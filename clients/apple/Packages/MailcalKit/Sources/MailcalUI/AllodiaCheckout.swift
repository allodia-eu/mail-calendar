// Buying through Allodia's own checkout, which is the Mac download's shop: Apple's rules bind the
// builds the App Store distributes, and this one it does not (purchasing.md, "The shop follows the
// channel, not the platform"). Windows and Linux sell the same way.
//
// The checkout is the core's: its card prices it, holds each button's state and names the payment
// page. What is here is formatting the two prices and opening that page in the browser.

import Foundation
import MailcalBindings
import SwiftUI

#if os(macOS)
import AppKit
#endif

extension MailboxModel {
    /// Whether this copy sells through Allodia's own checkout rather than the App Store.
    var sellsThroughAllodiaCheckout: Bool { updater != nil }

    /// Buys `plan`; the card then names the payment page, opened on the signal that brings it.
    func startAllodiaCheckout(_ plan: AllodiaPlan) {
        app?.dispatch(intent: .allodia(intent: .startCheckout(plan: plan)))
    }

    /// Opens the payment page the last checkout or restart named, once.
    ///
    /// ⚠️ **The browser, never a web view**: the page carries the payment-method choice and the
    /// authorisation for a recurring charge. Never the URL in a log line: it is a payment session
    /// minted for this person.
    func openAllodiaCheckoutPage() {
        #if os(macOS)
        guard let page = allodiaCheckoutPageToOpen(
            allodia.subscription, opened: allodia.checkoutOpened, sellsHere: sellsThroughAllodiaCheckout)
        else { return }
        allodia.checkoutOpened = page.id
        guard let url = URL(string: page.url), NSWorkspace.shared.open(url) else {
            logAppleLifecycle("allodia: the checkout page could not be opened")
            return
        }
        #endif
    }
}

/// The payment page to open now: one not opened before, and only where Allodia's checkout sells.
func allodiaCheckoutPageToOpen(
    _ card: AllodiaSubscriptionCard?, opened: UInt64, sellsHere: Bool
) -> AllodiaCheckoutPage? {
    guard sellsHere, let page = card?.checkoutPage, page.id > opened else { return nil }
    return page
}

/// The two periods the checkout sells, priced here because the core carries no locale data.
@MainActor func allodiaCheckoutOffers(_ prices: AllodiaPrices) -> [AllodiaOffer] {
    [(AllodiaPlan.yearly, prices.yearlyInCents), (.monthly, prices.monthlyInCents)].map { plan, cents in
        AllodiaOffer(
            plan: plan, store: .allodia,
            displayPrice: allodiaMinorUnits(cents, currency: prices.currency))
    }
}

/// The checkout's two buttons and what renewing means, beside them and not a click away.
struct AllodiaCheckoutButtons: View {
    let checkout: AllodiaCheckoutOffer
    var model: MailboxModel

    var body: some View {
        let offers = allodiaCheckoutOffers(checkout.prices)
        ForEach(model.app?.orderAllodiaOffers(offers: offers) ?? offers, id: \.plan) { offer in
            ControlButton(
                title: offer.plan.buyLabel(price: offer.displayPrice),
                control: offer.plan == .yearly ? checkout.yearly : checkout.monthly
            ) {
                model.startAllodiaCheckout(offer.plan)
            }
        }
        Text(L10n.settings_subscription_terms())
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}
