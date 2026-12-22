// Opening an attachment that is a message, such as a forwarded message or a `.eml` someone sent,
// as a message on a screen of its own rather than through the system (docs/reading-window.md).
// Kept as a plain object, apart from the Activity, so the JVM suite can gate it directly
// (MessageAttachmentLaunchTest).
package eu.allodia.mailcal

import uniffi.mailcal_bindings.AttachmentRow
import uniffi.mailcal_bindings.ReadingSnapshot

/** What an attachment opened as a message is read from. */
internal sealed interface MessageAttachmentSource {
    /** A message in a mailbox: the core fetches the part when its source is not cached. */
    data class Mailbox(val account: String, val key: String) : MessageAttachmentSource

    /** A message from a file or an attachment: the core reads the bytes that window holds. */
    data class File(val window: String) : MessageAttachmentSource
}

/** What Open on an attachment that is a message does. */
internal sealed interface MessageAttachmentOpen {
    /** Its screen is already open: bring it back. */
    data class Forward(val window: String) : MessageAttachmentOpen

    /** Ask the core to open it in the reading window [window]. */
    data class Open(val window: String, val source: MessageAttachmentSource) : MessageAttachmentOpen
}

internal object MessageAttachmentLaunch {

    // The core's mark decides; the client never guesses from a name or a type.
    fun opensInApp(attachment: AttachmentRow): Boolean = attachment.opensAsMessage

    // Where the message [reading] shows is read from. A message from a file is keyed by its
    // window, which stands where a mailbox message's key would.
    fun source(account: String, key: String, reading: ReadingSnapshot?): MessageAttachmentSource =
        if (reading?.fromFile == true) {
            MessageAttachmentSource.File(key)
        } else {
            MessageAttachmentSource.Mailbox(account, key)
        }

    // The reading window attachment [attachmentId] opens in, the same id on every client, so a
    // second Open finds the screen the first one made.
    fun windowId(source: MessageAttachmentSource, attachmentId: UInt): String = when (source) {
        is MessageAttachmentSource.Mailbox -> "attachment:${source.account}/${source.key}#$attachmentId"
        is MessageAttachmentSource.File -> "${source.window}#$attachmentId"
    }

    fun decide(
        account: String,
        key: String,
        reading: ReadingSnapshot?,
        attachment: AttachmentRow,
        openWindows: Collection<String>,
    ): MessageAttachmentOpen {
        val source = source(account, key, reading)
        val window = windowId(source, attachment.id)
        return if (window in openWindows) {
            MessageAttachmentOpen.Forward(window)
        } else {
            MessageAttachmentOpen.Open(window, source)
        }
    }
}
