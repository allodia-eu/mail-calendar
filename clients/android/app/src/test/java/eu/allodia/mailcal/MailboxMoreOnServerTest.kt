// The notice a bounded folder draws when the server holds more of it (docs/folder-pane.md, rule 36).
//
// The core decides whether there is a notice and whether it may fetch; these tests hold what the
// client does with that: where it draws it, what it says, and that a running fetch cannot be
// pressed twice.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertIsEnabled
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
import uniffi.mailcal_bindings.MoreOnServer

private fun more(canFetchOlder: Boolean = true, fetching: Boolean = false) = MoreOnServer(
    account = "acct-1",
    folder = "imap:v1:INBOX",
    months = 3u,
    canFetchOlder = canFetchOlder,
    fetching = fetching,
)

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
}
