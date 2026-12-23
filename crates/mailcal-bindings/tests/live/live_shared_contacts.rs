//! Gated live check of shared stores holding address books against the harness, where alice may
//! write the `support` group's book and read the one dave shares with her
//! (`docker/stalwart/seed.sh`), over JMAP and over CardDAV: the server lists both with their
//! address books, choosing one lists its books under an account of its own with their rights, a
//! card in the group's book is created and deleted there, and switching alice's contacts, or the
//! store, off takes its books out again (`docs/shared-mailboxes.md`, `docs/contacts.md`).
//!
//! Skips unless `STALWART_HTTP_ADDR` is set. By hand:
//! ```sh
//! scripts/dev/harness.sh up
//! STALWART_HTTP_ADDR=127.0.0.1:28080 \
//!   cargo test -p mailcal-bindings --test live -- live_shared_contacts:: --nocapture --test-threads=1
//! ```

use std::sync::Arc;

use mailcal_bindings::{
    AccountCapability, AccountPageIntent, AddressBookGroup, ContactEdit, ContactWriteStatus,
    Intent, JmapSetup, MailcalApp, SharedStoreHolds, SharedUse,
};

use crate::{
    live_oauth::{RecordingStore, app},
    live_shared_calendars::{entry, eventually, offered},
};

const SUPPORT: &str = "support@test.local";
const DAVE: &str = "dave@test.local";
/// The address book dave shares with alice, read-only, and the one card in it.
const DAVE_BOOK: &str = "Dave Shared Contacts";
const DAVE_CARD: &str = "joris@example.org";
/// The card in the group's book.
const SUPPORT_CARD: &str = "lena@example.org";

/// The address-book group of the store whose address is `address`.
fn books_of(app: &MailcalApp, address: &str) -> Option<AddressBookGroup> {
    app.contact_list()
        .address_books
        .into_iter()
        .find(|group| group.address == address)
}

/// The person filed at `email`, with the accounts holding a card for them.
fn person(app: &MailcalApp, email: &str) -> Option<String> {
    app.contact_list()
        .rows
        .into_iter()
        .find(|row| row.primary_email == email)
        .map(|row| row.id)
}

/// Chooses dave's store and the group's for `parent`, reads their books, writes a card into the
/// group's and deletes it again, then switches alice's contacts off and the stores with them.
/// `holds` is what each store is offered as holding over `protocol`, which also names the card:
/// the tests here run at once as alice, and each waits for its own.
fn the_shared_address_books_are_listed_chosen_written_and_dropped(
    app: &Arc<MailcalApp>,
    store: &RecordingStore,
    parent: &str,
    protocol: &str,
    holds: SharedStoreHolds,
) {
    let stores = offered(app, parent);
    let (dave, support) = (entry(&stores, DAVE), entry(&stores, SUPPORT));
    assert!(dave.holds.contains(SharedUse::Contacts), "{dave:?}");
    assert!(support.holds.contains(SharedUse::Contacts), "{support:?}");
    // Bob shares no address book.
    assert!(
        stores
            .iter()
            .filter(|store| store.address.as_deref() == Some("bob@test.local"))
            .all(|bob| !bob.holds.contains(SharedUse::Contacts)),
        "{stores:?}"
    );

    // Chosen from its switch on the account's page, which says what it holds.
    app.account_page_opened(parent.to_owned());
    let row = eventually("the page to draw dave's store", || {
        app.account_page(parent.to_owned())?
            .shared?
            .stores
            .into_iter()
            .find(|row| row.title == DAVE)
    });
    assert_eq!(row.holds, holds);
    app.dispatch(Intent::AccountPage {
        intent: AccountPageIntent::SetSharedStore {
            account: parent.to_owned(),
            handle: row.handle,
            on: true,
        },
    });
    app.set_shared_store(parent.to_owned(), support.clone(), true)
        .expect("choosing the group's store");

    // Each store's books are listed under it, with the rights its owner gave, and none of
    // alice's: a store opened as the credential's own would list her book under dave's name.
    let dave_books = eventually("dave's address book to sync", || {
        books_of(app, DAVE).filter(|group| !group.books.is_empty())
    });
    let names: Vec<_> = dave_books
        .books
        .iter()
        .map(|book| book.name.as_str())
        .collect();
    assert_eq!(names, [DAVE_BOOK]);
    assert!(!dave_books.books[0].can_write, "dave shares it read-only");
    assert_ne!(dave_books.account, parent, "an account of its own");
    let group = eventually("the group's address book to sync", || {
        books_of(app, SUPPORT).filter(|group| !group.books.is_empty())
    });
    assert!(
        group.books.iter().all(|book| book.can_write),
        "{:?}",
        group.account
    );
    let joris = eventually("dave's card to sync", || person(app, DAVE_CARD));
    let detail = app.contact_detail(joris).expect("joris is listed");
    assert!(
        detail.accounts.contains(&dave_books.account),
        "{:?}",
        detail.accounts
    );
    assert!(
        !detail
            .editable_cards
            .iter()
            .any(|card| card.account == dave_books.account),
        "a read-only book's card offers no edit"
    );
    eventually("the group's card to sync", || person(app, SUPPORT_CARD));

    // A card written into the group's book lands there, and is deleted from there.
    let email = format!("shared-book-{protocol}-{}@test.local", std::process::id());
    app.dispatch(Intent::CreateContact {
        account: Some(group.account.clone()),
        address_book: Some(group.books[0].id.clone()),
        edit: ContactEdit {
            given_name: "Shared".to_owned(),
            surname: "Book".to_owned(),
            organization: String::new(),
            title: String::new(),
            emails: vec![email.clone()],
            phones: Vec::new(),
        },
    });
    let created = eventually("the created card to be listed", || person(app, &email));
    assert_eq!(app.contact_write_status(), ContactWriteStatus::Saved);
    let card = app
        .contact_detail(created.clone())
        .expect("listed")
        .editable_cards
        .into_iter()
        .find(|card| card.account == group.account)
        .expect("filed in the group's book, which alice may write");
    app.dispatch(Intent::DeleteContact {
        person: created.clone(),
        account: card.account,
        card: card.card,
    });
    eventually("the deleted card to go", || {
        person(app, &email).is_none().then_some(())
    });
    assert_eq!(app.contact_write_status(), ContactWriteStatus::Deleted);
    assert!(
        app.contact_detail(created).is_none(),
        "its only card is gone"
    );
    let stored = store.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(stored.matches("[[shared_store]]").count(), 2, "{stored}");

    // Alice's own contacts open her shared books, so they go with them.
    app.set_account_capability(parent.to_owned(), AccountCapability::Contacts, false)
        .expect("switching alice's contacts off");
    assert!(books_of(app, DAVE).is_none_or(|group| group.books.is_empty()));
    assert!(books_of(app, SUPPORT).is_none_or(|group| group.books.is_empty()));
    for store in [entry(&offered(app, parent), DAVE), support] {
        app.set_shared_store(parent.to_owned(), store, false)
            .expect("switching a store off");
    }
    let stored = store.0.lock().unwrap().last().cloned().unwrap();
    assert!(!stored.contains("[[shared_store]]"), "{stored}");
}

#[test]
fn a_jmap_account_opens_the_address_books_shared_with_it() {
    let Ok(http) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping shared-contacts live test: STALWART_HTTP_ADDR unset");
        return;
    };
    let store = RecordingStore::default();
    let (_dir, app) = app("shared-contacts-jmap", store.clone());
    let config = mailcal_bindings::jmap_account_config_toml(JmapSetup {
        email: "alice@test.local".to_owned(),
        server_url: Some(format!("http://{http}")),
        password: "harness-alice-pw".to_owned(),
    })
    .expect("a JMAP config");
    let parent = app.add_account(config).expect("alice connects").id;
    // Dave's store holds his Board folder and his calendar besides the book.
    the_shared_address_books_are_listed_chosen_written_and_dropped(
        &app,
        &store,
        &parent,
        "jmap",
        SharedStoreHolds::MailCalendarAndContacts,
    );
}

#[test]
fn a_carddav_account_opens_the_address_books_shared_with_it() {
    let Ok(http) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping shared-contacts live test: STALWART_HTTP_ADDR unset");
        return;
    };
    let store = RecordingStore::default();
    let (_dir, app) = app("shared-contacts-carddav", store.clone());
    // Contacts found from the calendar's server, as most standards accounts have them.
    let config = format!(
        "[caldav]\nbase_url = \"http://{http}\"\nusername = \"alice@test.local\"\n\
         password = \"harness-alice-pw\"\n"
    );
    let parent = app.add_account(config).expect("alice connects").id;
    the_shared_address_books_are_listed_chosen_written_and_dropped(
        &app,
        &store,
        &parent,
        "carddav",
        SharedStoreHolds::CalendarAndContacts,
    );
}
