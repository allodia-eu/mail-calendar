// The Mail tab while a message is open (MainActivityMailboxTab.kt): the ReadingScreen call
// alone carries every mail action a read message offers (reply/forward, archive/delete,
// attachments, invitation response).
package eu.allodia.mailcal

import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import uniffi.mailcal_bindings.ComposeOrigin
import uniffi.mailcal_bindings.ComposePrefill
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.MailcalException
import uniffi.mailcal_bindings.PreferenceIntent
import uniffi.mailcal_bindings.SelectedRow

private const val TAG = "Mailcal"

// A message is open: show its reading view in place of the list.
@Composable
internal fun MainActivity.ReadingTabContent(instance: MailcalApp, opened: OpenedMessage) {
    // Pulled in the same step that sets the core, so never null here.
    val display = displaySettings ?: return
    val ctx = LocalContext.current
    var purging by remember { mutableStateOf<RowPick.Ask?>(null) }
    val close = {
        openedMessage = null
        openedConversation = null
    }
    purging?.let { ask ->
        ConfirmDialog(
            title = L10n.delete_permanently_title(ctx),
            message = purgeMessage(ctx, ask.rows, ask.staysElsewhere),
            action = L10n.action_delete_permanently(ctx),
            tag = "purge",
        ) { yes ->
            purging = null
            if (yes) {
                (ask.then as? RowPick.Write)?.let { instance.dispatch(it.intent) }
                close()
            }
        }
    }
    ReadingScreen(
                            message = opened,
                            reading = reading,
                            conversation = openedConversation,
                            activeZoneId = timeZone?.active,
                            calendarWriteStatus = calendarWriteStatus,
                            onRespondToInvitation = {
                                account, key, response, comment, notify, replySubject ->
                                instance.dispatch(
                                    Intent.RespondToInvitation(
                                        account,
                                        key,
                                        response,
                                        comment,
                                        notify,
                                        replySubject,
                                    )
                                )
                            },
                            onBack = close,
                            // Retry a failed fetch: clear the body (spinner) and re-open.
                            onRetry = {
                                reading = null
                                instance.dispatch(Intent.OpenMessage(opened.account, opened.key))
                            },
                            // Open another message of the same conversation from the strip, keeping
                            // the conversation context so the strip persists (accordion, one body
                            // at a time).
                            onOpenThreadMessage = { next, draft ->
                                openOrResume(instance, next, draft, openedConversation)
                            },
                            // Reply, reply all and forward open the one composer every route
                            // opens, on this message (MainActivityComposer.kt).
                            onCompose = { origin -> openComposer(instance, origin) },
                            // A new message to a person in the header: the same composer and
                            // prefill a mail link gives, over this message.
                            onNewMessage = { link ->
                                openComposer(
                                    instance,
                                    ComposeOrigin.New(null),
                                    ComposePrefill(link.to, link.cc, link.bcc, link.subject, link.body, false, null),
                                )
                            },
                            onSaveAttachment = { account, key, attachmentId, destinationPath ->
                                try {
                                    instance.saveAttachment(account, key, attachmentId, destinationPath)
                                    true
                                } catch (e: MailcalException) {
                                    Log.w(TAG, "attachment save failed: ${e.javaClass.simpleName}")
                                    false
                                }
                            },
                            onOpenMessageAttachment = { account, key, attachment ->
                                openMessageAttachment(instance, account, key, reading, attachment)
                            },
                            onSaveAllAttachments = { account, key, directoryPath ->
                                try {
                                    instance.saveAllAttachments(account, key, directoryPath)
                                } catch (e: MailcalException) {
                                    Log.w(TAG, "save all attachments failed: ${e.javaClass.simpleName}")
                                    null
                                }
                            },
                            onExportMessage = { account, key, destinationPath ->
                                try {
                                    instance.saveMessageSource(account, key, destinationPath)
                                    true
                                } catch (e: MailcalException) {
                                    Log.w(TAG, "message export failed: ${e.javaClass.simpleName}")
                                    false
                                }
                            },
                            // Archive/delete move the message out of the folder; the core hides
                            // the row optimistically, and the screen pops back to the list.
                            onArchive = { account, key -> instance.dispatch(Intent.Archive(account, key)) },
                            // The bar's Delete over this one message: in Trash it deletes for
                            // good, after asking (docs/command-bar.md, rule 8), so the message is
                            // left only once the delete is sent; the question needs this screen.
                            onDelete = { account, key ->
                                val row = SelectedRow.Message(account, key)
                                val item = instance.commandBar(listOf(row)).deleteItem()
                                if (item?.confirm == true) {
                                    if (item.enabled) {
                                        val purge = RowPick.Write(Intent.PermanentlyDelete(account, key))
                                        purging = RowPick.Ask(listOf(row), purge, item.staysElsewhere)
                                    }
                                } else {
                                    instance.dispatch(Intent.Delete(account, key))
                                    close()
                                }
                            },
                            // The overflow's sun/moon: the preference Settings → Reading also shows. The
                            // open message draws again on the SETTINGS pull that follows the press.
                            darkMessages = display.darkMessageBackground,
                            onSetDarkMessages = {
                                instance.setPreference(PreferenceIntent.SetDarkMessageBackground(it))
                            },
                            // Left out where the message's account offers no rules.
                            onCreateRule = if (readingSignals >= 0 && instance.rulesOffered(opened.account)) {
                                { account, key -> createRule(instance, account, key) }
                            } else {
                                null
                            },
                            labels = LabelsAccess.of(instance, mailbox.search, labels),
                            // Labels… is left out where the account offers no labels.
                            labelsOffered = readingSignals >= 0 && instance.labelsOffered(opened.account),
                            // Screenshot only: MAILCAL_SHOWCASE_SCREEN=reply opened this message, so
                            // open its reply composer too; `openComposer` lays the sample reply
                            // text over it.
                            opensReplyOnShow = ShowcaseMode.isOn(this@ReadingTabContent) &&
                                ShowcaseMode.screen(this@ReadingTabContent) == ShowcaseScreen.REPLY,
                        )
}
