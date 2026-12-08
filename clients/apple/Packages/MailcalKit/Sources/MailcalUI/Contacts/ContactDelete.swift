// What a delete from a contact's detail asks, and in which order (docs/contacts.md §3, "A delete
// asks first, naming the account"). Plain values, so the unit tests hold every decision; the
// sheet and the alert in Mailcal.Contacts.swift only draw them.

import MailcalBindings

/// The "which account?" question, for a person filed in several accounts: a person is several
/// cards, and an edit or a delete goes to exactly one of them.
struct ContactCardQuestion: Equatable {
    enum Purpose: Equatable { case edit, delete }

    let purpose: Purpose
    let cards: [ContactCardChoice]

    var prompt: String {
        switch purpose {
        case .edit: L10n.contacts_pick_card()
        case .delete: L10n.contacts_pick_card_delete()
        }
    }

    var title: String {
        switch purpose {
        case .edit: L10n.contacts_edit()
        case .delete: L10n.contacts_delete()
        }
    }
}

/// The confirmation before `card` of `person` is deleted. It names the account, because a merged
/// person looks like one contact and the user is deleting one account's copy of it.
struct ContactDeleteQuestion: Equatable {
    let person: String
    let card: ContactCardChoice

    var title: String { L10n.contacts_delete_confirm_title(account: card.label) }
    var message: String { L10n.contacts_delete_confirm_message(account: card.label) }

    /// What the alert's Delete dispatches: the one card it named, never the person.
    var intent: Intent { .deleteContact(person: person, account: card.account, card: card.card) }
}

/// Where the Delete button leads.
enum ContactDeleteStep: Equatable {
    /// No card here can be written, so there is nothing to delete; the button is not drawn.
    case none
    /// Several accounts' cards: which one first.
    case choose(ContactCardQuestion)
    /// One card: straight to the confirmation.
    case confirm(ContactDeleteQuestion)

    /// The step the Delete button on `person`'s detail opens, given its editable `cards`.
    static func of(person: String, cards: [ContactCardChoice]) -> Self {
        switch cards.count {
        case 0: .none
        case 1: .confirm(ContactDeleteQuestion(person: person, card: cards[0]))
        default: .choose(ContactCardQuestion(purpose: .delete, cards: cards))
        }
    }
}
