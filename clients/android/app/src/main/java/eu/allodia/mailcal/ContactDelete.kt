// What a delete from a contact's detail asks, and in which order (docs/contacts.md §3, "A delete
// asks first, naming the account"). Plain classes, so the JVM suite holds every decision; the
// sheets and the dialog in MainActivityContacts.kt only draw them.
package eu.allodia.mailcal

import android.content.Context
import uniffi.mailcal_bindings.Intent

/** What a "which account?" question is asked for. */
internal enum class ContactCardPurpose { EDIT, DELETE }

/**
 * The "which account?" question, for a person filed in several accounts: a person is several
 * cards, and a write goes to exactly one of them.
 */
internal data class ContactCardQuestion(
    val purpose: ContactCardPurpose,
    val cards: List<ContactCardChoice>,
) {
    /** The question's sentence. */
    fun prompt(ctx: Context): String = when (purpose) {
        ContactCardPurpose.EDIT -> L10n.contacts_pick_card(ctx)
        ContactCardPurpose.DELETE -> L10n.contacts_pick_card_delete(ctx)
    }
}

/**
 * The confirmation before [card] of [person] is deleted. It names the account, because a merged
 * person looks like one contact and the user is deleting one account's copy of it. Cancel is what
 * back and a tap outside answer.
 */
internal data class ContactDeleteQuestion(val person: String, val card: ContactCardChoice) {
    fun title(ctx: Context): String = L10n.contacts_delete_confirm_title(ctx, card.label)

    fun message(ctx: Context): String = L10n.contacts_delete_confirm_message(ctx, card.label)

    /** What the dialog's Delete dispatches: the one card it named, never the person. */
    fun intent(): Intent = Intent.DeleteContact(person, card.account, card.card)
}

/** Where the Delete button leads. */
internal sealed interface ContactDeleteStep {
    /** No card here can be written, so there is nothing to delete; the button is not drawn. */
    data object None : ContactDeleteStep

    /** Several accounts' cards: which one first. */
    data class Choose(val question: ContactCardQuestion) : ContactDeleteStep

    /** One card: straight to the confirmation. */
    data class Confirm(val question: ContactDeleteQuestion) : ContactDeleteStep

    companion object {
        /** The step the Delete button on [person]'s detail opens, given its editable [cards]. */
        fun of(person: String, cards: List<ContactCardChoice>): ContactDeleteStep = when (cards.size) {
            0 -> None
            1 -> Confirm(ContactDeleteQuestion(person, cards[0]))
            else -> Choose(ContactCardQuestion(ContactCardPurpose.DELETE, cards))
        }
    }
}
