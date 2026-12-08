//! Pure contacts state for the Linux client: the people on screen, the search that narrowed them,
//! and the person opened beside them.
//!
//! Everything that could differ between clients arrives already decided; the join, the ordering,
//! the section letter, the monogram and the matching all live in the core (`docs/contacts.md`
//! §2), and this file adds no sorting, no re-bucketing and no matching of its own. What it does
//! is turn one flat ordered list into what a row draws: the section letter only where it changes,
//! the "In N accounts" disclosure only where there is a merge to disclose, and the localised copy
//! the core deliberately does not carry.

use mailcal_bindings::{
    AccountRow, ContactDetail, ContactEdit, ContactRow, ContactTarget, ContactWriteStatus,
    MailcalApp,
};

pub(crate) use super::detail::{CardChoice, PersonDetail, ValueGroup};
use super::{
    books::{self, Book, BookGroup},
    detail::{account_label, build_detail},
    editor::{BookChoice, ContactEditor, EditTarget},
};
use crate::{l10n, ui::avatar::AvatarData};

/// What the list column has to show. The two empty states are deliberately different sentences:
/// telling someone who has just searched "No contacts yet" reads as though theirs had vanished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListState {
    /// People to render.
    Rows,
    /// Nothing has synced yet, and no search is narrowing it.
    NoContacts,
    /// A search is active and matched nobody.
    NoResults,
    /// The chosen address book holds nobody (`docs/contacts-pane.md`, rule 6).
    BookEmpty,
    /// A search inside the chosen address book matched nobody; the way out is to search all
    /// contacts.
    NoResultsInBook,
}

/// One list row as the pane draws it; the row is rebuilt when this changes, so a field the row
/// shows and this omits would leave a stale row on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersonRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) email: String,
    pub(crate) avatar: AvatarData,
    /// The A–Z header to draw **above** this row, or `None` when the row before it already
    /// carries it.
    pub(crate) section: Option<String>,
    /// The merge disclosure, or `None` for an ordinary contact.
    pub(crate) accounts: Option<String>,
}

/// What a "which account?" question is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardPurpose {
    Edit,
    Delete,
}

/// The "which account?" question: a person filed in several accounts is several cards, and a
/// write goes to exactly one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardQuestion {
    pub(crate) purpose: CardPurpose,
    /// The person asked about, held here so the answer names them whoever is open by then.
    pub(crate) person: String,
    pub(crate) choices: Vec<CardChoice>,
}

/// The card a delete would remove, and the account address the confirmation names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeleteQuestion {
    pub(crate) target: EditTarget,
    pub(crate) account: String,
}

/// The contacts surface's whole state.
#[derive(Default)]
pub(crate) struct ContactsModel {
    rows: Vec<PersonRow>,
    query: String,
    /// The pane's address books, with the one the list is narrowed to marked.
    books: Vec<BookGroup>,
    /// Set when the chosen book changes, so the new-contact targets are read again: the core
    /// preselects the chosen writable book (`docs/contacts-pane.md`, rule 8).
    book_changed: bool,
    opened: Option<PersonDetail>,
    lookup: u64,
    /// Where a new contact could be filed. Empty means nowhere, and the surface offers no
    /// create at all rather than one that cannot succeed.
    targets: Vec<BookChoice>,
    /// The open editor, and a counter the pane compares against so one editor is presented
    /// once. The same shape the calendar's dialog uses, for the same reason: `render` runs on
    /// every model change, and a dialog keyed on `Some`/`None` alone would be re-presented by
    /// an unrelated one.
    editor: Option<ContactEditor>,
    editor_generation: u64,
    /// The "which account?" question, when a merged person has more than one editable card.
    card_choice: Option<CardQuestion>,
    choice_generation: u64,
    /// The confirmation before a delete, naming the account (`docs/contacts.md` §3).
    delete_question: Option<DeleteQuestion>,
    delete_generation: u64,
    write_status: ContactWriteStatus,
}

impl ContactsModel {
    pub(crate) fn rows(&self) -> &[PersonRow] {
        &self.rows
    }

    pub(crate) fn opened(&self) -> Option<&PersonDetail> {
        self.opened.as_ref()
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Whether the surface may offer to create a contact: only with somewhere to put one.
    pub(crate) fn can_create(&self) -> bool {
        !self.targets.is_empty()
    }

    pub(crate) fn write_status(&self) -> ContactWriteStatus {
        self.write_status
    }

    pub(crate) fn editor(&self) -> Option<&ContactEditor> {
        self.editor.as_ref()
    }

    pub(crate) fn editor_generation(&self) -> u64 {
        self.editor_generation
    }

    pub(crate) fn card_choice(&self) -> Option<&CardQuestion> {
        self.card_choice.as_ref()
    }

    pub(crate) fn delete_question(&self) -> Option<&DeleteQuestion> {
        self.delete_question.as_ref()
    }

    pub(crate) fn delete_generation(&self) -> u64 {
        self.delete_generation
    }

    pub(crate) fn choice_generation(&self) -> u64 {
        self.choice_generation
    }

    pub(crate) fn state(&self) -> ListState {
        if !self.rows.is_empty() {
            return ListState::Rows;
        }
        match (self.query.trim().is_empty(), self.chosen_book().is_some()) {
            (true, false) => ListState::NoContacts,
            (true, true) => ListState::BookEmpty,
            (false, false) => ListState::NoResults,
            (false, true) => ListState::NoResultsInBook,
        }
    }

    pub(crate) fn books(&self) -> &[BookGroup] {
        &self.books
    }

    /// The address book the list is narrowed to, or `None` for every contact.
    pub(crate) fn chosen_book(&self) -> Option<&Book> {
        books::chosen(&self.books)
    }

    /// Whether the chosen book changed since this was last asked.
    pub(crate) fn take_book_change(&mut self) -> bool {
        std::mem::take(&mut self.book_changed)
    }

    /// Reads the snapshot the core just published.
    pub(crate) fn refresh(&mut self, app: &MailcalApp) {
        let snapshot = app.contact_list();
        self.rows = people(&snapshot.rows);
        self.set_books(books::project(&snapshot.address_books));
    }

    fn set_books(&mut self, books: Vec<BookGroup>) {
        let before = self.chosen_book().map(Book::key);
        self.books = books;
        if self.chosen_book().map(Book::key) != before {
            self.book_changed = true;
        }
    }

    /// Reads the write status the core just published.
    pub(crate) fn refresh_write_status(&mut self, app: &MailcalApp) {
        self.write_status = app.contact_write_status();
    }

    /// Files the writable address books, read off the UI thread when the surface opened.
    pub(crate) fn set_targets(&mut self, targets: &[ContactTarget], accounts: &[AccountRow]) {
        // The account's address is what a user recognises; the book's name only matters when
        // one account offers several, where the address alone would repeat.
        let mut per_account = std::collections::BTreeMap::new();
        for target in targets {
            *per_account.entry(target.account.clone()).or_insert(0_usize) += 1;
        }
        self.targets = targets
            .iter()
            .map(|target| {
                let account = account_label(&target.account, accounts);
                let label = if per_account.get(&target.account).copied().unwrap_or(0) > 1
                    && !target.name.is_empty()
                {
                    format!("{account} ({})", target.name)
                } else {
                    account
                };
                BookChoice {
                    account: target.account.clone(),
                    book: target.address_book.clone(),
                    label,
                    is_default: target.is_default,
                }
            })
            .collect();
    }

    /// Opens the create form. The caller has already checked there is somewhere to file it.
    pub(crate) fn begin_create(&mut self) {
        self.open_editor(ContactEditor::create(self.targets.clone()));
    }

    /// Opens the edit form on one card, seeded with what that card holds.
    pub(crate) fn begin_edit(&mut self, target: EditTarget, seed: ContactEdit) {
        self.open_editor(ContactEditor::edit(target, seed));
    }

    /// Raises the "which account?" question for a person filed in several.
    pub(crate) fn ask_which_card(
        &mut self,
        purpose: CardPurpose,
        person: String,
        choices: Vec<CardChoice>,
    ) {
        self.card_choice = Some(CardQuestion {
            purpose,
            person,
            choices,
        });
        self.choice_generation = self.choice_generation.wrapping_add(1);
    }

    /// The Delete button beside the open person: one editable card goes straight to the
    /// confirmation, several ask which first. A delete is never one press.
    pub(crate) fn begin_delete(&mut self) {
        let Some((person, cards)) = self.open_person() else {
            return;
        };
        let person = person.to_owned();
        match cards {
            [] => (),
            [only] => {
                let only = only.clone();
                self.confirm_delete(person, &only);
            }
            several => {
                let choices = several.to_vec();
                self.ask_which_card(CardPurpose::Delete, person, choices);
            }
        }
    }

    /// Asks before deleting `person`'s `card`, naming its account.
    pub(crate) fn confirm_delete(&mut self, person: String, card: &CardChoice) {
        self.delete_question = Some(DeleteQuestion {
            target: EditTarget {
                person,
                account: card.account.clone(),
                card: card.card.clone(),
            },
            account: card.label.clone(),
        });
        self.card_choice = None;
        self.delete_generation = self.delete_generation.wrapping_add(1);
    }

    /// The confirmation was answered, either way.
    pub(crate) fn close_delete_question(&mut self) {
        self.delete_question = None;
    }

    /// The person the detail is showing, and the cards it can be edited through.
    pub(crate) fn open_person(&self) -> Option<(&str, &[CardChoice])> {
        self.opened
            .as_ref()
            .map(|person| (person.id.as_str(), person.editable.as_slice()))
    }

    pub(crate) fn close_editor(&mut self) {
        self.editor = None;
        self.card_choice = None;
    }

    fn open_editor(&mut self, editor: ContactEditor) {
        self.card_choice = None;
        self.editor = Some(editor);
        self.editor_generation = self.editor_generation.wrapping_add(1);
    }

    /// Entering the surface. The query is dropped here **and** dispatched as an empty
    /// `SearchContacts`, as one action: the search box is view state that dies with the view, but
    /// the query lives in the core, so leaving mid-search and coming back would otherwise show a
    /// filtered list under an empty box; a narrowing the user can no longer see.
    pub(crate) fn entered(&mut self) {
        self.query.clear();
    }

    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
    }

    /// Claims the next detail lookup, invalidating any still in flight.
    ///
    /// `contact_detail` is network-free but blocks on the core's runtime and lands on the store's
    /// connection thread, so it runs off the UI thread; and two people opened in quick
    /// succession answer in whatever order that thread hands them back. The later **request**
    /// wins, never the earlier answer.
    pub(crate) fn begin_lookup(&mut self) -> u64 {
        self.lookup = self.lookup.wrapping_add(1);
        self.lookup
    }

    /// Files a lookup's answer, unless a newer one has already been asked for.
    ///
    /// `None` means the person is genuinely gone: never merely renumbered. Merging retires ids
    /// and the core keeps the retired ones pointing at the survivor, so a row still held after a
    /// background sync merged it opens fine without refreshing the list first.
    pub(crate) fn finish_lookup(
        &mut self,
        lookup: u64,
        detail: Option<&ContactDetail>,
        accounts: &[AccountRow],
    ) {
        if lookup != self.lookup {
            return;
        }
        self.opened = detail.map(|detail| build_detail(detail, accounts));
    }
}

/// Projects the core's ordered rows, deciding each row's header from the one before it.
///
/// Compared with the previous row rather than re-bucketed by key: the core hands back one flat
/// ordered list, and re-grouping it here would be a second ordering that could disagree with the
/// first. Order in, order out.
fn people(rows: &[ContactRow]) -> Vec<PersonRow> {
    let mut previous: Option<&str> = None;
    let mut projected = Vec::with_capacity(rows.len());
    for row in rows {
        let section = (previous != Some(row.section.as_str())).then(|| row.section.clone());
        previous = Some(&row.section);
        projected.push(PersonRow {
            id: row.id.clone(),
            name: display_name(&row.display_name),
            email: row.primary_email.clone(),
            avatar: AvatarData::from(&row.avatar),
            section,
            accounts: discloses_accounts(row.account_count)
                .then(|| l10n::contacts_in_accounts(i64::from(row.account_count))),
        });
    }
    projected
}

/// Whether a row must say it is a merge.
///
/// Only above one: "In 1 accounts" on every ordinary contact is noise, and ungrammatical noise.
/// The count is of distinct **accounts**, which the core has already collapsed to; a client must
/// not recount from the source cards.
fn discloses_accounts(count: u32) -> bool {
    count > 1
}

/// The name a row shows.
///
/// A card may legitimately carry an address and no name, and the core emits an **empty** name for
/// it rather than a placeholder of its own; one in the core could only ever be English, and a
/// client cannot substitute for a string it has no way to detect. Empty is the signal.
pub(super) fn display_name(name: &str) -> String {
    if name.is_empty() {
        l10n::contacts_no_name().to_owned()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
impl ContactsModel {
    /// A model already in a given state, for the widget tests next door; they drive the real
    /// `render`, so they need a model without a core behind it.
    pub(super) fn fixture(
        rows: &[ContactRow],
        query: &str,
        opened: Option<&ContactDetail>,
        accounts: &[AccountRow],
    ) -> Self {
        let mut model = Self {
            rows: people(rows),
            query: query.to_owned(),
            ..Self::default()
        };
        let lookup = model.begin_lookup();
        model.finish_lookup(lookup, opened, accounts);
        model
    }

    /// The same fixture, with the pane's address books.
    pub(super) fn with_books(mut self, groups: &[mailcal_bindings::AddressBookGroup]) -> Self {
        self.set_books(books::project(groups));
        self
    }

    /// The same fixture, with somewhere a contact could be saved.
    pub(super) fn with_targets(
        mut self,
        targets: &[ContactTarget],
        accounts: &[AccountRow],
    ) -> Self {
        self.set_targets(targets, accounts);
        self
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
