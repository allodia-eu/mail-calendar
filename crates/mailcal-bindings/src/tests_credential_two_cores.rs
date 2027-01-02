//! Two cores of one process over one store: a background pass still under way when the app opens.
//! What either stores must hold the newest sign-in and the newest settings, whichever of them
//! learned of each. Every server is a local port, and the only one that answers renews tokens.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::Duration,
};

use mailcal_account::{AccountConfig, GraphTokenSource};

use super::{imap::rotating_imap_account, rotating_token_endpoint};
use crate::{
    AccountCapability, AccountCredentialStore, DeviceInfo, LogLevel, Logger, MailcalApp,
    MailcalError, Observer,
    account_registry::{Offer, Registered},
    credential_store::held_store::HeldStore,
    tests::{ChannelObserver, NullLogger, temp_data_dir, wait_until},
};

type Boot = fn(
    Box<dyn Observer>,
    Box<dyn Logger>,
    LogLevel,
    Vec<String>,
    String,
    String,
    DeviceInfo,
    Box<dyn AccountCredentialStore>,
) -> Result<Arc<MailcalApp>, MailcalError>;

/// A device: where the app keeps its data, and what its secure store was given.
struct Device {
    dir: PathBuf,
    store: Arc<HeldStore>,
}

impl Device {
    fn new(name: &str) -> Self {
        Self {
            dir: temp_data_dir(name),
            store: HeldStore::new(),
        }
    }

    /// The app, opened over an account read from the store as `config`.
    fn app(&self, config: &str) -> Arc<MailcalApp> {
        self.boot(MailcalApp::new_accounts, vec![config.to_owned()])
    }

    /// A background worker over the same, which connects before this returns.
    fn worker(&self, config: &str) -> Arc<MailcalApp> {
        self.boot(MailcalApp::new_background_worker, vec![config.to_owned()])
    }

    fn boot(&self, boot: Boot, configs: Vec<String>) -> Arc<MailcalApp> {
        let (tx, _rx) = mpsc::channel();
        boot(
            Box::new(ChannelObserver { tx }),
            Box::new(NullLogger),
            LogLevel::Info,
            configs,
            self.dir.to_string_lossy().into_owned(),
            "Etc/UTC".to_owned(),
            crate::analytics::test_device(),
            Box::new(self.store.handle()),
        )
        .expect("the core boots")
    }

    fn stored(&self, id: &str) -> AccountConfig {
        mailcal_account::load_str(&self.store.stored(id).expect("stored")).expect("a valid config")
    }

    fn stored_token(&self, id: &str) -> String {
        let grant = self.stored(id).oauth.expect("a grant");
        grant.refresh_token.expose().to_owned()
    }
}

/// `config` with `token` as its refresh token.
fn with_token(config: &str, token: &str) -> String {
    let mut config = mailcal_account::load_str(config).expect("a valid config");
    let grant = config.oauth.as_mut().expect("a grant");
    grant.refresh_token = mailcal_account::Secret::new(token.to_owned());
    config.to_toml().expect("a config that serialises")
}

/// Registers `config` over the account there is, as a replacement does before it connects.
fn replacing(core: &MailcalApp, config: &str) -> Registered {
    let sink = crate::token_sink::token_sink(&core.credential_store);
    let origin = None;
    let prepared =
        crate::boot::prepare_stored_account(config, &sink, origin).expect("a well-formed config");
    core.registry
        .pre_register(prepared.account.id.as_str().to_owned(), prepared.opened)
}

/// An account with a calendar, whose provider at `endpoint` renews its token at every refresh.
fn account(who: &str, endpoint: String) -> (String, String) {
    let (config, id) = rotating_imap_account(who, endpoint);
    let mut config = mailcal_account::load_str(&config).expect("a valid config");
    config.caldav = Some(mailcal_account::CalDavAccount {
        base_url: "http://127.0.0.1:1/dav".to_owned(),
        username: "alice".to_owned(),
        password: None,
    });
    let config = config.to_toml().expect("a config that serialises");
    (config, id.as_str().to_owned())
}

/// Drops `core` and waits until what it held of its accounts is gone with it.
fn gone(core: Arc<MailcalApp>) {
    let accounts = Arc::downgrade(core.registry.accounts());
    drop(core);
    let gone = wait_until(Duration::from_secs(10), || accounts.strong_count() == 0);
    assert!(gone, "a core that was dropped still holds its accounts");
}

/// Drops `core` and waits until it uses its accounts no more; `open` still does.
fn gone_beside(open: &MailcalApp, core: Arc<MailcalApp>) {
    let registry = Arc::downgrade(&core.registry);
    drop(core);
    assert!(wait_until(Duration::from_secs(10), || registry
        .strong_count()
        == 0));
    assert!(Arc::strong_count(open.registry.accounts()) > 0);
}

fn zoom_grant(token: &str) -> mailcal_account::ZoomConfig {
    mailcal_account::ZoomConfig {
        email: "alice@example.com".to_owned(),
        client_id: "zoom-client".to_owned(),
        redirect_uri: "http://127.0.0.1/zoom".to_owned(),
        refresh_token: mailcal_account::Secret::new(token.to_owned()),
        sign_in_ended: false,
    }
}

/// A Zoom account's token source stores what it is given through the core that built it.
#[test]
fn a_core_with_a_zoom_account_lets_go_of_the_stored_accounts() {
    let (config, _) = account("two-cores-zoom", "http://127.0.0.1:1/token".to_owned());
    let device = Device::new("two-cores-zoom");
    let zoom = zoom_grant("z0")
        .to_toml()
        .expect("a config that serialises");
    let core = device.boot(MailcalApp::new_accounts, vec![config, zoom]);
    assert_eq!(core.registry.accounts().zoom().len(), 1);

    gone(core);
}

fn switch_calendar_off(core: &MailcalApp, id: &str) {
    core.set_account_capability(id.to_owned(), AccountCapability::Calendar, false)
        .expect("switched off");
}

fn uses_calendar(config: &AccountConfig) -> bool {
    config
        .capabilities()
        .contains(mailcal_account::Capability::Calendar)
}

fn tokens(core: &MailcalApp, id: &str) -> Arc<GraphTokenSource> {
    let (_, _, tokens) = core.registry.imap(id).expect("a registered mailbox");
    tokens.expect("an account signed in through its provider")
}

/// Has `core` refresh the account's sign-in, as it does once an access token has run out.
fn refresh(core: &MailcalApp, id: &str) {
    refresh_with(core, &tokens(core, id));
}

/// The same through a source taken from the core earlier.
fn refresh_with(core: &MailcalApp, tokens: &Arc<GraphTokenSource>) {
    let tokens = Arc::clone(tokens);
    tokens.seed_access_token("expired".to_owned(), time::OffsetDateTime::UNIX_EPOCH);
    core.runtime
        .block_on(|| async move { tokens.access_token().await })
        .expect("refreshed");
}

#[test]
fn a_setting_changed_in_the_app_keeps_the_token_the_worker_was_given() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config, id) = account("two-cores-token", endpoint);
    let device = Device::new("two-cores-token");
    let _worker = device.worker(&config);
    assert_eq!(device.stored_token(&id), "rotated-1");

    // Its accounts were read before the worker's token was stored.
    let app = device.app(&config);
    switch_calendar_off(&app, &id);

    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(device.stored_token(&id), "rotated-1");
    assert!(!uses_calendar(&device.stored(&id)));
}

#[test]
fn a_token_the_worker_is_given_keeps_the_setting_changed_in_the_app() {
    // Any refresh token is renewed.
    let (endpoint, _) = rotating_token_endpoint("");
    let (config, id) = account("two-cores-setting", endpoint);
    let device = Device::new("two-cores-setting");
    let worker = device.worker(&config);
    let app = device.app(&config);
    switch_calendar_off(&app, &id);

    refresh(&worker, &id);

    assert_eq!(device.stored_token(&id), "rotated-2");
    assert!(!uses_calendar(&device.stored(&id)));
}

#[test]
fn an_account_removed_in_the_app_is_not_brought_back_by_the_worker() {
    let (endpoint, _) = rotating_token_endpoint("");
    let (config, id) = account("two-cores-removed", endpoint);
    let device = Device::new("two-cores-removed");
    let worker = device.worker(&config);
    let app = device.app(&config);
    let tokens = tokens(&worker, &id);
    app.remove_account(id.clone()).expect("removed");

    refresh_with(&worker, &tokens);

    assert_eq!(device.store.stored(&id), None);
}

#[test]
fn a_token_of_the_sign_in_before_in_the_worker_does_not_replace_the_new_sign_in() {
    let (endpoint, _) = rotating_token_endpoint("");
    let (config, id) = account("two-cores-replaced", endpoint);
    let device = Device::new("two-cores-replaced");
    let worker = device.worker(&config);
    let app = device.app(&config);
    let before = tokens(&worker, &id);
    let registered = replacing(&app, &with_token(&config, "new"));
    app.keep_registered(&registered).expect("kept");

    refresh_with(&worker, &before);

    assert_eq!(device.stored_token(&id), "new");
}

#[test]
fn a_replacement_given_up_in_the_app_keeps_the_token_the_worker_was_given_meanwhile() {
    let (endpoint, _) = rotating_token_endpoint("");
    let (config, id) = account("two-cores-given-up", endpoint);
    let device = Device::new("two-cores-given-up");
    let worker = device.worker(&config);
    let app = device.app(&config);
    let registered = replacing(&app, &with_token(&config, "new"));
    refresh(&worker, &id);
    assert_eq!(device.stored_token(&id), "rotated-2");

    drop(registered);

    assert_eq!(device.stored_token(&id), "rotated-2");
}

/// A sign-in that failed is nobody's: a core opened after it goes on with the one there was.
#[test]
fn a_core_opened_after_a_failed_replacement_shares_the_sign_in_there_was() {
    let (endpoint, refreshes) = rotating_token_endpoint("");
    let (config, id) = account("two-cores-failed", endpoint);
    let device = Device::new("two-cores-failed");
    let app = device.app(&config);
    refresh(&app, &id);
    let registered = replacing(&app, &with_token(&config, "new"));
    drop(registered);
    let before = refreshes.load(Ordering::SeqCst);

    let _worker = device.worker(&config);

    assert_eq!(refreshes.load(Ordering::SeqCst), before);
}

/// The app's accounts were read before the worker stored its own token and setting, and the
/// worker is gone before the app opens.
#[test]
fn a_core_opened_after_the_other_is_gone_takes_what_that_one_stored() {
    let (endpoint, _) = rotating_token_endpoint("original-refresh");
    let (config, id) = account("two-cores-gone", endpoint);
    let device = Device::new("two-cores-gone");
    let worker = device.worker(&config);
    switch_calendar_off(&worker, &id);
    gone(worker);

    let app = device.app(&config);
    app.store_account(&id).expect("stored");

    assert_eq!(device.stored_token(&id), "rotated-1");
    assert!(!uses_calendar(&device.stored(&id)));
}

/// What the store was given by somebody else is newer than anything remembered here.
#[test]
fn a_core_opened_on_an_account_nobody_here_stored_takes_it_as_it_is() {
    let (endpoint, _) = rotating_token_endpoint("original-refresh");
    let (config, id) = account("two-cores-foreign", endpoint);
    let device = Device::new("two-cores-foreign");
    gone(device.worker(&config));

    let app = device.app(&with_token(&config, "elsewhere"));
    app.store_account(&id).expect("stored");

    assert_eq!(device.stored_token(&id), "elsewhere");
}

/// The host may hand the same document in again, with nothing stored in between; what this process
/// still had to store is older than it.
#[test]
fn a_document_somebody_else_stored_stays_the_newest() {
    let (config, id) = account(
        "two-cores-foreign-twice",
        "http://127.0.0.1:1/token".to_owned(),
    );
    let config = with_token(&config, "t0");
    let device = Device::new("two-cores-foreign-twice");
    let core = device.app(&config);
    renewed_and_refused(&device, core, &id);
    let theirs = with_token(&config, "elsewhere");

    let core = device.app(&theirs);
    let owed = core
        .registry
        .accounts()
        .documents()
        .every_refused(Offer::Everything);
    assert_eq!(owed, Vec::<String>::new());
    gone(core);
    let core = device.app(&theirs);
    core.store_account(&id).expect("stored");

    assert_eq!(device.stored_token(&id), "elsewhere");
}

/// A core still open goes on from what it has, whatever else was stored.
#[test]
fn a_document_somebody_else_stored_is_not_taken_beside_an_open_core() {
    let (config, id) = account(
        "two-cores-foreign-open",
        "http://127.0.0.1:1/token".to_owned(),
    );
    let device = Device::new("two-cores-foreign-open");
    let app = device.app(&with_token(&config, "t0"));
    app.store_account(&id).expect("stored");

    gone_beside(&app, device.worker(&with_token(&config, "elsewhere")));
    gone(app);
    let app = device.app(&with_token(&config, "elsewhere"));
    app.store_account(&id).expect("stored");

    assert_eq!(device.stored_token(&id), "t0");
}

/// The same for a grant that is no mail account.
#[test]
fn a_zoom_grant_somebody_else_stored_stays_the_newest() {
    let device = Device::new("two-cores-foreign-zoom");
    let zoom = |token: &str| {
        zoom_grant(token)
            .to_toml()
            .expect("a config that serialises")
    };
    let id = zoom_grant("z0").account_id().expect("an id");
    let core = device.app(&zoom("z0"));
    let documents = |core: &MailcalApp| {
        let documents = core.registry.accounts().documents();
        documents.supersede(id.as_str(), &zoom("z1"));
        documents.refuse(id.as_str(), false);
    };
    core.credential_store.clock.stop();
    documents(&core);
    gone(core);

    let theirs = zoom("elsewhere");
    gone(device.app(&theirs));
    let core = device.app(&theirs);

    let zoom = core.registry.accounts().zoom();
    let token = &zoom
        .get(id.as_str())
        .expect("connected")
        .config
        .refresh_token;
    assert_eq!(token.expose(), "elsewhere");
}

/// The app read its accounts before the worker erased one.
#[test]
fn a_core_opened_after_the_other_erased_an_account_does_not_bring_it_back() {
    let (endpoint, _) = rotating_token_endpoint("original-refresh");
    let (config, id) = account("two-cores-erased", endpoint);
    let device = Device::new("two-cores-erased");
    let worker = device.worker(&config);
    worker.remove_account_here(&id).expect("removed");
    gone(worker);

    let app = device.app(&config);

    assert!(!app.registry.contains(&id));
}

#[test]
fn a_core_that_is_dropped_takes_nothing_from_the_one_still_open() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config, id) = account("two-cores-survivor", endpoint);
    let device = Device::new("two-cores-survivor");
    let worker = device.worker(&config);
    let app = device.app(&config);
    switch_calendar_off(&app, &id);
    drop(worker);

    // A third core, over the accounts as they were read before either stored anything.
    let third = device.worker(&config);
    third.store_account(&id).expect("stored");

    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(device.stored_token(&id), "rotated-1");
    assert!(!uses_calendar(&device.stored(&id)));
}

#[test]
fn two_data_directories_in_one_process_stay_apart() {
    let (endpoint, _) = rotating_token_endpoint("");
    let (config, id) = account("two-directories", endpoint);
    let (one, other) = (Device::new("directory-one"), Device::new("directory-other"));
    let first = one.app(&with_token(&config, "first"));
    let second = other.app(&with_token(&config, "second"));
    switch_calendar_off(&first, &id);
    second.store_account(&id).expect("stored");

    assert!(uses_calendar(&other.stored(&id)));
    assert!(!Arc::ptr_eq(&tokens(&first, &id), &tokens(&second, &id)));
    first.remove_account(id.clone()).expect("removed");
    assert!(second.registry.contains(&id));
}

/// Renews the sign-in of `id` while the store refuses it, and goes on refusing until the core that
/// did is released.
fn renewed_and_refused(device: &Device, core: Arc<MailcalApp>, id: &str) {
    let account = engine_api::AccountId::try_from(id).unwrap();
    let sign_in = core.registry.sign_in_holding(id, "t0");
    let sink = crate::token_sink::token_sink(&core.credential_store);
    device.store.refuse_next(usize::MAX);
    core.runtime
        .block_on(|| async { sink.refresh_token_rotated(&account, sign_in, "t1").await });
    drop(sink);
    let released = Arc::downgrade(&core.registry);
    drop(core);
    assert!(wait_until(Duration::from_secs(10), || {
        released.strong_count() == 0
    }));
    assert!(device.store.stored(id).is_none());
    device.store.refuse_next(0);
}

fn stores_the_renewed_token(device: &Device, id: &str) -> bool {
    wait_until(Duration::from_secs(10), || {
        device.store.stored(id).is_some() && device.stored_token(id) == "t1"
    })
}

#[test]
fn a_token_refused_to_a_core_that_is_gone_is_stored_by_the_one_still_open() {
    let (config, id) = account("refused-other", "http://127.0.0.1:1/token".to_owned());
    let config = with_token(&config, "t0");
    let device = Device::new("two-cores-refused");
    let _app = device.app(&config);
    let worker = device.worker(&config);

    renewed_and_refused(&device, worker, &id);

    assert!(stores_the_renewed_token(&device, &id));
}

#[test]
fn a_token_refused_to_the_last_core_is_stored_by_the_next() {
    let (config, id) = account("refused-next", "http://127.0.0.1:1/token".to_owned());
    let config = with_token(&config, "t0");
    let device = Device::new("two-cores-refused-next");
    let core = device.app(&config);
    renewed_and_refused(&device, core, &id);

    let _next = device.app(&config);

    assert!(stores_the_renewed_token(&device, &id));
}

#[path = "tests_credential_renewals.rs"]
mod renewals;
