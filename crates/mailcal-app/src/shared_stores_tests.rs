//! Asking an account's providers for the stores its sign-in opens, over fakes that answer
//! as each kind of server does.

use engine_api::{SearchDomain, SharedAccountId, StoreDomains};

use super::*;

fn store(handle: &str, domains: StoreDomains) -> SharedAccount {
    SharedAccount::new(SharedAccountId::try_from(handle).unwrap(), handle, domains)
}

fn both() -> StoreDomains {
    StoreDomains::of(SearchDomain::Mail).with(SearchDomain::Calendar)
}

#[test]
fn one_handle_reported_for_mail_and_for_calendars_is_one_store_holding_both() {
    let mut offered = Vec::new();
    merge(&mut offered, store("group", both()), SharedUse::Mail);
    merge(&mut offered, store("group", both()), SharedUse::Calendar);
    assert_eq!(offered.len(), 1);
    assert_eq!(
        SharedUses::held_by(&offered[0]),
        SharedUses::of(SharedUse::Mail).with(SharedUse::Calendar)
    );
}

#[test]
fn a_store_holds_only_what_the_provider_asked_for_it_found() {
    let mut offered = Vec::new();
    // A JMAP mailbox provider lists a colleague's calendar too; it is no mailbox.
    let colleague = store("colleague", StoreDomains::of(SearchDomain::Calendar));
    merge(&mut offered, colleague.clone(), SharedUse::Mail);
    assert_eq!(offered, []);
    merge(&mut offered, colleague, SharedUse::Calendar);
    assert_eq!(
        SharedUses::held_by(&offered[0]),
        SharedUses::of(SharedUse::Calendar)
    );
    // A group asked of the mailbox alone holds mail, whatever else it holds.
    merge(&mut offered, store("group", both()), SharedUse::Mail);
    assert_eq!(
        SharedUses::held_by(&offered[1]),
        SharedUses::of(SharedUse::Mail)
    );
}

#[test]
fn handles_from_different_servers_stay_different_stores() {
    // An IMAP account's mail server and calendar server name stores their own way.
    let mut offered = Vec::new();
    let folders = store(
        "Shared Folders/support",
        StoreDomains::of(SearchDomain::Mail),
    );
    let principal = store(
        "https://dav.example.org/principals/support/",
        StoreDomains::of(SearchDomain::Calendar),
    );
    merge(&mut offered, folders, SharedUse::Mail);
    merge(&mut offered, principal, SharedUse::Calendar);
    assert_eq!(offered.len(), 2);
}

/// A server that opens the stores in `domain`, as `shares` says: listing them as a JMAP or
/// CalDAV server does, or answering an address as Graph's mailbox and calendar halves do.
/// It answers with `refusal` in place of the store when given.
#[derive(Debug)]
struct Prober {
    domain: SearchDomain,
    shares: SharedAccounts,
    refusal: Option<engine_api::FailureClass>,
}

impl Prober {
    fn answer(&self, handle: &str) -> engine_provider::ProviderResult<SharedAccount> {
        match self.refusal {
            Some(class) => Err(engine_provider::ProviderError::new(class, "refused")),
            None => Ok(store(handle, StoreDomains::of(self.domain))),
        }
    }
}

#[async_trait::async_trait]
impl engine_provider::Provider for Prober {
    fn connection_info(&self) -> engine_provider::ConnectionInfo {
        engine_provider::ConnectionInfo::new(
            engine_provider::Capabilities::none()
                .with_mail()
                .with_calendars()
                .with_shared_accounts(self.shares),
        )
    }

    async fn list_shared_accounts(&self) -> engine_provider::ProviderResult<Vec<SharedAccount>> {
        self.answer("support").map(|store| vec![store])
    }

    async fn resolve_shared_account(
        &self,
        address: &str,
    ) -> engine_provider::ProviderResult<SharedAccount> {
        self.answer(address)
    }
}

impl engine_api::MailboxWrites for Prober {}
impl engine_provider::CalendarSync for Prober {}
impl engine_provider::CalendarWrites for Prober {}

struct Silent;

impl crate::AppObserver for Silent {
    fn surface_changed(&self, _surface: crate::Surface) {}
}

fn account_id() -> AccountId {
    AccountId::try_from("alice@example.org@graph.microsoft.com").unwrap()
}

fn app(shares: SharedAccounts, calendar: Option<engine_api::FailureClass>) -> App<Prober> {
    app_with_books(shares, calendar, Vec::new())
}

fn app_with_books(
    shares: SharedAccounts,
    calendar: Option<engine_api::FailureClass>,
    contact_providers: Vec<Box<dyn engine_api::ContactsProvider>>,
) -> App<Prober> {
    let mail = Prober {
        domain: SearchDomain::Mail,
        shares,
        refusal: None,
    };
    let calendar = Prober {
        domain: SearchDomain::Calendar,
        shares,
        refusal: calendar,
    };
    App::new(
        engine_api::Engine::open_in_memory().unwrap(),
        vec![crate::Account {
            id: account_id(),
            providers: vec![mail].into(),
            calendar_provider: Some(calendar),
            meetings: None,
            contact_providers,
            identity: engine_api::EmailAddress::new("alice@example.org"),
            dialled: true,
            uses_mail: true,
        }],
        crate::TimeZoneInit {
            device_zone: engine_api::TimeZoneId::utc(),
            prefs_path: None,
        },
        None,
        std::sync::Arc::new(Silent),
        crate::Telemetry::off(),
    )
}

#[tokio::test]
async fn a_calendar_probe_refused_leaves_the_mailbox_another_provider_found() {
    // A grant from before shared calendars: the calendar half is refused the scope.
    let both = SharedUses::of(SharedUse::Mail).with(SharedUse::Calendar);
    let lookup = app(
        SharedAccounts::ByAddress,
        Some(engine_api::FailureClass::Authentication),
    )
    .resolve_shared_store(&account_id(), both, "support@example.org")
    .await
    .expect("the mailbox was found");
    let SharedStoreLookup::Found(found) = lookup else {
        panic!("the mailbox was found: {lookup:?}");
    };
    assert_eq!(SharedUses::held_by(&found), SharedUses::of(SharedUse::Mail));
}

#[tokio::test]
async fn a_refusal_is_said_when_nothing_else_found_the_store() {
    let calendar = SharedUses::of(SharedUse::Calendar);
    assert!(
        app(
            SharedAccounts::ByAddress,
            Some(engine_api::FailureClass::Authentication)
        )
        .resolve_shared_store(&account_id(), calendar, "support@example.org")
        .await
        .is_err()
    );
    assert_eq!(
        app(
            SharedAccounts::ByAddress,
            Some(engine_api::FailureClass::Permanent)
        )
        .resolve_shared_store(&account_id(), calendar, "support@example.org")
        .await
        .unwrap(),
        SharedStoreLookup::NotOpenable
    );
}

#[tokio::test]
async fn a_listing_refused_leaves_what_another_server_listed() {
    // An IMAP mailbox lists its shared folders; the CalDAV server beside it did not answer.
    let both = SharedUses::of(SharedUse::Mail).with(SharedUse::Calendar);
    let offer = app(
        SharedAccounts::Enumerable,
        Some(engine_api::FailureClass::Retryable),
    )
    .shared_store_offer(&account_id(), both)
    .await
    .expect("the mailbox listed its stores");
    let SharedStoreOffer::Listed { stores, unanswered } = offer else {
        panic!("the mailbox listed its stores: {offer:?}");
    };
    assert_eq!(stores.len(), 1);
    assert_eq!(
        SharedUses::held_by(&stores[0]),
        SharedUses::of(SharedUse::Mail)
    );
    assert_eq!(unanswered, SharedUses::of(SharedUse::Calendar));
    // With nothing else listed, the refusal is the answer.
    assert!(
        app(
            SharedAccounts::Enumerable,
            Some(engine_api::FailureClass::Retryable)
        )
        .shared_store_offer(&account_id(), SharedUses::of(SharedUse::Calendar))
        .await
        .is_err()
    );
}

impl engine_provider::ContactsProvider for Prober {}

/// An account whose calendar and address book are both on a DAV server that lists the stores
/// it opens: CalDAV and CardDAV each report the principal they found, under one handle.
fn dav_app(contacts: Option<engine_api::FailureClass>) -> App<Prober> {
    let book = Prober {
        domain: SearchDomain::Contacts,
        shares: SharedAccounts::Enumerable,
        refusal: contacts,
    };
    app_with_books(SharedAccounts::Enumerable, None, vec![Box::new(book)])
}

#[tokio::test]
async fn an_address_book_is_asked_of_the_contacts_provider_and_joins_the_store_it_is_in() {
    let every = SharedUse::ALL.into_iter().collect::<SharedUses>();
    let app = dav_app(None);
    assert_eq!(app.live_shared_uses(&account_id(), every), every);
    let offer = app
        .shared_store_offer(&account_id(), every)
        .await
        .expect("listed");
    let SharedStoreOffer::Listed { stores, unanswered } = offer else {
        panic!("listed: {offer:?}");
    };
    assert_eq!(stores.len(), 1, "one principal, one store");
    assert_eq!(SharedUses::held_by(&stores[0]), every);
    assert!(unanswered.is_empty());
}

#[tokio::test]
async fn an_address_book_that_did_not_answer_is_marked_unanswered() {
    let contacts = SharedUses::of(SharedUse::Contacts);
    let offer = dav_app(Some(engine_api::FailureClass::Retryable))
        .shared_store_offer(&account_id(), contacts.with(SharedUse::Calendar))
        .await
        .expect("the calendar listed its stores");
    let SharedStoreOffer::Listed { stores, unanswered } = offer else {
        panic!("listed: {offer:?}");
    };
    assert_eq!(
        SharedUses::held_by(&stores[0]),
        SharedUses::of(SharedUse::Calendar)
    );
    assert_eq!(unanswered, contacts);
}

#[tokio::test]
async fn an_account_without_an_address_book_has_no_contacts_to_ask() {
    let contacts = SharedUses::of(SharedUse::Contacts);
    let app = app(SharedAccounts::Enumerable, None);
    assert!(app.live_shared_uses(&account_id(), contacts).is_empty());
    assert_eq!(
        app.shared_store_offer(&account_id(), contacts)
            .await
            .unwrap(),
        SharedStoreOffer::NotConnected
    );
}
