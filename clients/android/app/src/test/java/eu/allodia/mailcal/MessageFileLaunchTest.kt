// Opening a saved message from a file manager (docs/os-integration.md, "Opening a message file"):
// which Intents open a message file, what identifies its screen, and the copy the core reads. What
// the bytes are is the shared core's to decide, so nothing in this suite loads the cdylib.
package eu.allodia.mailcal

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class MessageFileLaunchTest {

    private val ctx: Context = ApplicationProvider.getApplicationContext()

    private fun view(uri: String) = Intent(Intent.ACTION_VIEW, Uri.parse(uri))

    @Test
    fun `a file manager's open is a message file`() {
        val intent = view("content://com.example.files/document/42")
        assertTrue(MessageFileLaunch.carriesMessageFile(intent.action, intent.data?.scheme))
        assertEquals(intent.data, messageFileUri(intent))
    }

    @Test
    fun `a mail link, an OAuth redirect and a share are not`() {
        assertNull(messageFileUri(view("mailto:ada@example.test")))
        assertNull(messageFileUri(view("msauth://eu.allodia.mailcal/hash")))
        assertNull(messageFileUri(view("eu.allodia.mailcal://jmap-oauth?code=x")))
        // An open is a file, a share is an attachment: sharing a `.eml` attaches it.
        val share = Intent(Intent.ACTION_SEND).setData(Uri.parse("content://com.example.files/document/42"))
        assertNull(messageFileUri(share))
        assertFalse(ShareLaunch.carriesShare(Intent.ACTION_VIEW))
        assertNull(messageFileUri(null))
    }

    @Test
    fun `the same file opened twice is one screen`() {
        val uri = Uri.parse("content://com.example.files/document/42")
        assertEquals(MessageFileLaunch.windowId(uri), MessageFileLaunch.windowId(Uri.parse(uri.toString())))
        assertTrue(MessageFileLaunch.windowId(uri).startsWith("file:"))
        assertNotEquals(
            MessageFileLaunch.windowId(uri),
            MessageFileLaunch.windowId(Uri.parse("content://com.example.files/document/43")),
        )
    }

    @Test
    fun `the core reads a copy, which is gone once it has`() {
        val source = File(ctx.filesDir, "saved.eml").apply { writeText("From: a@example.test\r\n\r\nBody") }
        var seen: String? = null
        val answer = withMessageFileCopy(ctx, Uri.fromFile(source)) { path ->
            seen = File(path).readText()
            assertTrue("the copy is in the app's own cache", path.startsWith(ctx.cacheDir.absolutePath))
            path
        }
        assertEquals("From: a@example.test\r\n\r\nBody", seen)
        assertFalse("the copy is deleted: the core keeps the bytes", File(answer!!).exists())
        assertTrue("the file itself is left alone", source.exists())
    }

    @Test
    fun `a refusal from the core still deletes the copy`() {
        val source = File(ctx.filesDir, "picture.eml").apply { writeBytes(byteArrayOf(0x89.toByte(), 0x50)) }
        var copy: String? = null
        val thrown = runCatching {
            withMessageFileCopy(ctx, Uri.fromFile(source)) { path ->
                copy = path
                throw IllegalStateException("not a message")
            }
        }.exceptionOrNull()
        assertTrue(thrown is IllegalStateException)
        assertFalse(File(copy!!).exists())
    }

    @Test
    fun `a file that cannot be read reaches no core`() {
        var asked = false
        val answer = withMessageFileCopy(ctx, Uri.fromFile(File(ctx.filesDir, "gone.eml"))) { asked = true }
        assertNull(answer)
        assertFalse(asked)
    }

    @Test
    fun `every refusal has words of its own`() {
        val words = MessageFileRefusal.entries.map { messageFileRefusalText(ctx, it) }
        assertTrue(words.all { it.isNotBlank() })
        assertEquals(words.size, words.toSet().size)
    }
}
