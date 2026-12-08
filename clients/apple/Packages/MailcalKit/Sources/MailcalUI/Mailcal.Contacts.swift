// The shell's contacts surface: the list column, the detail pane, and opening one person.
//
// Contacts follow the mail layout rather than the calendar's: a list beside a detail on macOS and
// iPad, and a push on iPhone. That is what the data is, a list of people you pick one of, where
// the calendar is one wide grid with nothing to select beside it.

import MailcalBindings
import SwiftUI

extension ContentView {
    /// The contacts list column. Search goes into the **core**, not a filter over the rows already
    /// loaded: the core matches name, email, phone, organisation and title, so every client narrows
    /// identically (docs/contacts.md §2). The address book chosen in the pane narrows it in the
    /// core as well (docs/contacts-pane.md).
    var contactsList: some View {
        let book = model.chosenAddressBook
        return ContactsListView(
            rows: model.contacts,
            book: model.chosenAddressBookName,
            // Without the Mac's pane, the books are offered from the list's title instead
            // (docs/contacts-pane.md, rule 11). The iPhone draws that title in its navigation bar.
            books: hasContactsPane ? [] : model.addressBooks,
            onChooseBook: { model.chooseAddressBook($0) },
            onSearch: { query in model.searchContacts(query) },
            onWiden: { model.chooseAddressBook(nil) },
            onOpen: { row in openContact(row) },
            // No row is highlighted on iPhone: opening pushes a screen rather than filling a
            // second column, so there is nothing beside the list to point at.
            selectedID: hasContactsDetailPane ? openedContact?.id : nil,
            // Same distinction, second consequence: the phone's navigation bar already says
            // "Contacts", so the list must not say it again directly underneath.
            showsTitle: hasContactsDetailPane,
            canCreate: !contactTargets.isEmpty,
            onCreate: { contactEditor = .create(targets: contactTargets) },
            writeLine: model.contactWriteLine
        )
        .task { await loadContactTargets() }
        // The core preselects the chosen book for a new contact, so the targets follow the choice.
        .onChange(of: book.map { [$0.account, $0.id] }) { _, _ in Task { await loadContactTargets() } }
        // The list is a snapshot and the detail is a pull, so refreshing the rows leaves the pane
        // beside them showing what the person held before the save that published them.
        .onChange(of: model.contacts) { _, _ in reopenContact() }
        // And a write's settling: deleting one of two cards in the same account leaves the row as
        // it was, and a detail still offering the deleted card would delete it again.
        .onChange(of: model.contactWriteStatus) { _, _ in reopenContact() }
        .sheet(item: $contactEditor) { editor in
            ContactEditorView(
                model: editor,
                onSave: { intent in
                    contactEditor = nil
                    model.app?.dispatch(intent: intent)
                },
                onCancel: { contactEditor = nil }
            )
        }
        .sheet(isPresented: choosingContactCard, onDismiss: askDeleteAfterChoice) {
            if let question = contactCardChoice {
                ContactCardChoiceView(
                    question: question,
                    onPick: { card in pickContactCard(card, for: question.purpose) },
                    onCancel: { contactCardChoice = nil }
                )
            }
        }
    }

    /// The confirmation before a delete, always asked and naming the account. On the detail, where
    /// Delete is pressed: an alert on the list is not presented while the iPhone has pushed the
    /// detail over it. An alert rather than a confirmation dialog, for the reason the
    /// remove-account prompt is one: an iPad popover drops Cancel.
    func askingContactDelete(_ detail: some View) -> some View {
        detail.alert(
            contactDeleteQuestion?.title ?? "",
            isPresented: $contactDeleteAsking,
            presenting: contactDeleteQuestion
        ) { question in
            Button(L10n.action_delete(), role: .destructive) {
                contactDeleteQuestion = nil
                model.app?.dispatch(intent: question.intent)
            }
            Button(L10n.action_cancel(), role: .cancel) { contactDeleteQuestion = nil }
                .keyboardShortcut(.defaultAction)
        } message: { question in
            Text(question.message)
        }
    }

    /// Whether the contacts pane is on screen, which offers the address books itself: the Mac's.
    /// Elsewhere the list's title offers them (docs/contacts-pane.md, rule 11).
    var hasContactsPane: Bool {
        #if os(macOS)
        return true
        #else
        return false
        #endif
    }

    /// The answer to "which account?": an edit opens the editor on that card, a delete goes on to
    /// its confirmation once the sheet has gone.
    private func pickContactCard(_ card: ContactCardChoice, for purpose: ContactCardQuestion.Purpose) {
        contactCardChoice = nil
        guard let person = openedContact?.id else { return }
        switch purpose {
        case .edit: openContactEditor(person: person, card: card)
        case .delete: contactDeleteQuestion = ContactDeleteQuestion(person: person, card: card)
        }
    }

    private func askDeleteAfterChoice() {
        if contactDeleteQuestion != nil { contactDeleteAsking = true }
    }

    /// Whether the "which account?" question is open. A binding rather than `sheet(item:)`
    /// because the question is a list of cards, which has no identity of its own to key a sheet on.
    private var choosingContactCard: Binding<Bool> {
        Binding(get: { contactCardChoice != nil }, set: { if !$0 { contactCardChoice = nil } })
    }

    /// The contacts detail column: the opened person, or the placeholder.
    @ViewBuilder var contactsDetailPane: some View {
        if let openedContact {
            askingContactDelete(ContactDetailView(
                detail: openedContact.detail,
                accountLabels: model.contactAccountLabels,
                onEdit: openedContact.detail.editableCards.isEmpty
                    ? nil
                    : { beginEditContact(openedContact.detail) },
                onDelete: openedContact.detail.editableCards.isEmpty
                    ? nil
                    : { beginDeleteContact(openedContact.detail) }
            ))
        } else {
            ContactDetailPlaceholder()
        }
    }

    /// Whether this platform shows the contact detail beside the list rather than pushing it.
    var hasContactsDetailPane: Bool {
        #if os(macOS)
        return true
        #else
        return hSize != .compact
        #endif
    }

    /// Opens one person's detail.
    ///
    /// The lookup blocks on the core's runtime and lands on the store's connection thread, so it is
    /// awaited off the main thread rather than read inline while rendering. A `nil` answer means the
    /// person is genuinely gone, never merely renumbered, since the core keeps ids retired by a
    /// merge pointing at the surviving person, so the selection is cleared rather than left
    /// showing someone the list no longer holds.
    func openContact(_ row: ContactRow) {
        Task { @MainActor in
            show(await model.contactDetail(row.id))
        }
    }

    /// Re-reads whatever person is open, on the same terms as `openContact`.
    ///
    /// A refresh of what is on screen, never a reason to change who is: an answer that arrives
    /// after the user has picked someone else is dropped rather than drawn over them.
    func reopenContact() {
        guard let id = openedContact?.id else { return }
        Task { @MainActor in
            let detail = await model.contactDetail(id)
            guard openedContact?.id == id else { return }
            show(detail)
        }
    }

    /// Puts `detail` on screen. The same person is updated in place, since a new wrapper equal by
    /// person would not redraw (see `OpenedContact`).
    private func show(_ detail: ContactDetail?) {
        if let detail, let opened = openedContact, opened.id == detail.id {
            opened.detail = detail
        } else {
            openedContact = detail.map(OpenedContact.init(detail:))
        }
    }

    /// Reads the writable address books, off the main thread for the same reason as the detail.
    ///
    /// Read on entering the surface rather than when the create button is pressed, because the
    /// answer decides whether that button exists at all.
    func loadContactTargets() async {
        contactTargets = ContactBookChoice.from(
            await model.contactTargets(),
            accountLabels: model.contactAccountLabels
        )
    }

    /// The Edit button beside an open person.
    ///
    /// One editable card opens straight into the form. Several is a question only the user can
    /// answer, because a person is several accounts' cards and an edit writes to exactly one of
    /// them (docs/contacts.md §3).
    func beginEditContact(_ detail: ContactDetail) {
        let cards = ContactCardChoice.from(
            detail.editableCards,
            accountLabels: model.contactAccountLabels
        )
        if cards.count == 1 {
            openContactEditor(person: detail.id, card: cards[0])
        } else if cards.count > 1 {
            contactCardChoice = ContactCardQuestion(purpose: .edit, cards: cards)
        }
    }

    /// The Delete button beside an open person: which account first when there are several, then
    /// always a confirmation naming it (docs/contacts.md §3).
    func beginDeleteContact(_ detail: ContactDetail) {
        let cards = ContactCardChoice.from(
            detail.editableCards,
            accountLabels: model.contactAccountLabels
        )
        switch ContactDeleteStep.of(person: detail.id, cards: cards) {
        case .none: break
        case .choose(let question): contactCardChoice = question
        case .confirm(let question):
            contactDeleteQuestion = question
            contactDeleteAsking = true
        }
    }

    /// Reads one card's values, then opens the editor on them.
    ///
    /// Seeded from the **card** and never from the person on screen: the person is a merge, so its
    /// values belong to different accounts' cards, and saving them into one would file the work
    /// address book's details in the personal one. A card that has gone (a sync deleted it between
    /// the tap and the read) opens no editor: seeding one from nothing would offer to save a blank
    /// card over it.
    func openContactEditor(person: String, card: ContactCardChoice) {
        Task { @MainActor in
            guard let seed = await model.contactCard(
                person: person, account: card.account, card: card.card
            ) else { return }
            contactEditor = .edit(
                EditedCard(person: person, account: card.account, card: card.card),
                seed: seed
            )
        }
    }
}
