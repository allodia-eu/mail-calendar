// The sender block keeps its height while the header loads (ReadingHeader.kt): the screen first draws
// from the list's row and the snapshot lands a frame or more later, and a block that grew then
// would push the whole page down under the reader on every open.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.Dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.MailPerson
import uniffi.mailcal_bindings.ReadingSnapshot

@RunWith(RobolectricTestRunner::class)
class ReadingSenderLoadTest {
    @get:Rule val rule = createComposeRule()
    @get:Rule val fakeMenu = FakeParticipantMenuRule()

    private fun opened(from: String) = OpenedMessage(
        account = "acct-1",
        key = "m1",
        subject = "Quarterly report",
        from = from,
        avatar = stubAvatar(),
        date = "2026-07-10T11:34:00Z",
    )

    private fun snapshot(fromName: String, fromAddress: String, pending: Boolean = false) = ReadingSnapshot(
        key = "m1",
        from = "joined-from",
        avatar = stubAvatar(),
        to = "joined-to",
        cc = "",
        bcc = "",
        html = null,
        plain = if (pending) null else "Body",
        hasRemoteImages = false,
        loadError = false,
        attachments = emptyList(),
        invitation = null,
        pending = pending,
        fromName = if (pending) "" else fromName,
        fromAddress = if (pending) "" else fromAddress,
        toPeople = if (pending) emptyList() else listOf(MailPerson("Bob Babbage", "bob@example.test")),
        ccPeople = emptyList(),
    )

    private var reading by mutableStateOf<ReadingSnapshot?>(null)

    private fun senderHeight(): Dp = rule.onNodeWithTag("sender").getBoundsInRoot().let { it.bottom - it.top }

    // The block's height before anything has landed, then once `loaded` has.
    private fun heights(rowFrom: String, vararg loaded: ReadingSnapshot): List<Dp> {
        reading = null
        rule.setContent {
            AppTheme {
                Box(modifier = Modifier.testTag("sender")) { ReadingSender(opened(rowFrom), reading, "Europe/Amsterdam") }
            }
        }
        return listOf(senderHeight()) + loaded.map {
            reading = it
            rule.waitForIdle()
            senderHeight()
        }
    }

    @Test
    fun aNamedSendersBlockDoesNotGrowWhenItsHeaderLands() {
        val (loading, pending, loaded) = heights(
            "Ada Lovelace",
            snapshot("", "", pending = true),
            snapshot("Ada Lovelace", "ada@example.test"),
        )
        assertEquals(loaded, loading)
        assertEquals(loaded, pending)
    }

    @Test
    fun theHeaderIsLoadingUntilThisMessagesAnswerLands() {
        val message = opened("Ada Lovelace")
        assertTrue(headerLoading(message, null))
        assertTrue(headerLoading(message, snapshot("", "", pending = true)))
        // Another message's snapshot is stale: this one's is still on its way.
        assertTrue(headerLoading(message.copy(key = "m2"), snapshot("Ada Lovelace", "ada@example.test")))
        assertFalse(headerLoading(message, snapshot("Ada Lovelace", "ada@example.test")))
        // A load error is an answer: nothing more will fill the lines.
        assertFalse(headerLoading(message, snapshot("Ada Lovelace", "ada@example.test").copy(loadError = true)))
    }

    @Test
    fun onlyANamedSenderIsExpectedToHaveAnAddressLine() {
        assertTrue(expectsSenderAddress(opened("Ada Lovelace")))
        assertFalse(expectsSenderAddress(opened("ada@example.test")))
    }

    @Test
    fun aSenderWithoutANameKeepsNoRoomForAnAddressLine() {
        val (loading, loaded) = heights("ada@example.test", snapshot("", "ada@example.test"))
        assertEquals(loaded, loading)
    }
}
