// Settings → Automatic replies on the activity (docs/automatic-replies.md): the page read again on
// the signals that move it, and the calls the category makes. Every read is from the core's memory,
// so the main thread may make it; every intent returns at once. The return to the front that reads
// every reply again is MainActivity's lifecycle observer (ForegroundReturns).
package eu.allodia.mailcal

import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.heldLookAfterMs

/** Reads the page again. */
internal fun MainActivity.pullAutomaticReplies(app: MailcalApp) {
    automaticReplies.page = app.automaticRepliesPage()
}

internal fun MainActivity.automaticRepliesUi(app: MailcalApp) = AutomaticRepliesUi(
    page = automaticReplies.page,
    onIntent = { app.dispatch(Intent.AutomaticReplies(it)) },
    onOpened = {
        app.automaticRepliesPageOpened()
        pullAutomaticReplies(app)
    },
    // The same door as the account page's sign-in again (MainActivityBrowserSignIn.kt); the core
    // reads the reply again once the account connects.
    onSignInAgain = { account -> signInInBrowser(account, emptyList()) },
    heldLookAfterMs = heldLookAfterMs().toLong(),
)
