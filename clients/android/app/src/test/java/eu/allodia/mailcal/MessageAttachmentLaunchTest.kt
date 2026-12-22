// Open on an attachment that is a message (docs/reading-window.md): which rows open in the app,
// the screen each opens on, and a second Open finding that screen. Whether the bytes are a message
// is the shared core's to say, so nothing in this suite loads the cdylib.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.mailcal_bindings.AttachmentRow
import uniffi.mailcal_bindings.ReadingSnapshot

class MessageAttachmentLaunchTest {

    private fun row(id: UInt, name: String, opensAsMessage: Boolean) = AttachmentRow(
        id = id,
        fileName = name,
        mediaType = "application/octet-stream",
        size = 64uL,
        opensAsMessage = opensAsMessage,
    )

    private fun snapshot(key: String, fromFile: Boolean) = ReadingSnapshot(
        key = key,
        from = "Kim <kim@example.com>",
        avatar = stubAvatar(),
        to = "alice@test.local",
        cc = "",
        bcc = "",
        html = null,
        plain = "See below.",
        hasRemoteImages = false,
        loadError = false,
        attachments = emptyList(),
        invitation = null,
        pending = false,
        fromFile = fromFile,
    )

    @Test
    fun `only a row the core marks opens in the app`() {
        assertTrue(MessageAttachmentLaunch.opensInApp(row(2u, "Plans.eml", true)))
        // The name decides nothing: the core marked this one a file.
        assertFalse(MessageAttachmentLaunch.opensInApp(row(1u, "report.eml", false)))
    }

    @Test
    fun `a mailbox message's attachment opens once and is found again`() {
        val mailbox = snapshot("m1", fromFile = false)
        val plans = row(2u, "Plans.eml", true)
        val first = MessageAttachmentLaunch.decide("acct-1", "m1", mailbox, plans, emptyList())
        assertEquals(
            MessageAttachmentOpen.Open(
                "attachment:acct-1/m1#2",
                MessageAttachmentSource.Mailbox("acct-1", "m1"),
            ),
            first,
        )
        assertEquals(
            MessageAttachmentOpen.Forward("attachment:acct-1/m1#2"),
            MessageAttachmentLaunch.decide("acct-1", "m1", mailbox, plans, listOf("attachment:acct-1/m1#2")),
        )
    }

    @Test
    fun `a message within a message is read from the window it was opened from`() {
        val window = "attachment:acct-1/m1#2"
        val opened = snapshot(window, fromFile = true)
        assertEquals(
            MessageAttachmentOpen.Open("$window#4", MessageAttachmentSource.File(window)),
            MessageAttachmentLaunch.decide("", window, opened, row(4u, "Agenda.eml", true), listOf(window)),
        )
        val file = "file:content://files/1"
        assertEquals(
            "$file#2",
            MessageAttachmentLaunch.windowId(MessageAttachmentLaunch.source("", file, snapshot(file, true)), 2u),
        )
    }
}
