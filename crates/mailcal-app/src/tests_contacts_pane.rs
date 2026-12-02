//! The whole contacts list and the pane of address books beside it (`docs/contacts-pane.md`).

use mailcal_viewmodel::AddressBookRef;

use super::*;

fn book(account: &str, id: &str) -> AddressBookRef {
    AddressBookRef {
        account: account.to_owned(),
        address_book: id.to_owned(),
    }
}

async fn select(app: &crate::App<fake::MailOnly>, chosen: Option<AddressBookRef>) {
    app.dispatch(crate::Intent::Contacts(ContactsIntent::SelectAddressBook {
        book: chosen,
    }))
    .await;
}

fn names(app: &crate::App<fake::MailOnly>) -> Vec<String> {
    app.contacts()
        .rows
        .into_iter()
        .map(|row| row.display_name)
        .collect()
}

/// Regression: the list stopped at 200 people, so an address book of any size showed the first
/// letters of the alphabet and nothing after them.
#[tokio::test]
async fn every_contact_is_listed_however_many_there_are() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let cards = (0..260_u32)
        .map(|n| {
            let letter = char::from(b'A' + u8::try_from(n % 26).unwrap());
            card(
                &format!("c{n}"),
                "book",
                &format!("{letter}lex {n:03}"),
                &format!("p{n}@example.test"),
            )
        })
        .collect();
    let app = app(
        vec![account(
            "home",
            vec![Box::new(FakeContacts::new("book", cards))],
        )],
        &surfaces,
    );

    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;

    let rows = app.contacts().rows;
    assert_eq!(rows.len(), 260);
    assert_eq!(rows.first().unwrap().section, "A");
    assert_eq!(rows.last().unwrap().section, "Z");
}

/// Two accounts: work files Ada in "Work" (writable) and Bob in "Family" (read-only), home files
/// Carol in its one book.
fn two_accounts(surfaces: &Arc<Mutex<Vec<Surface>>>) -> crate::App<fake::MailOnly> {
    app(
        vec![
            account(
                "work",
                vec![
                    Box::new(
                        FakeContacts::new(
                            "work-book",
                            vec![card(
                                "c-ada",
                                "work-book",
                                "Ada Lovelace",
                                "ada@example.test",
                            )],
                        )
                        .listing(&[("work-book", "Work"), ("family", "Family")])
                        .writable(),
                    ),
                    Box::new(FakeContacts::new(
                        "family",
                        vec![card("c-bob", "family", "Bob Builder", "bob@example.test")],
                    )),
                ],
            ),
            account(
                "home",
                vec![Box::new(
                    FakeContacts::new(
                        "home-book",
                        vec![card(
                            "c-carol",
                            "home-book",
                            "Carol Danvers",
                            "carol@example.test",
                        )],
                    )
                    .writable(),
                )],
            ),
        ],
        surfaces,
    )
}

#[tokio::test]
async fn the_pane_lists_each_accounts_books_under_its_address() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = two_accounts(&surfaces);
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;

    let groups = app.contacts().address_books;
    let accounts: Vec<_> = groups.iter().map(|group| group.address.as_str()).collect();
    assert_eq!(accounts, ["me@work.local", "me@home.local"]);
    let work: Vec<_> = groups[0]
        .books
        .iter()
        .map(|row| (row.name.as_str(), row.can_write))
        .collect();
    assert_eq!(work, [("Family", false), ("Work", true)]);
    assert!(groups.iter().all(|group| group.expanded));
    assert!(
        groups
            .iter()
            .flat_map(|group| &group.books)
            .all(|row| !row.selected)
    );
    assert_eq!(
        names(&app),
        ["Ada Lovelace", "Bob Builder", "Carol Danvers"]
    );
}

#[tokio::test]
async fn choosing_a_book_narrows_the_list_and_a_search_narrows_within_it() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = two_accounts(&surfaces);
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;

    select(&app, Some(book("work", "family"))).await;
    assert_eq!(names(&app), ["Bob Builder"]);
    let selected: Vec<_> = app
        .contacts()
        .address_books
        .iter()
        .flat_map(|group| group.books.clone())
        .filter(|row| row.selected)
        .map(|row| row.name)
        .collect();
    assert_eq!(selected, ["Family"]);

    app.dispatch(crate::Intent::Contacts(ContactsIntent::SearchContacts {
        query: "ada".into(),
    }))
    .await;
    assert_eq!(names(&app), Vec::<String>::new());
    // The pane does not lose a book because nobody in it matches the search.
    assert_eq!(app.contacts().address_books[0].books.len(), 2);

    app.dispatch(crate::Intent::Contacts(ContactsIntent::SearchContacts {
        query: "bob".into(),
    }))
    .await;
    assert_eq!(names(&app), ["Bob Builder"]);

    app.dispatch(crate::Intent::Contacts(ContactsIntent::SearchContacts {
        query: String::new(),
    }))
    .await;
    select(&app, None).await;
    assert_eq!(
        names(&app),
        ["Ada Lovelace", "Bob Builder", "Carol Danvers"]
    );
}

#[tokio::test]
async fn a_chosen_book_the_pane_no_longer_lists_falls_back_to_every_contact() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = two_accounts(&surfaces);
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;

    select(&app, Some(book("gone", "family"))).await;

    assert_eq!(
        names(&app),
        ["Ada Lovelace", "Bob Builder", "Carol Danvers"]
    );
    assert!(app.contacts_view().selected().is_none());
}

#[tokio::test]
async fn shutting_a_group_redraws_it_shut_and_is_remembered() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = two_accounts(&surfaces);
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    surfaces.lock().unwrap().clear();

    app.set_address_book_group_expanded("work", false);
    let groups = app.contacts().address_books;
    assert!(!groups[0].expanded);
    assert!(groups[1].expanded);
    assert_eq!(*surfaces.lock().unwrap(), [Surface::Contacts]);

    // Saying it again changes nothing and signals nothing.
    app.set_address_book_group_expanded("work", false);
    assert_eq!(surfaces.lock().unwrap().len(), 1);

    // A rebuild keeps it shut.
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    assert!(!app.contacts().address_books[0].expanded);
}

#[tokio::test]
async fn a_new_contact_files_into_the_chosen_book_when_it_can_be_written() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = two_accounts(&surfaces);
    app.dispatch(crate::Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let preselected = |targets: Vec<crate::ContactTarget>| -> Vec<String> {
        targets
            .into_iter()
            .filter(|target| target.is_default)
            .map(|target| target.address_book)
            .collect()
    };
    assert_eq!(
        preselected(app.contact_targets().await),
        Vec::<String>::new()
    );

    select(&app, Some(book("home", "home-book"))).await;
    assert_eq!(preselected(app.contact_targets().await), ["home-book"]);

    // A book that cannot be written leaves the choice where it was.
    select(&app, Some(book("work", "family"))).await;
    assert_eq!(
        preselected(app.contact_targets().await),
        Vec::<String>::new()
    );
}
