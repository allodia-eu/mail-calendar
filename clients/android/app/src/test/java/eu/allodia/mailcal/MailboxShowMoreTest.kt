// When the mail list asks the core for its next page (docs/folder-pane.md, "A list says there is
// more until it has shown everything").
//
// Three rows leave the list's end on screen, where no scroll will ever ask: what changes about the
// list has to.
package eu.allodia.mailcal

import androidx.compose.material3.DrawerValue
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.v2.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.AccountRow
import uniffi.mailcal_bindings.FlatRow
import uniffi.mailcal_bindings.MessageImportance
import uniffi.mailcal_bindings.SendStatus
import uniffi.mailcal_bindings.SnapshotRow
import uniffi.mailcal_bindings.SwipeActionKind
import uniffi.mailcal_bindings.SwipeSettings

private const val ACCOUNT = "acct-1"

private fun mail(count: Int): List<SnapshotRow> = (0 until count).map { index ->
    SnapshotRow.Flat(
        FlatRow(
            account = ACCOUNT,
            key = "imap:v1:u$index@INBOX",
            subject = "Message $index",
            from = "someone@remote.test",
            avatar = stubAvatar(),
            date = "2026-07-10T11:34:41Z",
            unread = false,
            flagged = false,
            hasAttachment = false,
            importance = MessageImportance.NORMAL,
            preview = "",
        ),
    )
}

@RunWith(RobolectricTestRunner::class)
class MailboxShowMoreTest {
    @get:Rule
    val compose = createComposeRule()

    private var rows by mutableStateOf(mail(3))
    private var total by mutableStateOf(3uL)
    private var asked = 0
    // Held as the host holds it: a new one is a new list, which asks for itself.
    private val position = MailListPosition()

    private fun show() {
        compose.setContent {
            AppTheme {
                MailboxScreen(
                    rows = rows,
                    sendStatus = SendStatus.IDLE,
                    accounts = listOf(AccountRow(id = ACCOUNT, email = "me@local.test", name = "", expanded = false)),
                    selectedAccount = ACCOUNT,
                    onSelectAccount = {},
                    onRemoveAccount = {},
                    drawerState = rememberDrawerState(DrawerValue.Closed),
                    position = position,
                    search = SearchBarState(FakeSearchCore()),
                    onRefresh = {},
                    onShowMore = { asked++ },
                    onOpen = { _, _ -> },
                    onOpenThread = {},
                    onSetFlagged = { _, _, _ -> },
                    onDelete = { _, _ -> },
                    onActOnSelection = { _, _ -> },
                    onCompose = {},
                    swipe = SwipeSettings(SwipeActionKind.DELETE, SwipeActionKind.DELETE),
                    onArchive = { _, _ -> },
                    timeZone = null,
                    syncProgress = null,
                    moreOnServer = null,
                    totalRows = total,
                    onFetchOlder = {},
                    onOpenSettings = {},
                )
            }
        }
        compose.waitForIdle()
        asked = 0
    }

    @Test
    fun a_total_that_passes_the_rows_asks_for_more() {
        show()
        total = 4uL
        compose.waitForIdle()
        assertEquals(1, asked)
    }

    @Test
    fun a_page_that_leaves_the_end_on_screen_asks_again() {
        total = 9uL
        show()
        rows = mail(4)
        compose.waitForIdle()
        assertEquals(1, asked)
    }

    @Test
    fun a_list_drawn_again_as_it_was_does_not_ask() {
        total = 9uL
        show()
        total = 8uL
        compose.waitForIdle()
        assertEquals(0, asked)
    }
}
