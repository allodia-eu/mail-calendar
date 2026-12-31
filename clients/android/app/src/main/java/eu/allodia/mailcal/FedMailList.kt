// The mail list as the core's list feed sends it: a window of rows, then what to do to them
// (docs/list-feed.md). A plain class, so the order in which changes are applied is tested without
// a screen. Used on the main thread, but for [seen], which the feed's loop reads between updates.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.EmptyReason
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.ListName
import uniffi.mailcal_bindings.ListOp
import uniffi.mailcal_bindings.ListUpdate
import uniffi.mailcal_bindings.SnapshotRow

internal class FedMailList {
    /** The list on screen, as the snapshot last drawn names it. */
    var onScreen: ListName? = null

    /** The rows to draw, or null while the list on screen is not the one held: the snapshot has it. */
    val rows: List<SnapshotRow>? get() = held.takeIf { name == onScreen }

    /** Why [rows] has none, or null while it has some. */
    var emptyReason: EmptyReason? = null
        private set

    /** What the next call tells the core this client holds. */
    @Volatile
    var seen = ListFeedSeen(list = null, pane = null)
        private set

    private var held: List<SnapshotRow>? = null
    private var name: ListName? = null
    private var more = false
    private var pageAsked = false

    // The list the person opened, until it is shown, and whether the window held is its answer.
    private var opening: ListName? = null
    private var answered = false

    /** The rows held, and one past them while more follow: the feed counts no further. */
    val total: ULong get() = (rows.orEmpty().size + if (more) 1 else 0).toULong()

    /** Takes [update] in, whichever list it names: the feed can be ahead of the screen. */
    fun take(update: ListFeedUpdate) {
        more = update.more
        emptyReason = update.emptyReason
        update.pane?.let { seen = seen.copy(pane = it.revision) }
        val list = update.list ?: return
        pageAsked = false
        when (list) {
            is ListUpdate.Window -> {
                hold(list.rows, list.revision)
                name = update.name
                answered = name == opening
            }
            is ListUpdate.Changes -> change(list)
            is ListUpdate.Elsewhere -> {
                hold(null, list.revision)
                answered = false
                if (update.name == opening) opening = null
            }
        }
    }

    /** The person opens a list with [intent]: whatever was asked of this one is not waited for. */
    fun opening(intent: Intent) {
        pageAsked = false
        answered = false
        val from = opening ?: onScreen ?: return
        opening = when (intent) {
            is Intent.SelectAccount ->
                from.copy(selectedAccount = intent.account, selected = null, showingOutbox = false)
            is Intent.SelectFolder ->
                from.copy(selectedAccount = intent.account, selected = intent.key, showingOutbox = false)
            is Intent.SetViewMode -> from.copy(mode = intent.mode)
            else -> null
        }
    }

    /** Whether [rows] is the list the person opened, shown for the first time. Says so once. */
    fun startsAtTop(): Boolean {
        if (!answered || rows == null) return false
        opening = null
        answered = false
        return true
    }

    /** Whether to ask for the next page now, which counts as asked for once this says so. */
    fun asksForMore(): Boolean {
        if (rows == null || !more || pageAsked) return false
        pageAsked = true
        return true
    }

    private fun hold(rows: List<SnapshotRow>?, revision: ULong) {
        held = rows
        seen = seen.copy(list = revision)
    }

    private fun change(changes: ListUpdate.Changes) {
        val before = held
        if (before == null || seen.list != changes.base) {
            // Never built upon: with no revision named, the core sends the whole list.
            seen = seen.copy(list = null)
            return
        }
        val next = before.toMutableList()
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
