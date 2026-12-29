// The mail list as the core's list feed sends it: a window of rows, then what to do to them
// (docs/list-feed.md). A plain class, so the order in which changes are applied is tested without
// a screen. Used on the main thread, but for [seen], which the feed's loop reads between updates.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.ListOp
import uniffi.mailcal_bindings.ListUpdate
import uniffi.mailcal_bindings.SnapshotRow

internal class FedMailList {
    /** The rows to draw, or null while the list on screen is not fed and the snapshot has it. */
    var rows: List<SnapshotRow>? = null
        private set

    /** What the next call tells the core this client holds. */
    @Volatile
    var seen = ListFeedSeen(list = null, pane = null)
        private set

    private var more = false
    private var pageAsked = false
    private var opening = false

    /** The rows held, and one past them while more follow: the feed counts no further. */
    val total: ULong get() = (rows.orEmpty().size + if (more) 1 else 0).toULong()

    /** Takes [update] in. True when it brought the list the person opened, to show from its top. */
    fun take(update: ListFeedUpdate): Boolean {
        more = update.more
        update.pane?.let { seen = seen.copy(pane = it.revision) }
        val list = update.list ?: return false
        pageAsked = false
        return when (list) {
            is ListUpdate.Window -> {
                hold(list.rows, list.revision)
                opening.also { opening = false }
            }
            is ListUpdate.Changes -> {
                change(list)
                false
            }
            is ListUpdate.Elsewhere -> {
                hold(null, list.revision)
                opening = false
                false
            }
        }
    }

    /** The person opens another list: whatever was asked of this one is no longer waited for. */
    fun opening() {
        opening = true
        pageAsked = false
    }

    /** Whether to ask for the next page now, which counts as asked for once this says so. */
    fun asksForMore(): Boolean {
        if (rows == null || !more || pageAsked) return false
        pageAsked = true
        return true
    }

    private fun hold(held: List<SnapshotRow>?, revision: ULong?) {
        rows = held
        seen = seen.copy(list = revision)
    }

    private fun change(changes: ListUpdate.Changes) {
        val held = rows
        if (held == null || seen.list != changes.base) {
            // Never built upon: with no revision named, the core sends the whole list.
            seen = seen.copy(list = null)
            return
        }
        val next = held.toMutableList()
        for (op in changes.ops) {
            when (op) {
                is ListOp.Remove -> next.removeAt(op.at.toInt())
                is ListOp.Insert -> next.add(op.at.toInt(), op.row)
                is ListOp.Replace -> next[op.at.toInt()] = op.row
            }
        }
        hold(next, changes.revision)
    }
}
