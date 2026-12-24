//! Tests for [`super`]: which address books the pane lists, in what order, and which is selected.

use std::collections::BTreeSet;

use engine_core::{
    contact::{AddressBook, ContactSourceClass},
    ids::AddressBookId,
};

use super::*;

fn book(id: &str, name: &str, class: ContactSourceClass, default: bool) -> AddressBook {
    let mut book = AddressBook::new(AddressBookId::try_from(id).unwrap(), name, class);
    book.is_default = default;
    book
}

fn account(id: &str, books: Vec<AddressBook>, writable: &[&str]) -> AccountBooks {
    AccountBooks {
        account: id.to_owned(),
        address: format!("{id}@example.org"),
        expanded: true,
        books,
        writable: writable
            .iter()
            .map(|id| AddressBookId::try_from(*id).unwrap())
            .collect(),
    }
}

fn holding(books: &[(&str, &str)]) -> BTreeSet<AddressBookRef> {
    books
        .iter()
        .map(|(account, book)| AddressBookRef {
            account: (*account).to_owned(),
            address_book: (*book).to_owned(),
        })
        .collect()
}

fn names(group: &AddressBookGroup) -> Vec<&str> {
    group.books.iter().map(|row| row.name.as_str()).collect()
}

#[test]
fn the_default_book_leads_and_the_rest_follow_by_name() {
    let groups = groups(
        vec![account(
            "work",
            vec![
                book("z", "Zeta", ContactSourceClass::Personal, false),
                book("e", "Émile's", ContactSourceClass::Personal, false),
                book("d", "Main", ContactSourceClass::Personal, true),
                book("a", "alpha", ContactSourceClass::Personal, false),
            ],
            &["z", "e", "d", "a"],
        )],
        &BTreeSet::new(),
        None,
    );
    assert_eq!(names(&groups[0]), ["Main", "alpha", "Émile's", "Zeta"]);
    assert_eq!(groups[0].address, "work@example.org");
}

#[test]
fn only_personal_books_are_listed() {
    let groups = groups(
        vec![account(
            "work",
            vec![
                book("mine", "Contacts", ContactSourceClass::Personal, true),
                book("dir", "Directory", ContactSourceClass::Directory, false),
                book(
                    "other",
                    "Other contacts",
                    ContactSourceClass::Suggested,
                    false,
                ),
            ],
            &["mine"],
        )],
        &holding(&[("work", "mine"), ("work", "dir"), ("work", "other")]),
        None,
    );
    assert_eq!(names(&groups[0]), ["Contacts"]);
}

#[test]
fn a_read_only_book_is_listed_only_while_it_holds_somebody() {
    let books = vec![
        book("mine", "Contacts", ContactSourceClass::Personal, true),
        book("shared", "Team", ContactSourceClass::Personal, false),
        book(
            "groups",
            "Contact groups",
            ContactSourceClass::Personal,
            false,
        ),
        book("empty", "New book", ContactSourceClass::Personal, false),
    ];
    let groups = groups(
        vec![account("work", books, &["mine", "empty"])],
        &holding(&[("work", "mine"), ("work", "shared")]),
        None,
    );
    // The writable empty book is there to save into; the read-only empty one has nothing to show.
    assert_eq!(names(&groups[0]), ["Contacts", "New book", "Team"]);
    let team = &groups[0].books[2];
    assert!(!team.can_write);
    assert!(groups[0].books[0].can_write);
}

#[test]
fn holding_is_per_account() {
    // The same book id in another account says nothing about this one.
    let groups = groups(
        vec![account(
            "home",
            vec![book("shared", "Team", ContactSourceClass::Personal, false)],
            &[],
        )],
        &holding(&[("work", "shared")]),
        None,
    );
    assert_eq!(groups, []);
}

#[test]
fn an_account_with_no_listed_book_has_no_group_and_order_is_kept() {
    let groups = groups(
        vec![
            account(
                "b-first",
                vec![book("x", "X", ContactSourceClass::Personal, false)],
                &["x"],
            ),
            account(
                "nothing",
                vec![book(
                    "dir",
                    "Directory",
                    ContactSourceClass::Directory,
                    false,
                )],
                &[],
            ),
            account(
                "a-second",
                vec![book("y", "Y", ContactSourceClass::Personal, false)],
                &["y"],
            ),
        ],
        &BTreeSet::new(),
        None,
    );
    let accounts: Vec<_> = groups.iter().map(|group| group.account.as_str()).collect();
    assert_eq!(accounts, ["b-first", "a-second"]);
}

#[test]
fn the_selected_book_is_marked_in_its_own_account_only() {
    let shared = |id| {
        account(
            id,
            vec![book("book", "Contacts", ContactSourceClass::Personal, true)],
            &["book"],
        )
    };
    let chosen = AddressBookRef {
        account: "home".to_owned(),
        address_book: "book".to_owned(),
    };
    let groups = groups(
        vec![shared("work"), shared("home")],
        &BTreeSet::new(),
        Some(&chosen),
    );
    assert!(!groups[0].books[0].selected);
    assert!(groups[1].books[0].selected);
    assert!(lists(&groups, &chosen));
    assert!(!lists(
        &groups,
        &AddressBookRef {
            account: "gone".to_owned(),
            address_book: "book".to_owned(),
        }
    ));
}

#[test]
fn a_shut_group_keeps_its_books_for_the_client_to_hide() {
    let mut shut = account(
        "work",
        vec![book("x", "X", ContactSourceClass::Personal, true)],
        &["x"],
    );
    shut.expanded = false;
    let groups = groups(vec![shut], &BTreeSet::new(), None);
    assert!(!groups[0].expanded);
    assert_eq!(groups[0].books.len(), 1);
}
