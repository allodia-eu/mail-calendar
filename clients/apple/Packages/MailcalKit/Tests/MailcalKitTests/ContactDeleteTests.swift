// What the Delete button on a contact's detail asks, and what it dispatches (ContactDelete.swift,
// docs/contacts.md §3): which account only when there are several, always a confirmation naming
// it, and a delete of the one card named, never of the person.

import MailcalBindings
import Testing

@testable import MailcalUI

@Suite @MainActor struct ContactDeleteTests {

    private let personal = ContactCardChoice(account: "personal", card: "c1", label: "me@example.test")
    private let work = ContactCardChoice(account: "work", card: "c2", label: "me@work.test")

    @Test func noEditableCardOffersNoDelete() {
        #expect(ContactDeleteStep.of(person: "p", cards: []) == .none)
    }

    @Test func oneCardGoesStraightToTheConfirmationNamingItsAccount() {
        guard case .confirm(let question) = ContactDeleteStep.of(person: "p", cards: [work]) else {
            Issue.record("one card asked which account")
            return
        }
        #expect(question.title.contains("me@work.test"))
        #expect(question.message.contains("me@work.test"))
        #expect(question.intent == .deleteContact(person: "p", account: "work", card: "c2"))
    }

    @Test func severalCardsAskWhichAccountForADelete() {
        let step = ContactDeleteStep.of(person: "p", cards: [personal, work])
        #expect(step == .choose(ContactCardQuestion(purpose: .delete, cards: [personal, work])))
        guard case .choose(let question) = step else { return }
        #expect(question.prompt == L10n.contacts_pick_card_delete())
        #expect(question.prompt != ContactCardQuestion(purpose: .edit, cards: []).prompt)
    }
}
