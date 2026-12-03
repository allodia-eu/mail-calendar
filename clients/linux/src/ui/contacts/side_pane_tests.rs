//! What the contacts pane (`docs/contacts-pane.md`) draws beside the list, and what it asks of the
//! core. Driven through the real [`ContactsPane::render`].
//!
//! Called from the crate's single `gtk::init` test (see [`crate::ui::mailbox::tests`]).

use std::collections::HashMap;

use adw::prelude::*;
use mailcal_bindings::{AddressBookGroup, AddressBookRow, NoticeSeverity};

use super::{super::model::ContactsModel, ContactsPane};
use crate::ui::{
    AppInput, contacts::BookInput, icons, mailbox::tests::rendered_labels,
    notice_rules::AccountMark, setup_widget_tests::descendants,
};

fn book(account: &str, id: &str, name: &str, can_write: bool, selected: bool) -> AddressBookRow {
    AddressBookRow {
        account: account.to_owned(),
        id: id.to_owned(),
        name: name.to_owned(),
        can_write,
        selected,
    }
}

/// Eva's account, open, with a writable and a read-only book; Bob's, shut.
fn groups(chosen: Option<&str>) -> Vec<AddressBookGroup> {
    vec![
        AddressBookGroup {
            account: "eva".to_owned(),
            address: "eva@example.test".to_owned(),
            expanded: true,
            books: vec![
                book(
                    "eva",
                    "personal",
                    "Personal",
                    true,
                    chosen == Some("personal"),
                ),
                book("eva", "shared", "", false, chosen == Some("shared")),
            ],
        },
        AddressBookGroup {
            account: "bob".to_owned(),
            address: "bob@example.test".to_owned(),
            expanded: false,
            books: vec![book("bob", "work", "Work", true, chosen == Some("work"))],
        },
    ]
}

fn model(
    rows: &[mailcal_bindings::ContactRow],
    query: &str,
    chosen: Option<&str>,
) -> ContactsModel {
    ContactsModel::fixture(rows, query, None, &[]).with_books(&groups(chosen))
}

fn pane() -> (ContactsPane, relm4::Receiver<AppInput>) {
    let (sender, receiver) = relm4::channel::<AppInput>();
    (
        ContactsPane::new(&adw::ApplicationWindow::builder().build(), sender),
        receiver,
    )
}

fn rows(pane: &ContactsPane) -> Vec<adw::ActionRow> {
    let list = pane.books.list();
    (0..)
        .map_while(|index| list.row_at_index(index))
        .filter_map(|row| row.downcast::<adw::ActionRow>().ok())
        .collect()
}

fn titles(pane: &ContactsPane) -> Vec<String> {
    rows(pane)
        .iter()
        .map(|row| row.title().to_string())
        .collect()
}

fn icon_names(widget: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants::<gtk::Image>(widget.upcast_ref())
        .iter()
        .filter_map(gtk::Image::icon_name)
        .map(|name| name.to_string())
        .collect()
}

fn chosen(receiver: &relm4::Receiver<AppInput>) -> BookInput {
    match receiver.recv_sync().expect("the pane dispatches") {
        AppInput::ContactsPane(input) => input,
        other => panic!("expected a contacts pane input, got {other:?}"),
    }
}

/// All contacts leads, then each account's heading and, under an open one, its books in the
/// core's order: a nameless book is called "Address book", a read-only one wears a lock, and no
/// row carries a count. A shut group shows its heading alone.
pub(crate) fn the_pane_lists_the_books_under_their_accounts() {
    let (mut pane, _receiver) = pane();
    pane.render(&model(&[], "", None), &HashMap::new());

    assert_eq!(
        titles(&pane),
        [
            "All contacts",
            "eva@example.test",
            "Personal",
            "Address book",
            "bob@example.test"
        ]
    );
    let drawn = rows(&pane);
    assert!(!icon_names(&drawn[2]).contains(&icons::READ_ONLY.to_owned()));
    assert!(icon_names(&drawn[3]).contains(&icons::READ_ONLY.to_owned()));
    assert!(icon_names(&drawn[0]).contains(&icons::CONTACTS_ALL.to_owned()));
    assert!(icon_names(&drawn[2]).contains(&icons::ADDRESS_BOOK.to_owned()));
    assert!(!drawn[1].is_selectable(), "a heading is not a book");
    assert_eq!(
        pane.books.list().selected_row().map(|row| row.index()),
        Some(0),
        "nothing chosen lights All contacts"
    );
    assert_eq!(pane.title.title(), "Contacts");
    assert!(
        !rendered_labels(pane.books.list().upcast_ref())
            .iter()
            .any(|label| !label.is_empty() && label.chars().all(|c| c.is_ascii_digit())),
        "no counts"
    );
}

/// A row asks the core to choose its book, All contacts to choose none, and the chevron to open
/// or shut the group; the pane changes nothing itself.
pub(crate) fn choosing_a_row_and_opening_a_group_go_through_the_core() {
    let (mut pane, receiver) = pane();
    pane.render(&model(&[], "", None), &HashMap::new());
    let drawn = rows(&pane);

    adw::prelude::ActionRowExt::activate(&drawn[2]);
    assert_eq!(
        chosen(&receiver),
        BookInput::Choose(Some(("eva".to_owned(), "personal".to_owned())))
    );
    adw::prelude::ActionRowExt::activate(&drawn[0]);
    assert_eq!(chosen(&receiver), BookInput::Choose(None));
    descendants::<gtk::Button>(drawn[4].upcast_ref())
        .first()
        .expect("the heading's chevron")
        .emit_clicked();
    assert_eq!(
        chosen(&receiver),
        BookInput::Expand {
            account: "bob".to_owned(),
            expanded: true
        }
    );
    assert_eq!(
        pane.title.title(),
        "Contacts",
        "nothing changes until the core answers"
    );
}

/// The core's choice lights its row and titles the list, and the empty screens say whether the
/// book is empty or the search inside it found nobody; only the second offers to search all
/// contacts, which chooses All contacts and leaves the search alone.
pub(crate) fn a_chosen_book_titles_the_list_and_words_its_empty_states() {
    let (mut pane, receiver) = pane();
    pane.render(&model(&[], "", Some("personal")), &HashMap::new());
    assert_eq!(pane.title.title(), "Personal");
    assert_eq!(pane.title.tooltip_text().as_deref(), Some("Personal"));
    assert_eq!(
        pane.books.list().selected_row().map(|row| row.index()),
        Some(2)
    );
    assert_eq!(pane.empty.title(), "No contacts in this address book");
    assert!(!pane.search_everywhere.is_visible());

    pane.render(&model(&[], "zz", Some("personal")), &HashMap::new());
    assert_eq!(pane.empty.title(), "No contacts match your search");
    assert!(pane.search_everywhere.is_visible());
    pane.search_everywhere.emit_clicked();
    assert_eq!(chosen(&receiver), BookInput::Choose(None));
    assert_eq!(pane.search.text(), "zz", "the search is kept");

    pane.render(&model(&[], "zz", None), &HashMap::new());
    assert!(
        !pane.search_everywhere.is_visible(),
        "a search over every contact has nowhere wider to go"
    );
    assert_eq!(pane.title.tooltip_text(), None);

    // A book chosen in a shut group still titles the list, and lights no row: All contacts lit
    // would claim the list is whole.
    pane.render(&model(&[], "", Some("work")), &HashMap::new());
    assert_eq!(pane.title.title(), "Work");
    assert_eq!(pane.books.list().selected_row(), None);
}

/// An account's notice marks its heading here, as it marks its row in the folder tree this pane
/// replaces (`docs/contacts-pane.md`, rule 3).
pub(crate) fn a_book_group_heading_carries_its_accounts_notice_mark() {
    let (mut pane, _receiver) = pane();
    let marks = HashMap::from([(
        "eva".to_owned(),
        AccountMark {
            severity: NoticeSeverity::Blocked,
            label: "Sign in again".to_owned(),
            detail: "Sign in again".to_owned(),
        },
    )]);
    pane.render(&model(&[], "", None), &marks);
    assert_eq!(rows(&pane)[1].subtitle().as_deref(), Some("Sign in again"));
    assert_eq!(rows(&pane)[4].subtitle().unwrap_or_default(), "");

    pane.render(&model(&[], "", None), &HashMap::new());
    assert_eq!(
        rows(&pane)[1].subtitle().unwrap_or_default(),
        "",
        "the mark leaves with the notice"
    );
}
