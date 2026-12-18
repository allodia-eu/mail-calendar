// Opening a message file the system handed over (docs/os-integration.md, "Opening a message
// file"): copying the `content:` URI into the app's own cache, asking the shared core to read it
// into a reading window's slot, and the words for a file it refused. An attachment that is a
// message opens onto the same screens (docs/reading-window.md).
//
// Split from MessageFileLaunch.kt because this half needs a Context and the cdylib, and that one
// is a pure gate the JVM suite drives.
package eu.allodia.mailcal

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.widget.Toast
import java.io.File
import java.util.UUID
import kotlin.concurrent.thread
import uniffi.mailcal_bindings.AttachmentRow
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.MessageFileException
import uniffi.mailcal_bindings.ReadingSnapshot

/** A message file on screen: the reading window the core holds it under, and its body. */
internal data class OpenMessageFile(val window: String, val body: ReadingSnapshot)

/** Why a message file did not open, as the core said it. */
internal enum class MessageFileRefusal { TOO_LARGE, UNREADABLE, NOT_A_MESSAGE }

internal fun messageFileRefusal(e: MessageFileException): MessageFileRefusal = when (e) {
    is MessageFileException.TooLarge -> MessageFileRefusal.TOO_LARGE
    is MessageFileException.Unreadable -> MessageFileRefusal.UNREADABLE
    is MessageFileException.NotAMessage -> MessageFileRefusal.NOT_A_MESSAGE
}

internal fun messageFileRefusalText(ctx: Context, refusal: MessageFileRefusal): String = when (refusal) {
    MessageFileRefusal.TOO_LARGE -> L10n.message_file_too_large(ctx)
    MessageFileRefusal.UNREADABLE -> L10n.message_file_unreadable(ctx)
    MessageFileRefusal.NOT_A_MESSAGE -> L10n.message_file_not_a_message(ctx)
}

/**
 * Copies [uri] into the cache, hands the copy to [open] and deletes it again, whatever [open] did:
 * the core keeps the bytes it read for the window. A `content:` URI has no path the core could
 * read, and the grant to read it is this launch's alone.
 *
 * The whole file is copied: the cap is the core's, and a second number here could only disagree
 * with it. Blocking: call it off the main thread.
 */
internal fun <T> withMessageFileCopy(ctx: Context, uri: Uri, open: (path: String) -> T): T? {
    val dir = File(ctx.cacheDir, "message-files").apply { mkdirs() }
    val copy = File(dir, "${UUID.randomUUID()}.eml")
    return try {
        val copied = try {
            ctx.contentResolver.openInputStream(uri)?.use { input ->
                copy.outputStream().use { output -> input.copyTo(output) }
            } != null
        } catch (_: Exception) {
            // A grant revoked, a file gone, a provider that failed: the file could not be read.
            false
        }
        if (copied) open(copy.absolutePath) else null
    } finally {
        copy.delete()
    }
}

// Opens the message file [uri] in a screen of its own over the app, or brings the one already up
// forward. The copy and the core's read run off the main thread; a refused file opens nothing and
// says why.
internal fun MainActivity.openMessageFile(instance: MailcalApp, uri: Uri) {
    val window = MessageFileLaunch.windowId(uri)
    if (bringMessageForward(window)) return
    logUiInfo("message file received")
    thread(name = "mailcal-message-file") {
        val result: Result<OpenMessageFile> = try {
            withMessageFileCopy(this, uri) { path ->
                instance.openMessageFile(window, path)
                OpenMessageFile(window, instance.readingWindowView(window))
            }?.let { Result.success(it) } ?: Result.failure(MessageFileException.Unreadable())
        } catch (e: MessageFileException) {
            Result.failure(e)
        }
        Handler(Looper.getMainLooper()).post { messageFileOpened(instance, result) }
    }
}

// Opens attachment [attachment] of the message [reading] shows as a message on a screen of its
// own, or brings the screen it already opened back. The core reads it off the main thread; a
// refusal is said as a failed open is, and nothing opens.
internal fun MainActivity.openMessageAttachment(
    instance: MailcalApp,
    account: String,
    key: String,
    reading: ReadingSnapshot?,
    attachment: AttachmentRow,
) {
    val windows = openedMessageFiles.map { it.window }
    when (val open = MessageAttachmentLaunch.decide(account, key, reading, attachment, windows)) {
        is MessageAttachmentOpen.Forward -> bringMessageForward(open.window)
        is MessageAttachmentOpen.Open -> thread(name = "mailcal-message-attachment") {
            val result: Result<OpenMessageFile> = try {
                when (val source = open.source) {
                    is MessageAttachmentSource.Mailbox ->
                        instance.openMessageAttachment(open.window, source.account, source.key, attachment.id)
                    is MessageAttachmentSource.File ->
                        instance.openMessageFileAttachment(open.window, source.window, attachment.id)
                }
                Result.success(OpenMessageFile(open.window, instance.readingWindowView(open.window)))
            } catch (e: MessageFileException) {
                Result.failure(e)
            }
            Handler(Looper.getMainLooper()).post { messageFileOpened(instance, result) }
        }
    }
}

// Moves the screen of [window] back on top, if it is open.
private fun MainActivity.bringMessageForward(window: String): Boolean {
    val open = openedMessageFiles.firstOrNull { it.window == window } ?: return false
    openedMessageFiles = openedMessageFiles - open + open
    return true
}

private fun MainActivity.messageFileOpened(instance: MailcalApp, result: Result<OpenMessageFile>) {
    result.onSuccess { file ->
        // On top of the screens already open: back returns to the one it was opened from.
        openedMessageFiles = openedMessageFiles.filterNot { it.window == file.window } + file
    }.onFailure { error ->
        val refusal = (error as? MessageFileException)?.let(::messageFileRefusal) ?: MessageFileRefusal.UNREADABLE
        logUiInfo("message file refused: $refusal")
        Toast.makeText(this, messageFileRefusalText(this, refusal), Toast.LENGTH_LONG).show()
    }
}

// The top screen goes: the core drops the message's bytes with the window's body.
internal fun MainActivity.closeMessageFile(instance: MailcalApp) {
    val file = openedMessageFiles.lastOrNull() ?: return
    openedMessageFiles = openedMessageFiles.dropLast(1)
    instance.closeReadingWindow(file.window)
}
