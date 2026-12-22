// A message file opened from outside the app, such as a saved `.eml`, as a screen of its own over
// the app; back closes it (docs/os-integration.md, "Opening a message file").
//
// Everything it draws is ReadingScreen's. What differs is that no account, folder or server is
// behind the message: the screen leaves out every action that would need one because the core
// marks the snapshot `fromFile` (docs/reading-actions.md, "A message from a file"), so the mailbox
// handlers here have nothing to do. Its attachments are decoded from the file the core holds for
// the window.
package eu.allodia.mailcal

import android.util.Log
import androidx.compose.runtime.Composable
import uniffi.mailcal_bindings.ComposeOrigin
import uniffi.mailcal_bindings.ComposePrefill
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.MailcalException
import uniffi.mailcal_bindings.PreferenceIntent

private const val TAG = "Mailcal"

@Composable
internal fun MainActivity.MessageFileContent(instance: MailcalApp, file: OpenMessageFile) {
    // Pulled in the same step that sets the core, so never null here.
    val display = displaySettings ?: return
    val body = file.body
    ReadingScreen(
        // The window id stands where a mailbox message's key would: it is the snapshot's key.
        message = OpenedMessage(
            account = "",
            key = file.window,
            subject = body.subject,
            from = body.from,
            avatar = body.avatar,
            date = body.date,
        ),
        reading = body,
        conversation = null,
        activeZoneId = timeZone?.active,
        calendarWriteStatus = calendarWriteStatus,
        onRespondToInvitation = { _, _, _, _, _, _ -> },
        onBack = { closeMessageFile(instance) },
        onRetry = {},
        onOpenThreadMessage = { _, _ -> },
        onCompose = {},
        // A new message to a person in the header: the composer a mail link opens, from the
        // default account.
        onNewMessage = { link ->
            openComposer(
                instance,
                ComposeOrigin.New(null),
                ComposePrefill(link.to, link.cc, link.bcc, link.subject, link.body, false, null),
            )
        },
        onSaveAttachment = { _, window, attachmentId, destinationPath ->
            try {
                instance.saveMessageFileAttachment(window, attachmentId, destinationPath)
                true
            } catch (e: MailcalException) {
                Log.w(TAG, "attachment save failed: ${e.javaClass.simpleName}")
                false
            }
        },
        // A message within this one: the core reads it from the bytes this window holds.
        onOpenMessageAttachment = { account, key, attachment ->
            openMessageAttachment(instance, account, key, body, attachment)
        },
        onSaveAllAttachments = { _, window, directoryPath ->
            try {
                instance.saveAllMessageFileAttachments(window, directoryPath)
            } catch (e: MailcalException) {
                Log.w(TAG, "save all attachments failed: ${e.javaClass.simpleName}")
                null
            }
        },
        onExportMessage = { _, _, _ -> false },
        onArchive = { _, _ -> },
        onDelete = { _, _ -> },
        darkMessages = display.darkMessageBackground,
        onSetDarkMessages = { instance.setPreference(PreferenceIntent.SetDarkMessageBackground(it)) },
    )
}
