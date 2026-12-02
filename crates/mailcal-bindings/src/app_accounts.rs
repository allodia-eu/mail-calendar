//! The [`MailcalApp`] constructors and account-lifecycle FFI methods: building demo /
//! showcase / real-account apps, and adding and removing accounts. Split out of `lib.rs` to keep
//! each file under the 500-line limit; the object itself is defined in `lib.rs`, and UniFFI
//! collects these exported methods crate-wide. The two browser sign-in completions live in the
//! siblings `app_accounts_microsoft.rs` and `app_accounts_google.rs`; each came out of this file
//! for the same reason, and each is one self-contained provider flow.

use std::sync::Arc;

use engine_api::AccountId;

use crate::{
    AccountCredentialStore, AccountRow, DeviceInfo, LogLevel, Logger, MailcalApp, MailcalError,
    Observer, ShowcaseLocale, background, boot, connection_log,
};

#[uniffi::export]
impl MailcalApp {
    /// Builds an in-memory demo app: an ephemeral engine seeded by a
    /// demo provider's sample mail, notifying `observer` on changes. `device_timezone`
    /// is the host's current OS zone (an IANA id); the demo does not persist it.
    ///
    /// `logger` is the host's logging sink (every layer's diagnostics route to it) and
    /// `log_level` its initial ceiling; see [`MailcalApp::new_accounts`].
    #[uniffi::constructor]
    pub fn new_demo(
        observer: Box<dyn Observer>,
        logger: Box<dyn Logger>,
        log_level: LogLevel,
        device_timezone: String,
    ) -> Arc<Self> {
        boot::build_demo(observer, logger, log_level, device_timezone)
    }

    /// Builds an in-memory **showcase** app for taking store/marketing screenshots: two
    /// fictional accounts (a full mailbox with folders, a threaded conversation, an
    /// attachment, and a calendar; plus a lighter second account, so the unified inbox and
    /// switcher look real) seeded entirely from bundled sample content: no real account, no
    /// network, so no personal mail can leak into a screenshot. A host opts into this with the
    /// `MAILCAL_SHOWCASE` launch flag (an env var on macOS/iOS/Windows, an intent extra on
    /// Android); it is never used in a shipped build.
    ///
    /// `locale` picks the language of that sample content; its mail, folder names, and
    /// calendar: so the host can seed it to match the UI language it renders and take a
    /// coherent screenshot per store listing.
    ///
    /// Distinct from [`MailcalApp::new_demo`], the tiny fixture the CI verify gates assert on;
    /// enriching that would break them, so the screenshot dataset lives on its own. `logger`,
    /// `log_level`, and `device_timezone` are as in [`MailcalApp::new_accounts`], nothing is
    /// persisted.
    ///
    /// `device_class` is the class the host reports in [`crate::DeviceInfo`]; it picks the shape
    /// the calendar opens in, as on a real boot, so a phone's screenshot shows the phone's
    /// calendar.
    #[uniffi::constructor]
    pub fn new_showcase(
        observer: Box<dyn Observer>,
        logger: Box<dyn Logger>,
        log_level: LogLevel,
        device_timezone: String,
        locale: ShowcaseLocale,
        device_class: crate::DeviceClass,
    ) -> Arc<Self> {
        boot::build_showcase(
            observer,
            logger,
            log_level,
            device_timezone,
            locale,
            device_class.into(),
        )
    }

    /// Builds an in-memory **showcase** app with **no account**, for photographing the screen a
    /// person sees before they have added a mailbox: the same offline, unpersisted engine
    /// [`MailcalApp::new_showcase`] opens, seeded with nothing.
    ///
    /// It exists because that screen is defined by the absence of accounts. The Allodia offer above
    /// the address field is put once, and never again to somebody who already has an account, so
    /// the seeded two-account dataset cannot reach it and a host that drew it anyway would be
    /// showing a state the product never does.
    ///
    /// `locale` seeds nothing on this screen, and is taken anyway so the boot records which
    /// language the host asked for: that record is what a capture script matches before it takes
    /// the picture, and this screen is photographed per language like every other. Never used in a
    /// shipped build, as [`MailcalApp::new_showcase`] is not.
    #[uniffi::constructor]
    pub fn new_showcase_first_run(
        observer: Box<dyn Observer>,
        logger: Box<dyn Logger>,
        log_level: LogLevel,
        device_timezone: String,
        locale: ShowcaseLocale,
    ) -> Arc<Self> {
        boot::build_showcase_first_run(observer, logger, log_level, device_timezone, locale)
    }

    /// Builds a real account-backed app from the host's stored account `configs` (each a
    /// TOML blob of endpoints + credentials, read from the OS secure store; Keychain /
    /// Android Keystore: not a plaintext file): opens one on-disk engine shared
    /// by every account, connects each account's IMAP folders over a certificate-verifying
    /// TLS connector, and notifies `observer` on changes. Each connect blocks on the
    /// internal runtime, so this returns only once every account has been attempted. An
    /// empty `configs` brings up an account-less app (first run, before the user adds one);
    /// the host then calls [`MailcalApp::add_account`].
    ///
    /// One account that fails to connect (a stale password, a server blip) does **not**
    /// block the others: the app comes up with whatever connected, and the host reads what
    /// went wrong from the notices: the stored accounts skipped at launch, and a configured
    /// calendar that did not connect while mail did (`docs/notices.md`). (Adding an account
    /// interactively *does* surface its mail error, see [`MailcalApp::add_account`].)
    ///
    /// Each account's id is derived from its login username **and host** (both lowercased,
    /// see [`mailcal_account::AccountConfig::account_id`]), so the same mailbox keeps a
    /// stable identity in the shared engine store across launches while the same username
    /// on different servers stays distinct.
    ///
    /// `data_dir` is the host's writable app-data directory: the on-disk engine store
    /// (`mailcal.sqlite`) and the display-zone preference (`preferences.toml`) are
    /// created under it. The host owns this path; macOS passes its application-support
    /// location, Android passes its `filesDir`; because there is no portable `$HOME`.
    ///
    /// `device_timezone` is the host's current OS zone (an IANA id): on first boot it is
    /// adopted and persisted as the display zone; on a later launch in a different zone
    /// the stored zone stays active and the device zone is offered as a pending change.
    ///
    /// `credential_store` is the host's OS-secure-store writer, and it is a **parameter rather
    /// than a setter** because this constructor starts dialing before it returns: its last
    /// statement kicks off the background connect, and on a production device the first OAuth
    /// refresh began 6 ms later; with the host still blocked here, unable to install anything.
    /// Two clients installed their store from a UI-thread post, so whether a rotation arriving
    /// half a second later was saved or lost came down to whether the main thread got a turn
    /// first. See [`crate::credential_store`].
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError`] only for failures that prevent *any* account from working:
    /// the runtime cannot start or the engine cannot open. A single account's
    /// load/connect failure is non-fatal (recorded, not returned).
    #[allow(clippy::too_many_arguments)]
    #[uniffi::constructor]
    pub fn new_accounts(
        observer: Box<dyn Observer>,
        logger: Box<dyn Logger>,
        log_level: LogLevel,
        configs: Vec<String>,
        data_dir: String,
        device_timezone: String,
        device_info: DeviceInfo,
        credential_store: Box<dyn AccountCredentialStore>,
    ) -> Result<Arc<Self>, MailcalError> {
        boot::build_accounts(
            boot::HostPorts {
                observer,
                logger,
                credential_store: Arc::from(credential_store),
            },
            log_level,
            configs,
            data_dir,
            boot::HostDevice {
                timezone: device_timezone,
                info: device_info,
            },
            boot::BootMode {
                // The interactive app runs the live IMAP IDLE watches / poll timers.
                start_live_sync: true,
            },
        )
    }

    /// Connects an additional account from its stored `config_toml` at runtime and joins it to
    /// the unified inbox, then drives its (possibly large) first sync in the **background** so
    /// the setup modal dismisses at once instead of blocking on the download: the same
    /// deferred shape the Microsoft path uses. The connect itself stays synchronous so a bad
    /// password / unreachable server is surfaced on the form. The host stores the config in its
    /// secure store and calls this after the user completes the account-setup form. Returns the
    /// new account's [`AccountRow`] (id + email) so the host can key the stored config and
    /// update its switcher.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError`] if the config cannot be loaded or its IMAP connection/login
    /// fails. A calendar-connect failure is non-fatal: it is the calendar's outage notice rather
    /// than an error.
    pub fn add_account(&self, config_toml: String) -> Result<AccountRow, MailcalError> {
        // Parse, derive the id, build the account's ONE token source, and REGISTER it; all before
        // a socket is opened, and through exactly the code both boot modes use. The kind is
        // detected by parsing rather than passed in, so there is no `is_jmap` flag left to
        // get wrong.
        let sink = crate::token_sink::token_sink(&self.registry, &self.credential_store);
        // The id is the mailbox, not the credential, so an account already set up as it is the
        // same mailbox twice: refused before the fresh token source below replaces the token state
        // this process holds for it, and before registering would replace its credential and
        // providers.
        let stored = boot::StoredConfig::parse(&config_toml)?;
        let derived = stored.derived_account_id();
        if let Some(existing) = self.registry.already_set_up(stored.id(), derived.as_ref()) {
            return Err(refuse_already_set_up(existing));
        }
        // A credential the host has only now handed us replaces anything this process remembers
        // about the account; re-adding one that was removed must not inherit its dead state.
        let prepared = stored.prepare(&sink, mailcal_account::CredentialOrigin::FreshSignIn)?;
        let account_id = prepared.account.id.clone();
        let row = AccountRow {
            id: account_id.as_str().to_owned(),
            email: prepared.account.identity.email.clone(),
            // Nobody has set a name for an account that did not exist a moment ago;
            // the setup step that asks for one dispatches `SetAccountSenderName`.
            name: String::new(),
            // A just-added account opens showing its folders: the persisted default, and the
            // only sensible one for a mailbox the user has this second asked for.
            expanded: true,
        };
        let protocol = prepared.connected.protocol();
        let family = prepared.connected.dialled();
        let account_type = prepared.connected.account_type();
        let stores_a_password = prepared.connected.stores_a_password();
        // The setup funnel: which protocol was attempted, and did it connect. Paired with
        // `setup_completed` / `setup_failed` below, this answers "how many people never get an
        // account connected, and on which protocol": the churn that happens before first use.
        // No-ops unless the user has consented.
        self.app
            .track(mailcal_app::Event::SetupStarted { protocol });
        // The narration this path had none of, while `complete_microsoft_login` next door has
        // carried seven lines for as long as it has existed. An IMAP/JMAP add appeared in a support
        // log only as raw `connect[…]` steps: so an add that *hung* (a wrong host, a firewall, a
        // server that never answers) produced a log in which nothing had happened, and there was no
        // line to say an add had even been attempted, let alone over which protocol. The address
        // and the host stay out of it, as everywhere else.
        let started = std::time::Instant::now();
        log::info!("add-account: connecting a new {family} account");

        // Registered before the dial. The ordering is the whole point: the dial refreshes, the
        // refresh can rotate, and a rotation with no entry to land in is a credential the
        // next launch will not have.
        let registered = self
            .registry
            .pre_register_new(&account_id, derived.as_ref(), prepared.connected)
            .map_err(refuse_already_set_up)?;
        let Some(dial) = self.registry.dial(&row.id) else {
            registered.rollback(&self.registry);
            return Err(MailcalError::Config(
                "the account could not be registered before connecting".to_owned(),
            ));
        };
        let zone = self.device_zone.clone();
        let outcome = match self.runtime.block_on(|| dial.run(&account_id, zone)) {
            Ok(outcome) => outcome,
            Err(err) => {
                // Put the registry back as it was: remove the entry this added.
                registered.rollback(&self.registry);
                // Counted, not classified: the error's *string* is what carries the host and the
                // username, and it is not ours to send. See `mailcal_app::Event::SetupFailed`.
                self.app.track(mailcal_app::Event::SetupFailed { protocol });
                // Logged, though: an add that fails and says nothing is the case a support log most
                // needs to explain. It says the account was not added and stops there; it used to
                // add "and nothing was stored", which is not always true: if the sign-in's very
                // first refresh rotated the token before the mail host refused, the sink has
                // already written that grant to the store, and losing it would be
                // worse than keeping it.
                log::warn!(
                    "add-account: the {family} connect failed after {}ms ({err}): the account was \
                     not added",
                    started.elapsed().as_millis(),
                );
                return Err(MailcalError::from(err));
            }
        };
        let account = outcome.account;
        // Write the credential. For anything with a grant the bytes come from the **registry**, not
        // from `config_toml`: a rotation during the dial has already advanced the registered
        // config, and the caller's string still carries the token it replaced. A password IMAP
        // account has no grant, so its stored config is exactly what the host passed in.
        let persisted = if stores_a_password {
            self.persist_credential(&row.id, config_toml)
        } else {
            self.persist_registered_grant(&row.id)
        };
        if let Err(err) = persisted {
            registered.rollback(&self.registry);
            return Err(self.abandon_unstorable_account(&row.id, protocol, &err));
        }
        // Nothing is re-inserted here: the registered entry already carries the live token source,
        // including any rotation the dial reported into it.
        registered.commit();
        // Only once committed: an account that was not added keeps no principal for the next
        // one set up under its id.
        self.registry
            .learn_dav_starts(account_id.as_str(), &outcome.learned);
        self.registry
            .note_dav_dialled(account_id.as_str(), std::time::Instant::now());
        self.app
            .note_use_problems(&account.id, outcome.use_problems);
        // Connected *and* stored: this account will still be here at the next launch, which is
        // what the setup funnel is counting.
        self.app
            .track(mailcal_app::Event::SetupCompleted { protocol });
        self.refresh_analytics_accounts();
        connection_log::log_account_connection_info("new-account", account_type, &account);
        // Register the connected account WITHOUT syncing (`add_new_account_deferred`) so it appears
        // in the switcher and the setup modal can dismiss at once, with the product default
        // three-month depth recorded before the first sync starts.
        let sync_id = account.id.clone();
        let app = Arc::clone(&self.app);
        self.runtime
            .block_on(|| async move { app.add_new_account_deferred(account).await });
        // The first sync runs with the download bar **visible**; adding an account is an explicit
        // download the user is waiting on, so it shows progress immediately. The account's push
        // watches / poll timer start inside it, once its folders are known.
        let app_sync = Arc::clone(&self.app);
        let background = Arc::clone(&self.background);
        self.runtime.spawn(async move {
            background::sync_added_account(&app_sync, &background, &sync_id).await;
        });
        // The person's other devices hear of it now, not at the next launch.
        self.request_allodia_pass();
        // Closes the narration the way the Microsoft path does: connected, stored, registered,
        // and how long the whole transaction took: so the next line in the log being a sync is
        // an expected continuation rather than the first evidence that anything worked.
        log::info!(
            "add-account: [{}] {family} account connected, stored and registered in {}ms; first \
             sync running in the background",
            mailcal_account::account_log_handle(&row.id),
            started.elapsed().as_millis(),
        );
        Ok(row)
    }
}

impl MailcalApp {
    /// Removes the account `id`: stops its background sync, drops it from the reconnection
    /// registry, clears every link the other accounts hold to it (storing each one it changed;
    /// [`AccountEntry::linked_from`](crate::AccountEntry::linked_from) names them beforehand),
    /// removes it from the runtime (switcher, selection) so its mail leaves the list,
    /// and **erases its credential** from the host's OS secure store so it does not return at the
    /// next launch. The observer fires as the snapshot rebuilds. The space the account held is
    /// reclaimed after this returns, not before. A no-op for an unknown id.
    ///
    /// A calendar and contacts account a Nextcloud sign-in made also has its app password
    /// withdrawn at the server, so the device leaves the person's Nextcloud with the account. That
    /// is best effort and never waited for.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] if the host's store refused to erase the credential.
    /// The account is gone from the runtime regardless (that half cannot fail) so this is
    /// reported rather than rolled back: what survives is a stored credential with no account,
    /// which comes back as an account at the next launch with nothing to explain it, so it is
    /// said; the removal itself has happened.
    ///
    /// Not exported: a client removes an account through `AccountPageIntent::Remove`, which runs
    /// this off its thread and says a failed erase as the accounts notice.
    pub fn remove_account(&self, id: String) -> Result<(), MailcalError> {
        // Read first: the password it is withdrawn with leaves with the account.
        let issued = self.registry.nextcloud_credentials(&id);
        let removed = self.remove_account_here(&id);
        if let Some((root, credentials)) = issued {
            self.revoke_later(root, credentials, "a removed account");
        }
        removed
    }

    /// What [`remove_account`](MailcalApp::remove_account) does on this device, and nothing at
    /// any server: also what a remote wipe does, whose password the server has already withdrawn.
    pub(crate) fn remove_account_here(&self, id: &str) -> Result<(), MailcalError> {
        // First, and before the config it was derived from goes: the person's other devices have
        // to learn this account went, or it comes back to them as an offer. Best effort; a
        // removal the person has already made is not undone by a service that did not answer.
        #[cfg(feature = "allodia-license")]
        self.forget_allodia_record(id);
        // Its shared stores go with it: they are opened by its sign-in.
        for child in self.registry.shared_children(id) {
            self.drop_shared_store(&child.id);
        }
        self.registry.remove(id);
        self.account_work.forget(id);
        self.clear_links_to(id);
        self.refresh_analytics_accounts();
        // Drop it from the reconnect queue too, so a pending retry doesn't try to re-dial an
        // account the user just removed (the in-flight-plan case is caught by the registry
        // re-check in `reconnect_all`).
        self.disconnected
            .lock()
            .expect("disconnected mutex poisoned")
            .remove(id);
        // Abort the account's push watches / poll timer (apply with no row stops it).
        self.background.apply(id, None);
        let account_id = AccountId::try_from(id).ok();
        if let Some(account_id) = account_id.clone() {
            let app = Arc::clone(&self.app);
            self.runtime
                .block_on(|| async move { app.remove_account(&account_id).await });
            // Removal dropped the account from the MCP exposure list; re-apply so a *running*
            // server stops serving it immediately rather than at the next restart: the config it
            // holds is a snapshot, so nothing else would tell it.
            self.refresh_mcp();
        }
        // By the core rather than the host: the stored credential. Erasing it before the runtime
        // removal would leave a live account with no way back if the process died in between;
        // doing it here means the only bad outcome left is a stored credential with no account,
        // which the next launch shows as an account that will not connect; visible, and
        // reported below rather than silent.
        let erased = self.delete_stored_credential(id).inspect_err(|err| {
            log::error!(
                "credentials: [{}] the account was removed from the app, but its stored \
                 credential could NOT be erased ({err}); it will come back as an account at the \
                 next launch",
                mailcal_account::account_log_handle(id),
            );
        });
        // Last and not awaited: compacting the store rewrites all of it, seconds on a large one.
        if account_id.is_some() {
            let app = Arc::clone(&self.app);
            self.runtime
                .spawn(async move { app.reclaim_removed_account_space().await });
        }
        erased
    }
}

/// The refusal of an add whose mailbox `existing` already is, logged without its address.
fn refuse_already_set_up(existing: String) -> MailcalError {
    log::info!(
        "add-account: refused; [{}] is already set up",
        mailcal_account::account_log_handle(&existing),
    );
    MailcalError::AlreadySetUp {
        account_id: existing,
    }
}

#[cfg(test)]
#[path = "app_accounts_duplicate_tests.rs"]
mod duplicate_tests;
