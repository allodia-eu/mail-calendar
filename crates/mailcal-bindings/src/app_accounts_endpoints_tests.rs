//! Editing an account's servers. Every server is a local port nothing listens on, so an edit that
//! reaches its dial is refused there; what these pin is that a refused edit changes nothing.

use std::sync::{Arc, mpsc};

use crate::{
    LogLevel, MailcalApp, MailcalError,
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle, temp_data_dir,
    },
};

const ALICE: &str = r#"
[imap]
addr = "127.0.0.1:1"
server_name = "localhost"
username = "alice@example.org"
password = "pw"

[caldav]
base_url = "http://127.0.0.1:1/dav"
username = "alice@example.org"
password = "pw"
"#;

const BOB: &str = r#"
[imap]
addr = "127.0.0.1:1"
server_name = "localhost"
username = "bob@example.org"
password = "pw"
"#;

const ALICE_ID: &str = "alice@example.org@localhost";

fn app(name: &str, store: &Arc<RecordingCredentialStore>) -> Arc<MailcalApp> {
    app_with(name, store, &[ALICE, BOB])
}

fn app_with(
    name: &str,
    store: &Arc<RecordingCredentialStore>,
    configs: &[&str],
) -> Arc<MailcalApp> {
    let (tx, _rx) = mpsc::channel();
    MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        configs.iter().map(|config| (*config).to_owned()).collect(),
        temp_data_dir(name).to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::clone(store))),
    )
    .expect("the app boots")
}

fn endpoints(app: &MailcalApp) -> crate::AccountEndpoints {
    app.registry
        .endpoints(&app.accounts_snapshot().accounts[0].id)
        .expect("a password account's servers are editable")
}

#[test]
fn settings_reads_the_servers_back_without_the_password() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-read", &store);
    let read = endpoints(&app);
    assert_eq!(read.imap_host.as_deref(), Some("127.0.0.1:1"));
    assert_eq!(read.caldav_url.as_deref(), Some("http://127.0.0.1:1/dav"));
    assert_eq!(read.username, "alice@example.org");
    assert!(read.password.is_none());
}

#[test]
fn the_page_offers_an_address_book_server_while_the_calendar_serves_the_contacts() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-contacts-field", &store);
    let servers = app
        .account_page(ALICE_ID.to_owned())
        .expect("listed")
        .servers
        .expect("a password account's servers are on its page");
    assert!(
        servers.contacts_fall_back_to_calendar,
        "the field says the calendar server serves the contacts while it is empty"
    );
    let form = servers.form;
    assert_eq!(form.carddav_url.as_deref(), Some(""), "drawn, and empty");
    assert_eq!(
        endpoints(&app).carddav_url,
        None,
        "what is stored, which looking the servers up again compares, names no server"
    );
    assert_eq!(app.account_endpoints_gap(ALICE_ID.to_owned(), form), None);
}

#[test]
fn servers_that_do_not_connect_leave_the_account_as_it_was() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-unreachable", &store);
    let mut edit = endpoints(&app);
    edit.imap_host = Some("127.0.0.1:2".to_owned());
    edit.password = Some("new".to_owned());

    let refused = app.update_account_endpoints(ALICE_ID.to_owned(), edit);

    assert!(refused.is_err(), "nothing listens there");
    assert_eq!(
        endpoints(&app).imap_host.as_deref(),
        Some("127.0.0.1:1"),
        "the old servers are still the account's"
    );
    let stored = store.last(ALICE_ID);
    assert!(stored.contains("127.0.0.1:1") && !stored.contains("127.0.0.1:2"));
}

#[test]
fn an_edit_that_would_duplicate_an_account_or_strand_a_use_is_refused() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-refused", &store);

    let mut bob = endpoints(&app);
    bob.username = "bob@example.org".to_owned();
    assert!(matches!(
        app.update_account_endpoints(ALICE_ID.to_owned(), bob),
        Err(MailcalError::AlreadySetUp { account_id }) if account_id == "bob@example.org@localhost"
    ));

    let mut no_calendar = endpoints(&app);
    no_calendar.caldav_url = None;
    assert!(matches!(
        app.update_account_endpoints(ALICE_ID.to_owned(), no_calendar),
        Err(MailcalError::Config(_))
    ));
    assert!(store.persisted.lock().unwrap().is_empty());
}

/// An account edited onto new servers keeps the id it had, so another account's edit onto the
/// same servers is caught by what its servers derive, not by its id.
#[test]
fn an_edit_onto_servers_an_edited_account_already_uses_is_refused() {
    let moved_alice = format!("id = \"alice@example.org@old.example\"\n{ALICE}");
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app_with("endpoints-moved", &store, &[&moved_alice, BOB]);
    let bob = app
        .accounts_snapshot()
        .accounts
        .into_iter()
        .find(|entry| entry.id == "bob@example.org@localhost")
        .expect("listed");
    let mut onto_alice = app.registry.endpoints(&bob.id).expect("editable");
    onto_alice.username = "alice@example.org".to_owned();

    assert!(matches!(
        app.update_account_endpoints(bob.id, onto_alice),
        Err(MailcalError::AlreadySetUp { account_id }) if account_id == "alice@example.org@old.example"
    ));
}

#[test]
fn the_page_says_what_an_edit_leaves_out_and_a_save_through_it_says_why_it_failed() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-page", &store);
    let page = app.account_page(ALICE_ID.to_owned()).expect("listed");
    let servers = page
        .servers
        .expect("a password account's servers are on its page");
    assert!(servers.save.enabled && !servers.save.running);

    let mut no_calendar = servers.form.clone();
    no_calendar.caldav_url = Some(" ".to_owned());
    assert_eq!(
        app.account_endpoints_gap(ALICE_ID.to_owned(), no_calendar),
        Some(crate::AccountEndpointsGap::CalDav),
        "said before Save is pressed, by the rule the save refuses with"
    );
    assert_eq!(
        app.account_endpoints_gap(ALICE_ID.to_owned(), servers.form.clone()),
        None
    );

    let mut elsewhere = servers.form;
    elsewhere.imap_host = Some("127.0.0.1:2".to_owned());
    elsewhere.password = Some("typed".to_owned());
    app.dispatch(crate::Intent::AccountPage {
        intent: crate::AccountPageIntent::SaveServers {
            account: ALICE_ID.to_owned(),
            endpoints: elsewhere,
        },
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.account_work.of(ALICE_ID).0.busy {
        assert!(std::time::Instant::now() < deadline, "the save never ended");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let page = app.account_page(ALICE_ID.to_owned()).expect("listed");
    assert!(matches!(
        page.notice.map(|raised| raised.notice),
        Some(crate::AccountChangeNotice::ServersFailed { .. })
    ));
    assert_eq!(
        endpoints(&app).imap_host.as_deref(),
        Some("127.0.0.1:1"),
        "the old servers are still the account's"
    );
    let form = page.servers.expect("still editable").form;
    assert_eq!(
        (form.imap_host.as_deref(), form.password.as_deref()),
        (Some("127.0.0.1:2"), Some("typed")),
        "the form is drawn as it was typed, so one field is corrected rather than all retyped"
    );
}

#[test]
fn a_mailbox_s_page_offers_the_calendar_and_address_book_servers_it_has_none_of() {
    let store = Arc::new(RecordingCredentialStore::default());
    let app = app("endpoints-new-servers", &store);
    let bob = "bob@example.org@localhost";
    let page = app.account_page(bob.to_owned()).expect("listed");
    let calendar = page
        .uses
        .iter()
        .find(|use_| use_.capability == crate::AccountCapability::Calendar)
        .expect("a mailbox can be used for its calendar");
    assert_eq!(
        calendar.blocked,
        Some(crate::AccountUseBlock::NeedsServer),
        "the switch says a server is needed, and the form below takes it"
    );
    let servers = page
        .servers
        .expect("a password account's servers are on its page");
    assert!(!servers.contacts_fall_back_to_calendar);
    let form = servers.form;
    assert_eq!(
        (form.caldav_url.as_deref(), form.carddav_url.as_deref()),
        (Some(""), Some("")),
        "drawn, and empty"
    );
    assert_eq!(
        app.account_endpoints_gap(bob.to_owned(), form.clone()),
        None
    );

    let mut typed = form;
    typed.caldav_url = Some("http://127.0.0.1:1/dav".to_owned());
    assert!(
        app.update_account_endpoints(bob.to_owned(), typed).is_err(),
        "nothing listens there"
    );
    assert!(!store.last(bob).contains("caldav"));
    assert_eq!(app.registry.endpoints(bob).unwrap().caldav_url, None);
}
