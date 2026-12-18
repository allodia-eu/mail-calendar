// What the reading screen offers for a message from a file (docs/reading-actions.md, "A message
// from a file"): Print and the attachments, and nothing that needs a mailbox. The core's
// `fromFile` decides. The whole screen is not composed here: it asks the cdylib for its page
// colours, and this suite loads none. So the decision is asserted, and then the bar and the menu
// it hands its answer to.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.ReadingSnapshot

@RunWith(RobolectricTestRunner::class)
class MessageFileReadingTest {
    @get:Rule val rule = createComposeRule()

    private val ctx: Context = ApplicationProvider.getApplicationContext()

    private fun snapshot(fromFile: Boolean) = ReadingSnapshot(
        key = if (fromFile) "file:content://files/1" else "m1",
        from = "Reports <reports@example.com>",
        avatar = stubAvatar(),
        to = "alice@test.local",
        cc = "",
        bcc = "",
        html = null,
        plain = "Body part.",
        hasRemoteImages = false,
        loadError = false,
        attachments = emptyList(),
        invitation = null,
        pending = false,
        fromFile = fromFile,
    )

    @Test
    fun onlyTheCoresMarkTakesTheMailboxActionsAway() {
        assertFalse(offersMailboxActions(snapshot(fromFile = true)))
        assertTrue(offersMailboxActions(snapshot(fromFile = false)))
        // Before the body arrives the screen is a mailbox message's: a file's body is read before
        // its screen opens, so it never shows without one.
        assertTrue(offersMailboxActions(null))
    }

    @Test
    fun aMessageFromAFileHasNoArchiveOrDelete() {
        rule.setContent {
            AppTheme {
                ReadingTopBar(onBack = {}, onArchive = null, onDelete = null) {
                    Text("overflow", modifier = Modifier.testTag(READING_OVERFLOW_TAG))
                }
            }
        }
        rule.onNodeWithContentDescription(L10n.a11y_back(ctx)).assertExists()
        rule.onNodeWithContentDescription(L10n.action_archive(ctx)).assertDoesNotExist()
        rule.onNodeWithContentDescription(L10n.action_delete(ctx)).assertDoesNotExist()
        rule.onNodeWithTag(READING_OVERFLOW_TAG).assertExists()
    }

    @Test
    fun aMessageFromAFileKeepsPrintOnlyInTheMenu() {
        var printed = false
        rule.setContent {
            ReadingOverflowMenu(
                subject = "Message with a text attachment",
                account = "",
                key = "file:content://files/1",
                onExportMessage = null,
                onPrint = { printed = true },
                onCreateRule = null,
            )
        }
        rule.onNodeWithTag(READING_OVERFLOW_TAG).performClick()
        rule.onNodeWithText(L10n.action_save_as_eml(ctx)).assertDoesNotExist()
        rule.onNodeWithText(L10n.action_create_rule(ctx)).assertDoesNotExist()
        rule.onNodeWithText(L10n.action_print(ctx)).performClick()
        assertTrue(printed)
    }
}
