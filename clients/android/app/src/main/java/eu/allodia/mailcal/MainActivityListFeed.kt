// The mail list and the folder drawer drawn from the core's list feed (docs/list-feed.md), where
// the core offers one. Where it does not, reload() draws both from the snapshot.
package eu.allodia.mailcal

import androidx.lifecycle.lifecycleScope
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListFeedPane
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.MailcalApp

/** Draws from [core]'s feed until this activity ends. */
internal fun MainActivity.followListFeed(core: MailcalApp) {
    MailcalApplication.listFeedReader.follow(
        scope = lifecycleScope,
        open = { core.listFeed()?.also { logUiInfo("mail list: drawn from the list feed") } },
        seen = mailbox.fed::seen,
        draw = ::drawFed,
    )
}

private fun MainActivity.drawFed(update: ListFeedUpdate) {
    val opened = mailbox.fed.take(update)
    update.pane?.let(::drawPane)
    // A list that is not fed is the snapshot's again.
    if (!drawFedRows() && update.list != null) reload()
    if (opened) mailbox.list.openedAtTop(rows.firstOrNull()?.let(::listKey))
}

/** Puts the fed rows on screen; false when the list on screen is not fed. */
internal fun MainActivity.drawFedRows(): Boolean {
    rows = mailbox.fed.rows ?: return false
    totalRows = mailbox.fed.total
    return true
}

private fun MainActivity.drawPane(pane: ListFeedPane) {
    accounts = pane.accounts
    accountFolders = pane.accountFolders
    unifiedUnread = pane.unifiedUnread
}

/** Sends [intent], which opens another list: the person asked for it, so it starts at its top. */
internal fun MainActivity.openList(core: MailcalApp, intent: Intent) {
    mailbox.fed.opening()
    core.dispatch(intent)
}
