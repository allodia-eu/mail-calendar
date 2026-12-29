// The mail list and the folder drawer drawn from the core's list feed (docs/list-feed.md), where
// the core offers one. Where it does not, reload() draws both from the snapshot.
package eu.allodia.mailcal

import androidx.lifecycle.lifecycleScope
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListFeedPane
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.ListUpdate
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
    mailbox.fed.take(update)
    update.pane?.let(::drawPane)
    // A list that is not fed is the snapshot's again. One that is fed but not on screen yet is
    // drawn with the snapshot that names it.
    if (!drawFedRows() && update.list is ListUpdate.Elsewhere) reload()
}

/** Puts the fed rows on screen; false when they are not those of the list on screen. */
internal fun MainActivity.drawFedRows(): Boolean {
    rows = mailbox.fed.rows ?: return false
    totalRows = mailbox.fed.total
    emptyReason = mailbox.fed.emptyReason
    if (mailbox.fed.startsAtTop()) mailbox.list.openedAtTop(rows.firstOrNull()?.let(::listKey))
    return true
}

private fun MainActivity.drawPane(pane: ListFeedPane) {
    accounts = pane.accounts
    accountFolders = pane.accountFolders
    unifiedUnread = pane.unifiedUnread
}

/** Sends [intent], which opens another list: the person asked for it, so it starts at its top. */
internal fun MainActivity.openList(core: MailcalApp, intent: Intent) {
    mailbox.fed.opening(intent)
    core.dispatch(intent)
}
