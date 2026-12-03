//! Deleting a contact, end to end over the real in-memory engine.
//!
//! A delete is the one contacts write a person cannot take back, so the claims here are the ones
//! a plausible implementation gets wrong in silence: **it removes the card it names and no
//! other**, a person filed in two accounts keeps the card that was not named, and a delete that
//! did not happen never reads as one that did.

use engine_provider::ProviderError;

use super::*;
use crate::{ContactWriteStatus, ContactsIntent, Intent};

fn ada(id: &str, book: &str) -> engine_api::ContactCard {
    card(id, book, "Ada Lovelace", "ada@example.test")
}

fn delete(person: &str, account: &str, card: &str) -> Intent {
    Intent::Contacts(ContactsIntent::DeleteContact {
        person: person.to_owned(),
        account: account.to_owned(),
        card: card.to_owned(),
    })
}

/// Ada filed in a personal and a work account, each writable and recording what it is asked.
fn merged_ada(
    surfaces: &Arc<Mutex<Vec<Surface>>>,
    personal: &WriteLog,
    work: &WriteLog,
) -> crate::App<fake::MailOnly> {
    app(
        vec![
            account(
                "personal",
                vec![Box::new(
                    FakeContacts::new("personal-book", vec![ada("c-personal", "personal-book")])
                        .writable()
                        .recording(personal),
                )],
            ),
            account(
                "work",
                vec![Box::new(
                    FakeContacts::new("work-book", vec![ada("c-work", "work-book")])
                        .writable()
                        .recording(work),
                )],
            ),
        ],
        surfaces,
    )
}

/// The load-bearing one. A person merged from two accounts has two cards; deleting the work one
/// must leave the personal one, and the person, in place.
#[tokio::test]
async fn a_delete_removes_the_card_it_names_and_no_other() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let personal = WriteLog::default();
    let work = WriteLog::default();
    let app = merged_ada(&surfaces, &personal, &work);
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);
    assert_eq!(row.account_count, 2, "the two cards did not merge");

    app.dispatch(delete(&row.id, "work", "c-work")).await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::Deleted);
    assert!(
        personal.entries().is_empty(),
        "the personal card was written to: {:?}",
        personal.entries()
    );
    assert_eq!(
        work.entries(),
        [ContactWriteRecord::Deleted(
            engine_api::ContactId::try_from("c-work").unwrap()
        )]
    );
    let rows = app.contacts().rows;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].account_count, 1, "the work card is still counted");
    let detail = app
        .contact_detail(&row.id)
        .await
        .expect("the person, held by the personal card");
    assert_eq!(
        detail
            .editable_cards
            .iter()
            .map(|card| card.account.as_str())
            .collect::<Vec<_>>(),
        ["personal"]
    );
}

/// The last card gone is the person gone: the row leaves the list and the detail a client still
/// holds resolves to nothing, which is how it knows to close.
#[tokio::test]
async fn deleting_a_persons_only_card_removes_the_person() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "personal",
            vec![Box::new(
                FakeContacts::new("personal-book", vec![ada("c-personal", "personal-book")])
                    .writable(),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);
    surfaces.lock().unwrap().clear();

    app.dispatch(delete(&row.id, "personal", "c-personal"))
        .await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::Deleted);
    assert_eq!(app.contacts().rows, []);
    assert!(app.contact_detail(&row.id).await.is_none());
    let signalled = surfaces.lock().unwrap().clone();
    assert!(
        signalled.contains(&Surface::Contacts) && signalled.contains(&Surface::ContactsStatus),
        "{signalled:?}"
    );
}

/// A read-only card is no card to delete: nothing is sent, and the person is told nothing was
/// deleted.
#[tokio::test]
async fn a_card_nothing_can_write_is_not_deleted() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let writes = WriteLog::default();
    let mut directory = ada("c-dir", "directory");
    directory.is_writable = false;
    let app = app(
        vec![account(
            "work",
            vec![Box::new(
                FakeContacts::new("directory", vec![directory]).recording(&writes),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);

    app.dispatch(delete(&row.id, "work", "c-dir")).await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::NotDeleted);
    assert!(writes.entries().is_empty(), "{:?}", writes.entries());
    assert_eq!(app.contacts().rows.len(), 1);
}

/// A card named under another person's id is not deleted: the card is looked up among the
/// person's own sources, so a caller cannot reach a card belonging to somebody else.
#[tokio::test]
async fn a_card_is_found_only_among_its_own_persons_cards() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let writes = WriteLog::default();
    let grace = card(
        "c-grace",
        "personal-book",
        "Grace Hopper",
        "grace@example.test",
    );
    let app = app(
        vec![account(
            "personal",
            vec![Box::new(
                FakeContacts::new(
                    "personal-book",
                    vec![ada("c-personal", "personal-book"), grace],
                )
                .writable()
                .recording(&writes),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let rows = app.contacts().rows;
    let ada_row = rows
        .iter()
        .find(|row| row.display_name == "Ada Lovelace")
        .expect("Ada's row");

    app.dispatch(delete(&ada_row.id, "personal", "c-grace"))
        .await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::NotDeleted);
    assert!(writes.entries().is_empty(), "{:?}", writes.entries());
    assert_eq!(app.contacts().rows.len(), 2);
}

/// A server that answered and refused the delete kept the card.
#[tokio::test]
async fn a_delete_the_server_refused_deleted_nothing() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "personal",
            vec![Box::new(
                FakeContacts::new("personal-book", vec![ada("c-personal", "personal-book")])
                    .writable()
                    .failing_writes(|| ProviderError::permanent("403 Forbidden")),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);

    app.dispatch(delete(&row.id, "personal", "c-personal"))
        .await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::NotDeleted);
    assert_eq!(app.contacts().rows.len(), 1, "the card left the list");
}

/// A delete whose answer was lost may have landed, so it is neither reported as done nor as
/// refused, and the core does not send it again.
#[tokio::test]
async fn a_delete_whose_answer_was_lost_is_unconfirmed() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "personal",
            vec![Box::new(
                FakeContacts::new("personal-book", vec![ada("c-personal", "personal-book")])
                    .writable()
                    .failing_writes(|| {
                        ProviderError::needs_confirmation("the connection closed after the request")
                    }),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);

    app.dispatch(delete(&row.id, "personal", "c-personal"))
        .await;

    assert_eq!(
        app.contact_write_status(),
        ContactWriteStatus::DeleteUnconfirmed
    );
}

/// A card whose address book stopped connecting has nothing to carry a delete, so none is sent.
#[tokio::test]
async fn a_card_whose_address_book_no_longer_connects_is_not_deleted() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let writes = WriteLog::default();
    let app = app(
        vec![account(
            "personal",
            vec![Box::new(
                FakeContacts::new("personal-book", vec![ada("c-personal", "personal-book")])
                    .writable()
                    .recording(&writes),
            )],
        )],
        &surfaces,
    );
    app.dispatch(Intent::Contacts(ContactsIntent::RefreshContacts))
        .await;
    let row = app.contacts().rows.remove(0);
    app.add_account_deferred(account("personal", Vec::new()))
        .await;

    app.dispatch(delete(&row.id, "personal", "c-personal"))
        .await;

    assert_eq!(app.contact_write_status(), ContactWriteStatus::NotDeleted);
    assert!(writes.entries().is_empty(), "{:?}", writes.entries());
}
