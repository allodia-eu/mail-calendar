//! Two cores of one process over one store: a background pass still under way when the app opens.
//! What either stores must hold the newest sign-in and the newest settings, whichever of them
//! learned of each. Every server is a local port, and the only one that answers renews tokens.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
};

use mailcal_account::{AccountConfig, GraphTokenSource};

use super::{imap::rotating_imap_account, rotating_token_endpoint};
use crate::{
    AccountCapability, AccountCredentialStore, DeviceInfo, LogLevel, Logger, MailcalApp,
    MailcalError, Observer,
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle, temp_data_dir,
    },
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
    store: Arc<RecordingCredentialStore>,
}

impl Device {
    fn new(name: &str) -> Self {
        Self {
            dir: temp_data_dir(name),
            store: Arc::default(),
        }
    }

    /// The app, opened over an account read from the store as `config`.
    fn app(&self, config: &str) -> Arc<MailcalApp> {
        self.boot(MailcalApp::new_accounts, config)
    }

    /// A background worker over the same, which connects before this returns.
    fn worker(&self, config: &str) -> Arc<MailcalApp> {
        self.boot(MailcalApp::new_background_worker, config)
    }

    fn boot(&self, boot: Boot, config: &str) -> Arc<MailcalApp> {
        let (tx, _rx) = mpsc::channel();
        boot(
            Box::new(ChannelObserver { tx }),
            Box::new(NullLogger),
            LogLevel::Info,
            vec![config.to_owned()],
            self.dir.to_string_lossy().into_owned(),
            "Etc/UTC".to_owned(),
            crate::analytics::test_device(),
            Box::new(RecordingStoreHandle(Arc::clone(&self.store))),
        )
        .expect("the core boots")
    }

    fn stored(&self, id: &str) -> AccountConfig {
        mailcal_account::load_str(&self.store.last(id)).expect("a valid config")
    }

    fn stored_token(&self, id: &str) -> String {
        let grant = self.stored(id).oauth.expect("a grant");
        grant.refresh_token.expose().to_owned()
    }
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
    let tokens = tokens(core, id);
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
