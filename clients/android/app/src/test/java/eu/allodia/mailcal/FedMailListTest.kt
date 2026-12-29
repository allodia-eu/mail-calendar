// What an update of the list feed does to the rows held (docs/list-feed.md). Every sequence here
// gives a visibly wrong list when its changes are applied in another order.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mailcal_bindings.EmptyReason
import uniffi.mailcal_bindings.FlatRow
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListFeedPane
import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate
import uniffi.mailcal_bindings.ListName
import uniffi.mailcal_bindings.ListOp
import uniffi.mailcal_bindings.ListUpdate
import uniffi.mailcal_bindings.MessageImportance
import uniffi.mailcal_bindings.SnapshotRow
import uniffi.mailcal_bindings.ViewMode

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

internal val INBOX = ListName("acct-1", "inbox", showingOutbox = false, mode = ViewMode.FLAT)
private val ARCHIVE = INBOX.copy(selected = "archive")
private val OPEN_ARCHIVE = Intent.SelectFolder("acct-1", "archive")

private fun update(
    list: ListUpdate?,
    more: Boolean = false,
    name: ListName = INBOX,
    emptyReason: EmptyReason? = null,
    pane: ListFeedPane? = null,
) = ListFeedUpdate(list, name, more, emptyReason, pane)

internal fun window(
    revision: Int,
    keys: String,
    more: Boolean = false,
    name: ListName = INBOX,
    emptyReason: EmptyReason? = null,
) = update(
    ListUpdate.Window(revision.toULong(), keys.map { fedRow(it.toString()) }), more, name, emptyReason,
)

internal fun changes(
    base: Int,
    revision: Int,
    vararg ops: ListOp,
    more: Boolean = false,
    emptyReason: EmptyReason? = null,
) = update(
    ListUpdate.Changes(base.toULong(), revision.toULong(), ops.toList()), more, INBOX, emptyReason,
)

private fun elsewhere(revision: Int, name: ListName = INBOX) =
    update(ListUpdate.Elsewhere(revision.toULong()), name = name)

private fun remove(at: Int) = ListOp.Remove(at.toUInt())
private fun insert(at: Int, key: String) = ListOp.Insert(at.toUInt(), fedRow(key))
private fun replace(at: Int, key: String, subject: String) =
    ListOp.Replace(at.toUInt(), fedRow(key, subject))

class FedMailListTest {
    private val list = FedMailList().apply { onScreen = INBOX }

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
        list.take(update(list = null, more = true, pane = pane))
        assertEquals("ab", subjects())
        assertEquals(ListFeedSeen(1uL, 7uL), list.seen)
        assertEquals("one past the rows held: more follow", 3uL, list.total)
    }

    @Test
    fun `one page is asked for at a time, and any answer with a list ends the request`() {
        list.take(window(1, "ab", more = true))
        assertTrue(list.asksForMore())
        assertFalse("one is out", list.asksForMore())
        list.take(update(list = null, more = true))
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
        list.opening(OPEN_ARCHIVE)
        assertTrue(list.asksForMore())
    }

    @Test
    fun `only the first window after the person opened a list starts at its top`() {
        list.take(window(1, "ab"))
        assertFalse("nobody opened it", list.startsAtTop())
        list.opening(Intent.SelectFolder("acct-1", "inbox"))
        list.take(changes(1, 2, remove(0)))
        assertFalse("a change to the list being left", list.startsAtTop())
        list.take(window(3, "xy"))
        assertTrue("the same folder opened again", list.startsAtTop())
        assertFalse("once", list.startsAtTop())
        list.take(window(4, "xy"))
        assertFalse("a resync", list.startsAtTop())
        list.opening(Intent.SelectFolder("acct-1", "inbox"))
        list.take(elsewhere(5))
        list.take(window(6, "ab"))
        assertFalse("answered by a list that is not fed", list.startsAtTop())
    }

    @Test
    fun `a window of another list is taken in but not shown, and leaves the opened one its top`() {
        list.take(window(1, "ab"))
        list.opening(OPEN_ARCHIVE)
        // On its way when the folder was opened.
        list.take(window(2, "abc"))
        assertFalse(list.startsAtTop())
        list.onScreen = ARCHIVE
        assertNull("the inbox is not the archive", list.rows)
        assertEquals("its revision is passed on", 2uL, list.seen.list)
        assertFalse(list.startsAtTop())
        list.take(elsewhere(3))
        list.take(window(4, "xy", name = ARCHIVE))
        assertEquals("xy", subjects())
        assertTrue(list.startsAtTop())
    }

    @Test
    fun `a window ahead of the screen waits for it, and is at its top once shown`() {
        list.take(window(1, "ab"))
        list.opening(OPEN_ARCHIVE)
        list.take(window(2, "xy", name = ARCHIVE))
        assertNull(list.rows)
        assertFalse("not while the old list is on screen", list.startsAtTop())
        list.onScreen = ARCHIVE
        assertEquals("xy", subjects())
        assertTrue(list.startsAtTop())
    }

    @Test
    fun `each way of opening a list waits for the one it names`() {
        fun opens(name: ListName, vararg intents: Intent) {
            val opened = FedMailList().apply { onScreen = ARCHIVE }
            intents.forEach(opened::opening)
            opened.take(window(1, "ab", name = name))
            opened.onScreen = name
            assertTrue("$name", opened.startsAtTop())
        }
        val threaded = Intent.SetViewMode(ViewMode.THREADED)
        opens(ListName(null, null, showingOutbox = false, mode = ViewMode.FLAT), Intent.SelectAccount(null))
        opens(ARCHIVE.copy(mode = ViewMode.THREADED), threaded)
        // Pressed before the inbox was shown: the inbox is regrouped, not the archive.
        opens(INBOX.copy(mode = ViewMode.THREADED), Intent.SelectFolder("acct-1", "inbox"), threaded)
    }

    @Test
    fun `why the list is empty comes with the update that emptied it`() {
        list.take(window(1, "a"))
        assertNull(list.emptyReason)
        list.take(changes(1, 2, remove(0), emptyReason = EmptyReason.NoMail))
        assertEquals("", subjects())
        assertEquals(EmptyReason.NoMail, list.emptyReason)
        list.take(window(3, "b"))
        assertNull(list.emptyReason)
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
