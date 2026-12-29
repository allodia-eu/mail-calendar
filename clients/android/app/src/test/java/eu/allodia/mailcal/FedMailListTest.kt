// What an update of the list feed does to the rows held (docs/list-feed.md). Every sequence here
// gives a visibly wrong list when its changes are applied in another order.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mailcal_bindings.FlatRow
import uniffi.mailcal_bindings.ListFeedPane
import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.ListOp
import uniffi.mailcal_bindings.ListUpdate
import uniffi.mailcal_bindings.MessageImportance
import uniffi.mailcal_bindings.SnapshotRow

internal fun fedRow(key: String, subject: String = key): SnapshotRow = SnapshotRow.Flat(
    FlatRow(
        account = "acct-1",
        key = key,
        subject = subject,
        from = "someone@test.local",
        avatar = stubAvatar(),
        date = "2026-07-10T11:34:41Z",
        unread = false,
        flagged = false,
        hasAttachment = false,
        importance = MessageImportance.NORMAL,
        preview = "",
    ),
)

internal fun window(revision: Int, keys: String, more: Boolean = false) = ListFeedUpdate(
    list = ListUpdate.Window(revision.toULong(), keys.map { fedRow(it.toString()) }),
    more = more,
    pane = null,
)

internal fun changes(base: Int, revision: Int, vararg ops: ListOp, more: Boolean = false) =
    ListFeedUpdate(ListUpdate.Changes(base.toULong(), revision.toULong(), ops.toList()), more, null)

private fun elsewhere(revision: Int) =
    ListFeedUpdate(ListUpdate.Elsewhere(revision.toULong()), more = false, pane = null)

private fun remove(at: Int) = ListOp.Remove(at.toUInt())
private fun insert(at: Int, key: String) = ListOp.Insert(at.toUInt(), fedRow(key))
private fun replace(at: Int, key: String, subject: String) =
    ListOp.Replace(at.toUInt(), fedRow(key, subject))

class FedMailListTest {
    private val list = FedMailList()

    private fun subjects() = list.rows?.joinToString("") { (it as SnapshotRow.Flat).row.subject }

    @Test
    fun `a window takes the place of every row held`() {
        assertNull("not fed before the first answer", list.rows)
        list.take(window(1, "abc"))
        list.take(window(2, "xy"))
        assertEquals("xy", subjects())
        assertEquals(ListFeedSeen(2uL, null), list.seen)
    }

    @Test
    fun `changes are applied one after another, each in the list the ones before it left`() {
        list.take(window(1, "abcdef"))
        list.take(
            changes(1, 2, remove(4), remove(1), insert(0, "x"), replace(2, "c", "C"), insert(4, "y")),
        )
        assertEquals("xaCdyf", subjects())
        assertEquals(2uL, list.seen.list)
    }

    @Test
    fun `changes to another window are not applied, and everything is asked for`() {
        list.take(window(3, "abc"))
        list.take(changes(2, 4, remove(0)))
        assertEquals("abc", subjects())
        assertNull(list.seen.list)
        // Not built upon either, once the revision held is unknown.
        list.take(changes(3, 5, remove(0)))
        assertEquals("abc", subjects())
        list.take(window(6, "bc"))
        assertEquals("bc", subjects())
        assertEquals(6uL, list.seen.list)
    }

    @Test
    fun `changes without an op still make a new revision`() {
        list.take(window(1, "ab"))
        list.take(changes(1, 2))
        assertEquals("ab", subjects())
        assertEquals(2uL, list.seen.list)
    }

    @Test
    fun `a list that is not fed drops the rows, and the next window brings them back`() {
        list.take(window(1, "ab", more = true))
        list.take(elsewhere(2))
        assertNull(list.rows)
        assertEquals(2uL, list.seen.list)
        assertFalse("the snapshot has a rule of its own", list.asksForMore())
        list.take(window(3, "abc"))
        assertEquals("abc", subjects())
    }

    @Test
    fun `an update of the pane alone keeps the rows and says whether more follow`() {
        list.take(window(1, "ab"))
        val pane = ListFeedPane(7uL, emptyList(), emptyList(), unifiedExpanded = true, unifiedUnread = 0u)
        list.take(ListFeedUpdate(list = null, more = true, pane = pane))
        assertEquals("ab", subjects())
        assertEquals(ListFeedSeen(1uL, 7uL), list.seen)
        assertEquals("one past the rows held: more follow", 3uL, list.total)
    }

    @Test
    fun `one page is asked for at a time, and any answer with a list ends the request`() {
        list.take(window(1, "ab", more = true))
        assertTrue(list.asksForMore())
        assertFalse("one is out", list.asksForMore())
        list.take(ListFeedUpdate(list = null, more = true, pane = null))
        assertFalse("the pane is no answer", list.asksForMore())
        list.take(changes(1, 2, more = true))
        assertTrue(list.asksForMore())
        list.take(changes(2, 3, insert(2, "c")))
        assertFalse("nothing follows", list.asksForMore())
        assertEquals(3uL, list.total)
    }

    @Test
    fun `opening another list forgets the page that was asked for`() {
        list.take(window(1, "ab", more = true))
        list.asksForMore()
        list.opening()
        assertTrue(list.asksForMore())
    }

    @Test
    fun `only the first window after the person opened a list starts at its top`() {
        assertFalse(list.take(window(1, "ab")))
        list.opening()
        assertFalse("a change to the list being left", list.take(changes(1, 2, remove(0))))
        assertTrue(list.take(window(3, "xy")))
        assertFalse("a resync", list.take(window(4, "xy")))
        list.opening()
        list.take(elsewhere(5))
        assertFalse("answered by a list that is not fed", list.take(window(6, "ab")))
    }

    @Test
    fun `a resync keeps the selection by who the rows are`() {
        list.take(window(1, "abc"))
        val selection = MailSelectionState().apply {
            toggle(list.rows!![0])
            toggle(list.rows!![2])
        }
        list.take(window(2, "xcb"))
        selection.retainListed(list.rows!!)
        assertEquals(listOf("c"), selection.keys.map { it.id })
    }
}
