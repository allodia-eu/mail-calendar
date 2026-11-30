// The notice a bounded folder draws when the server holds more of it (docs/folder-pane.md, rule 36).
//
// The core decides whether there is a notice and whether it may fetch; these tests hold what the
// client does with that: where it draws it, what it says, and that a running fetch cannot be
// pressed twice.
package eu.allodia.mailcal

import androidx.compose.material3.DrawerValue
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.EmptyReason
import uniffi.mailcal_bindings.AccountRow
import uniffi.mailcal_bindings.FlatRow
import uniffi.mailcal_bindings.MessageImportance
import uniffi.mailcal_bindings.MoreOnServer
import uniffi.mailcal_bindings.SendStatus
import uniffi.mailcal_bindings.SnapshotRow
import uniffi.mailcal_bindings.SwipeActionKind
import uniffi.mailcal_bindings.SwipeSettings

private fun more(canFetchOlder: Boolean = true, fetching: Boolean = false) = MoreOnServer(
    account = "acct-1",
    folder = "imap:v1:INBOX",
    months = 3u,
    canFetchOlder = canFetchOlder,
    fetching = fetching,
)

private const val LIST_ACCOUNT = "acct-1"

private fun listRows(count: Int): List<SnapshotRow> = (0 until count).map { index ->
    SnapshotRow.Flat(
        FlatRow(
            account = LIST_ACCOUNT,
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

// The real screen over three rows, with the notice and how many rows the core holds in all.
@Composable
private fun ScreenWith(total: ULong, more: MoreOnServer?, onFetchOlder: (MoreOnServer) -> Unit) {
    AppTheme {
        MailboxScreen(
            rows = listRows(3),
            sendStatus = SendStatus.IDLE,
            accounts = listOf(AccountRow(id = LIST_ACCOUNT, email = "me@local.test", name = "", expanded = false)),
            selectedAccount = LIST_ACCOUNT,
            onSelectAccount = {},
            onRemoveAccount = {},
            drawerState = rememberDrawerState(DrawerValue.Closed),
            position = MailListPosition(),
            search = SearchBarState(onSearch = {}, onSetScope = {}),
            currentScopeLabel = "Inbox",
            onRefresh = {},
            onShowMore = {},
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
            moreOnServer = more,
            totalRows = total,
            onFetchOlder = onFetchOlder,
            onOpenSettings = {},
        )
    }
}

private fun text(f: (android.content.Context) -> String) = f(RuntimeEnvironment.getApplication())

@RunWith(RobolectricTestRunner::class)
class MailboxMoreOnServerTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun the_footer_waits_until_the_list_has_reached_its_end() {
        assertFalse(moreFooterShown(rowCount = 0, total = 0uL, more = more()))
        assertFalse(moreFooterShown(rowCount = 50, total = 80uL, more = more()))
        assertTrue(moreFooterShown(rowCount = 80, total = 80uL, more = more()))
        assertFalse(moreFooterShown(rowCount = 80, total = 80uL, more = null))
    }

    @Test
    fun the_footer_says_so_and_fetches_this_folder() {
        val fetched = mutableListOf<MoreOnServer>()
        var opened = 0
        compose.setContent {
            MailboxMoreFooter(more(), onFetchOlder = { fetched += it }, onChangeDepth = { opened++ })
        }
        compose.onNodeWithText(text { L10n.mailbox_more_footer(it) }).assertExists()
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).performClick()
        assertEquals(listOf(more()), fetched)
        compose.onNodeWithText(text { L10n.mailbox_empty_change(it) }).performClick()
        assertEquals(1, opened)
    }

    @Test
    fun a_running_fetch_cannot_be_pressed_again() {
        compose.setContent {
            MailboxMoreFooter(more(fetching = true), onFetchOlder = {}, onChangeDepth = {})
        }
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).assertIsNotEnabled()
        compose.onNodeWithText(text { L10n.mailbox_empty_change(it) }).assertIsEnabled()
    }

    @Test
    fun without_the_fetch_action_only_the_depth_is_offered() {
        compose.setContent {
            MailboxMoreFooter(more(canFetchOlder = false), onFetchOlder = {}, onChangeDepth = {})
        }
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).assertDoesNotExist()
        compose.onNodeWithText(text { L10n.mailbox_empty_change(it) }).assertExists()
    }

    @Test
    fun the_empty_state_of_one_folder_offers_the_fetch_beside_the_depth() {
        val fetched = mutableListOf<MoreOnServer>()
        compose.setContent {
            MailboxEmpty(
                reason = EmptyReason.OutsideSyncDepth(3u),
                more = more(),
                onFetchOlder = { fetched += it },
                onOpenSettings = {},
            )
        }
        compose.onNodeWithText(text { L10n.mailbox_empty_windowed_folder_body(it) }).assertExists()
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).performClick()
        assertEquals(listOf(more()), fetched)
        compose.onNodeWithText(text { L10n.mailbox_empty_change(it) }).assertExists()
    }

    @Test
    fun the_empty_state_spins_and_blocks_while_fetching() {
        compose.setContent {
            MailboxEmpty(
                reason = EmptyReason.OutsideSyncDepth(3u),
                more = more(fetching = true),
                onFetchOlder = {},
                onOpenSettings = {},
            )
        }
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).assertIsNotEnabled()
    }

    @Test
    fun the_empty_state_without_a_fetch_keeps_the_whole_account_wording() {
        compose.setContent {
            MailboxEmpty(
                reason = EmptyReason.OutsideSyncDepth(3u),
                more = more(canFetchOlder = false),
                onFetchOlder = {},
                onOpenSettings = {},
            )
        }
        compose.onNodeWithText(text { L10n.mailbox_empty_windowed_body(it) }).assertExists()
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).assertDoesNotExist()
    }

    @Test
    fun the_screen_ends_a_complete_list_with_the_notice() {
        compose.setContent { ScreenWith(total = 3uL, more = more(), onFetchOlder = {}) }
        compose.onNodeWithText(text { L10n.mailbox_more_footer(it) }).assertExists()
    }

    @Test
    fun the_screen_holds_the_notice_back_while_rows_remain_to_load() {
        compose.setContent { ScreenWith(total = 10uL, more = more(), onFetchOlder = {}) }
        compose.onNodeWithText(text { L10n.mailbox_more_footer(it) }).assertDoesNotExist()
    }

    @Test
    fun the_screen_fetches_the_folder_the_notice_names() {
        val fetched = mutableListOf<MoreOnServer>()
        compose.setContent { ScreenWith(total = 3uL, more = more(), onFetchOlder = { fetched += it }) }
        compose.onNodeWithText(text { L10n.mailbox_more_fetch(it) }).performClick()
        assertEquals(listOf("acct-1" to "imap:v1:INBOX"), fetched.map { it.account to it.folder })
    }

    @Test
    fun a_running_fetch_shows_its_spinner_and_an_idle_one_does_not() {
        compose.setContent {
            MailboxMoreFooter(more(fetching = true), onFetchOlder = {}, onChangeDepth = {})
        }
        compose.onNodeWithTag(FETCH_SPINNER_TAG).assertExists()
    }

    @Test
    fun an_idle_fetch_shows_no_spinner() {
        compose.setContent { MailboxMoreFooter(more(), onFetchOlder = {}, onChangeDepth = {}) }
        compose.onNodeWithTag(FETCH_SPINNER_TAG).assertDoesNotExist()
    }
}
