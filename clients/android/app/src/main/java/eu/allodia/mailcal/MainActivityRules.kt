// Settings → Rules on the activity (docs/mail-rules.md): the page and the editor read again on the
// signals that move them, and the calls the category makes. Every read is from the core's memory,
// so the main thread may make it; every intent returns at once.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.heldLookAfterMs

/** Reads the page and the editor again. */
internal fun MainActivity.pullRules(app: MailcalApp) {
    rules.page = app.rulesPage()
    rules.editor = app.ruleEditor()
}

internal fun MainActivity.rulesUi(app: MailcalApp) = RulesUi(
    page = rules.page,
    editor = rules.editor,
    onIntent = { app.dispatch(Intent.Rules(it)) },
    onOpened = {
        app.rulesPageOpened()
        pullRules(app)
    },
    onClosed = { app.rulesPageClosed() },
    // The same door as the account page's sign-in again (MainActivityBrowserSignIn.kt); the core
    // reads the rules again once the account connects.
    onSignInAgain = { account -> signInInBrowser(account, emptyList()) },
    heldLookAfterMs = heldLookAfterMs().toLong(),
)
