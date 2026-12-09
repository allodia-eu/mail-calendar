// The contacts-write half of the running app: the sheets and the confirmation the contacts tab can
// raise, and the off-UI-thread read that seeds the editor.
//
// Split out of MainActivityMailboxTab.kt, which is at the file-length limit; and because this is
// the one place the "an edit names a card, never a person" rule turns into control flow. A person
// is several accounts' cards, so the editor is seeded from ONE of them, chosen by the user when
// there is more than one, and never from the merged detail on screen (docs/contacts.md §3).
package eu.allodia.mailcal

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mailcal_bindings.ContactWriteStatus
import uniffi.mailcal_bindings.ContactsSnapshot
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp

/** The contacts surface's write state: what a create may file into, and what is open over it. */
internal class ContactWriteState {
    /**
     * Where a new contact could be filed, read off the UI thread when the tab is entered. Empty
     * means nowhere, and the screen then offers no create at all rather than one that cannot
     * succeed.
     */
    var targets by mutableStateOf<List<ContactBookChoice>>(emptyList())

    /** The open editor, or null. */
    var editor by mutableStateOf<ContactEditorState?>(null)

    /** The "which account?" question that precedes an edit or a delete of a person filed in more than one. */
    var cardChoice by mutableStateOf<ContactCardQuestion?>(null)

    /** The confirmation before a delete, naming the account. */
    var deleteQuestion by mutableStateOf<ContactDeleteQuestion?>(null)

    /**
     * The person whose card is being chosen or edited: the row's id, which an edit carries so a
     * card retired by a merge still resolves.
     */
    var person by mutableStateOf<String?>(null)

    /** The result of the user's last create or edit, pulled on a CONTACTS_STATUS signal. */
    var status by mutableStateOf(ContactWriteStatus.IDLE)

    /** What the list says about the most recent write, or null when there is nothing to say. */
    fun line(context: android.content.Context): String? = contactWriteLine(context, status)

    /** Closes whatever is open over the list. */
    fun close() {
        editor = null
        cardChoice = null
        deleteQuestion = null
        person = null
    }

    /** The Delete button on [person]'s detail, whose editable cards are [cards]. */
    fun beginDelete(person: String, cards: List<ContactCardChoice>) {
        when (val step = ContactDeleteStep.of(person, cards)) {
            ContactDeleteStep.None -> {}
            is ContactDeleteStep.Choose -> {
                cardChoice = step.question
                this.person = person
            }
            is ContactDeleteStep.Confirm -> deleteQuestion = step.question
        }
    }

    /**
     * The answer to "which account?". A delete goes on to its confirmation and returns null; an
     * edit returns the card, which the caller opens the editor on.
     */
    fun pickCard(card: ContactCardChoice): ContactCardChoice? {
        val question = cardChoice ?: return null
        val person = person ?: return null
        cardChoice = null
        return when (question.purpose) {
            ContactCardPurpose.EDIT -> card
            ContactCardPurpose.DELETE -> {
                this.person = null
                deleteQuestion = ContactDeleteQuestion(person, card)
                null
            }
        }
    }

    /** The confirmation's answer: the intent to dispatch for Delete, null for Cancel. */
    fun answerDelete(delete: Boolean): Intent? {
        val question = deleteQuestion
        deleteQuestion = null
        return if (delete) question?.intent() else null
    }
}

/**
 * What the list says about a contact write in [status], or null when there is nothing to say.
 *
 * `NOT_SAVED` changed nothing on the server; `UNCONFIRMED` may have landed, and the next sync
 * settles which. `INVALID` is stated under the form the user is still looking at, so nothing
 * repeats it here.
 */
internal fun contactWriteLine(
    context: android.content.Context,
    status: ContactWriteStatus,
): String? = when (status) {
    ContactWriteStatus.SAVING -> L10n.contacts_saving(context)
    ContactWriteStatus.SAVED -> L10n.contacts_saved(context)
    ContactWriteStatus.NOT_SAVED -> L10n.contacts_save_failed(context)
    ContactWriteStatus.UNCONFIRMED -> L10n.contacts_save_unconfirmed(context)
    ContactWriteStatus.DELETING -> L10n.contacts_deleting(context)
    ContactWriteStatus.DELETED -> L10n.contacts_deleted(context)
    ContactWriteStatus.NOT_DELETED -> L10n.contacts_delete_failed(context)
    ContactWriteStatus.DELETE_UNCONFIRMED -> L10n.contacts_delete_unconfirmed(context)
    ContactWriteStatus.IDLE, ContactWriteStatus.INVALID -> null
}

/** The editor, the "which account?" question and the delete confirmation, whichever is open. */
@Composable
internal fun MainActivity.ContactWriteSheets(instance: MailcalApp, scope: CoroutineScope) {
    contactWrites.cardChoice?.let { question ->
        ContactCardChoiceSheet(
            question = question,
            onPick = { card ->
                val person = contactWrites.person
                val editing = contactWrites.pickCard(card)
                if (editing != null && person != null) {
                    openContactEditor(instance, scope, person, editing)
                }
            },
            onDismiss = { contactWrites.close() },
        )
    }
    contactWrites.deleteQuestion?.let { question ->
        ContactDeleteDialog(question) { delete ->
            contactWrites.answerDelete(delete)?.let(instance::dispatch)
        }
    }
    contactWrites.editor?.let { state ->
        ContactEditorSheet(
            state = state,
            onSave = { intent ->
                contactWrites.close()
                instance.dispatch(intent)
            },
            onDismiss = { contactWrites.close() },
        )
    }
}

/** Files a contacts snapshot: the people, and the address books the title's menu offers. */
internal fun MainActivity.showContacts(snapshot: ContactsSnapshot) {
    contacts = snapshot.rows
    contactBooks = snapshot.addressBooks
}

/**
 * Reads one card's values off the UI thread, then opens the editor on them.
 *
 * A card that has gone (a sync deleted it between the tap and the read) opens no editor: seeding
 * one from nothing would offer to save a blank card over it.
 */
internal fun MainActivity.openContactEditor(
    instance: MailcalApp,
    scope: CoroutineScope,
    person: String,
    card: ContactCardChoice,
) {
    contactWrites.person = person
    scope.launch {
        val seed = withContext(Dispatchers.IO) {
            instance.contactCard(person, card.account, card.card)
        }
        if (seed == null) {
            contactWrites.person = null
            return@launch
        }
        contactWrites.editor = ContactEditorState.edit(
            EditCardTarget(person = person, account = card.account, card = card.card),
            seed,
        )
    }
}

/** Asks before a card is deleted, naming its account; back or a tap outside cancels. */
@Composable
private fun ContactDeleteDialog(question: ContactDeleteQuestion, onAnswer: (Boolean) -> Unit) {
    val ctx = LocalContext.current
    AlertDialog(
        onDismissRequest = { onAnswer(false) },
        title = { Text(question.title(ctx)) },
        text = { Text(question.message(ctx)) },
        confirmButton = {
            TextButton(onClick = { onAnswer(true) }, modifier = Modifier.testTag("contact-delete-confirm")) {
                Text(L10n.action_delete(ctx), color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = {
            TextButton(onClick = { onAnswer(false) }, modifier = Modifier.testTag("contact-delete-cancel")) {
                Text(L10n.action_cancel(ctx))
            }
        },
        modifier = Modifier.testTag("contact-delete-question"),
    )
}
