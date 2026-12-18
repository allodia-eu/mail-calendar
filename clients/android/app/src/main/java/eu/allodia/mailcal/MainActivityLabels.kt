// Settings → Labels on the activity (docs/labels.md): the page read again on the signals that move
// it, and the calls the category makes. Every read is from the core's memory, so the main thread
// may make it; every intent returns at once.
package eu.allodia.mailcal

import android.widget.Toast
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.heldLookAfterMs

/**
 * Reads the page again, and says what New label… in a picker came to: the picker closes once the
 * name is sent, so it is said here.
 */
internal fun MainActivity.pullLabels(app: MailcalApp) {
    labels.page = app.labelsPage()
    labels.signals += 1
    labels.pickerOutcome(labels.page)?.let {
        Toast.makeText(this, LabelsWords.outcome(this, it), Toast.LENGTH_LONG).show()
    }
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
