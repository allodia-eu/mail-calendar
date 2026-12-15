// Settings → Labels on the activity (docs/labels.md): the page read again on the signals that move
// it, and the calls the category makes. Every read is from the core's memory, so the main thread
// may make it; every intent returns at once.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.heldLookAfterMs

/** Reads the page again. */
internal fun MainActivity.pullLabels(app: MailcalApp) {
    labels.page = app.labelsPage()
    labels.signals += 1
}

internal fun MainActivity.labelsUi(app: MailcalApp) = LabelsUi(
    page = labels.page,
    onIntent = { app.dispatch(Intent.Labels(it)) },
    nameCheck = { account, name, renaming -> app.labelNameCheck(account, name, renaming) },
    onOpened = {
        app.labelsPageOpened()
        pullLabels(app)
    },
    onClosed = { app.labelsPageClosed() },
    heldLookAfterMs = heldLookAfterMs().toLong(),
)
