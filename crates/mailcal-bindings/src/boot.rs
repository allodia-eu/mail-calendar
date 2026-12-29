//! App construction + account connection, split out of `lib.rs` to keep it under the
//! 500-line limit. The thin `#[uniffi::constructor]` wrappers on [`MailcalApp`] live in
//! `lib.rs` (so the generated FFI surface stays there) and delegate to the builders here;
//! no FFI macros live in this module.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use engine_api::{AccountId, Engine};
use mailcal_account::preferences_path;
use mailcal_app::{App, TimeZoneInit};

use crate::{
    BoxedAccount, DeviceInfo, LogLevel, Logger, MailcalApp, MailcalError, Observer,
    account_registry::{AccountRegistry, StoredAccounts},
    analytics,
    background::BackgroundManager,
    connection_log,
    connector::HostConnector,
    credential_store::{AccountCredentialStore, CredentialWrites},
    device_zone, logging,
    observer::{DebouncedObserver, ObserverBridge},
    runtime::build_runtime,
    store_files::STORE_FILE,
    token_sink::token_sink,
};

mod connect;
mod contacts;
mod inmemory;
mod outcome;
#[cfg(any(debug_assertions, feature = "dev-harness"))]
mod showcase_staging;
mod stored;

/// The host's device facts, grouped so the boot signature stays inside clippy's argument limit;
/// and because they belong together: both are "what the OS says about the machine we are on".
pub(crate) struct HostDevice {
    /// The device's current OS timezone (an IANA id).
    pub(crate) timezone: String,
    /// The raw device facts for analytics. The core coarsens them, nothing is sent without
    /// consent.
    pub(crate) info: DeviceInfo,
}

// Re-exported for the single-account `add_account` path (crate::MailcalApp) and its JMAP
// detection, plus the FFI-surface tests.
pub(crate) use connect::{connect_google_calendars, connect_jmap_calendars};
pub(crate) use contacts::{
    connect_caldav_contacts, connect_google_contacts, connect_graph_contacts, connect_jmap_contacts,
};
// The in-memory demo/showcase builders (no real account, no network) live in their own module.
pub(crate) use inmemory::{build_demo, build_showcase, build_showcase_first_run};
// Only `record_dial_outcome`'s own tests name the shape of a failure.
#[cfg(test)]
pub(crate) use outcome::DialFailure;
use outcome::dial_registered;
pub(crate) use outcome::{FailedDial, record_dial_outcome};
#[cfg(all(test, debug_assertions))]
pub(crate) use showcase_staging::{
    ask_for_reconsent, ask_the_questions, pause_for_a_server_change,
};
use stored::{Prepared, prepare_accounts};
pub(crate) use stored::{
    PreparedAccount, StoredConfig, connect_graph_calendars, placeholder, prepare_stored_account,
};

/// Builds a real account-backed app from the host's stored account `configs`: the body of
/// [`MailcalApp::new_accounts`]; see that method for the full contract.
///
/// # Errors
///
/// Returns [`MailcalError`] only for failures that prevent *any* account from working: the
/// runtime cannot start or the engine cannot open. A single account's connect failure is
/// non-fatal (recorded, not returned).
/// Which kind of boot this is: the one thing an interactive app and a headless background
/// worker decide differently: whether to run a live sync runtime (standing IMAP IDLE watches /
/// poll timers) or a single bounded pass and then quiesce.
pub(crate) struct BootMode {
    /// Whether to start the standing IMAP IDLE watches / poll timers.
    pub(crate) start_live_sync: bool,
}

/// The foreign objects the host supplies at construction, grouped because they are one thing
/// seen three ways: where the core announces a change, where its diagnostics go, and where a
/// credential it just updated must be durably written.
///
/// The store belongs here (beside the observer and the logger) rather than behind a setter,
/// because [`build_accounts`] starts dialing before it returns and a refresh can rotate a token
/// within milliseconds. See [`crate::credential_store`].
pub(crate) struct HostPorts {
    pub(crate) observer: Box<dyn Observer>,
    pub(crate) logger: Box<dyn Logger>,
    pub(crate) credential_store: Arc<dyn AccountCredentialStore>,
}

pub(crate) fn build_accounts(
    ports: HostPorts,
    log_level: LogLevel,
    mut configs: Vec<String>,
    data_dir: String,
    device: HostDevice,
    mode: BootMode,
) -> Result<Arc<MailcalApp>, MailcalError> {
    let BootMode { start_live_sync } = mode;
    let HostPorts {
        observer,
        logger,
        credential_store,
    } = ports;
    let HostDevice {
        timezone: device_timezone,
        info: device_info,
    } = device;
    let platform = Some(device_info.platform);
    // Resolve the device's display zone once: it seeds the app's active zone, is the `Prefer:
    // outlook.timezone` a Graph calendar provider reads with, and is carried on `MailcalApp` so a
    // later reconnect rebinds Graph calendars with the same zone.
    let device_tz = device_zone(device_timezone);
    // Install the host logger first, so every line below (connect timings, the engine
    // open) is captured from the start of boot.
    logging::install_logger(logger, log_level);
    let boot_start = Instant::now();
    let runtime = build_runtime().map_err(|err| MailcalError::Engine(err.to_string()))?;
    let base = PathBuf::from(&data_dir);
    let _ = std::fs::create_dir_all(&base);
    let prefs_path = preferences_path(&base);
    // Before anything reads the file, so every calendar it names is named as the engine lists it.
    if let Err(err) = mailcal_account::respell_stored_dav_ids(&prefs_path) {
        log::warn!(
            "boot: the calendar settings could not be moved to the new calendar ids ({err})"
        );
    }

    let stored = StoredAccounts::of(&base);
    crate::ai_host::bring_up_to_date(&mut configs, &stored);
    // One entry in the host's store is not a mail account: the Allodia grant. Take it out before
    // anything below tries to read it as a mailbox: a build with no Allodia sign-in does this too,
    // and simply drops what it takes, because the alternative is reporting an intact grant as a
    // corrupt account at every launch.
    // ⚠️ Taken either way, so the mail parsers never see it, but **kept only by a core that can use
    // it**: a second core holding the grant is a second refresh gate over one credential.
    let allodia = crate::allodia::take_stored(&mut configs).filter(|_| start_live_sync);
    // The own AI endpoint's key is another such entry, taken out on the same terms.
    let ai_key = crate::ai_host::take_stored(&mut configs);
    // And each Zoom account's grant (`docs/conferencing.md` rule 17).
    let zoom = crate::zoom::take_stored(&mut configs);

    let registry = AccountRegistry::over(stored);
    let in_use = registry.in_use();
    // Before any Gmail account is dialed, so a launch on an install the writing assistant has
    // reached builds every one with the keyword's names (`docs/ai.md` rule 25).
    if mailcal_account::load_preferences(&prefs_path)
        .ai
        .gmail_keyword_named
    {
        registry.gmail_keyword_naming().turn_on();
    }
    // Before any account is registered, so each one's learned DAV principals come with it.
    registry.keep_dav_starts_in(mailcal_account::DavStartsFile::in_dir(&base));
    // Before anything asks for a token: a refusal is counted as it is answered.
    registry.count_refusals_in(mailcal_app::GrantRefusals::stored_in(prefs_path.clone()));
    // The token sink every OAuth account's refresh shares, built over the host's store before
    // anything connects: so a rotation handed back by the very first refresh of this process
    // is persisted rather than dropped. Neither kind of boot has a later moment to install it:
    // the interactive one starts dialing inside this function, and a headless worker is gone
    // when its pass ends.
    let credential_store = CredentialWrites::new(credential_store, &registry);
    runtime.spawn(Arc::clone(&credential_store).keep_trying());
    let sink = token_sink(&credential_store);

    // Both modes prepare and **register** every stored account first, with no network at all: the
    // config parsed, the id derived, the account's one token source built, the entry written. That
    // is the ordering the token sink depends on (`crate::account_registry`), and it is now the same
    // ordering in both, because it is the same code.
    //
    // What differs is only *when the dial happens*, which is what `BootMode` is for. The
    // interactive app returns with provider-less placeholders and dials in the background, so it
    // can paint cached mail the instant it boots, that was the cure for the multi-second
    // "Connecting to your account…" wait, which used to sit on the critical path before first
    // paint. A headless worker dials here and now, because its one bounded
    // `run_background_sync` pass needs live providers before it runs and the process is gone
    // when the pass ends.
    let Prepared {
        accounts: placeholders,
        mut account_errors,
    } = prepare_accounts(&registry, &sink, &configs);

    let mut failed: Vec<FailedDial> = Vec::new();
    let accounts: Vec<BoxedAccount> = if start_live_sync {
        // Nothing is dialed yet, so nothing is known-failed: each account shows its cached mail as
        // if connected until a background dial actually fails.
        placeholders
    } else {
        let connect_start = Instant::now();
        let dialed = runtime.block_on(|| dial_registered(&registry, placeholders, &device_tz));
        // A dial that failed keeps its placeholder: the account still lists, badged unreachable,
        // and re-dials later: so the account count is the same either way and only the channels
        // differ. Nothing is registered here: `prepare_accounts` did that before any of these
        // dialed, which is the property `crate::account_registry` exists to make unmissable.
        let mut connected = Vec::with_capacity(dialed.len());
        for (account, failure) in dialed {
            let id = account.id.as_str().to_owned();
            let failure =
                failure.map(|failure| failure.judged(|| registry.note_server_refusal(&id)));
            record_dial_outcome(
                account,
                id,
                failure,
                &mut connected,
                &mut account_errors,
                &mut failed,
            );
        }
        log::info!(
            "boot: {} reachable + {} disconnected of {} stored account(s) in {}ms",
            connected.len().saturating_sub(failed.len()),
            failed.len(),
            configs.len(),
            connect_start.elapsed().as_millis(),
        );
        for (index, account) in connected.iter().enumerate() {
            connection_log::log_account_connection_info(
                &format!("account[{index}]"),
                registry.account_type(account.id.as_str()),
                account,
            );
        }
        connected
    };
    let disconnected_ids: Vec<String> = if start_live_sync {
        accounts
            .iter()
            .map(|account| account.id.as_str().to_owned())
            .collect()
    } else {
        // A refused sign-in waits for a replaced credential, as in `reconnect_all`; a server
        // reached only over plaintext is dialled again by the next retry, in case it changed.
        failed
            .iter()
            .filter(|failure| !failure.signin_rejected)
            .map(|failure| failure.id.clone())
            .collect()
    };

    let engine_start = Instant::now();
    let engine =
        Engine::open(base.join(STORE_FILE)).map_err(|err| MailcalError::Engine(err.to_string()))?;
    log::info!(
        "boot: engine open+migrate in {}ms",
        engine_start.elapsed().as_millis(),
    );
    let lease_recovery_start = Instant::now();
    let abandoned = runtime
        .block_on(|| engine.abandon_sync_leases())
        .map_err(|err| MailcalError::Engine(err.to_string()))?;
    log::info!(
        "boot: abandoned {abandoned} interrupted sync scope lease(s) in {}ms",
        lease_recovery_start.elapsed().as_millis(),
    );
    let connector = HostConnector {
        registry: Arc::clone(&registry),
    };
    // Analytics. Consent is recorded in the same preferences file; the sink spawns its delivery
    // worker, so build it inside the runtime. A build with no relay baked in (every build from
    // source; see `analytics::relay_config`) gets a telemetry that asks nothing and sends nothing.
    // A Nextcloud server's refusal may be a remote wipe, which is asked once the app exists.
    let (refusals, refused) = std::sync::mpsc::channel();
    let device_class = mailcal_app::DeviceClass::from(device_info.device_class);
    let telemetry = {
        let _guard = runtime.enter();
        analytics::build_telemetry(device_info)
    };
    let app = App::new(
        engine,
        accounts,
        TimeZoneInit {
            device_zone: device_tz.clone(),
            prefs_path: Some(prefs_path),
        },
        Some(Box::new(connector)),
        std::sync::Arc::new(crate::nextcloud_wipe::RefusalRelay {
            inner: std::sync::Arc::new(DebouncedObserver::new(ObserverBridge {
                foreign: observer,
            })),
            refused: refusals,
        }),
        telemetry,
    );
    // Render the persisted store's mail before returning, so the host paints cached rows
    // the instant it comes up instead of a blank list while the background sync runs. The
    // host then dispatches RefreshMail, which re-snapshots and re-renders in the background.
    app.adopt_device_defaults(device_class);
    let app = Arc::new(app);
    crate::list_count::install_runner(&app, &runtime);
    app.set_links_source(registry.links_source());
    app.count_refusals_in(Arc::clone(registry.refusals()), {
        let registry = Arc::downgrade(&registry);
        move |id| registry.upgrade()?.grant_of(id)
    });
    // Seed what every account's synchronous headless dial already found, so the state is there the
    // instant the host pulls connectivity: the outage badge and its technical detail, or: for a
    // credential the server *refused*: the reconnect prompt instead, on the same terms
    // `reconnect_all` raises it (`docs/provider-oauth.md` rule 12). The deferred interactive path
    // has dialed nothing yet, so `failed` is empty here and both come from `reconnect_all`.
    for failure in &failed {
        let Ok(account_id) = AccountId::try_from(failure.id.as_str()) else {
            continue;
        };
        if failure.signin_rejected {
            app.note_signin_expired(&account_id);
        } else if let Some(cause) = failure.insecure {
            app.note_insecure_server(&account_id, cause);
        } else {
            app.note_account_unreachable(&account_id, Some(failure.detail.clone()));
        }
    }
    let disconnected: Arc<Mutex<HashSet<String>>> =
        Arc::new(Mutex::new(disconnected_ids.into_iter().collect()));
    let every_config_read = account_errors.is_empty();
    crate::boot_purge::forget_unlisted_accounts(&runtime, &app, start_live_sync, every_config_read);
    // Before anything can drain: a send the last run left mid-attempt is put back the way the
    // point it reached allows, so the first drain sends what never left and nothing sends what
    // may have (`docs/sending.md`).
    runtime.block_on(|| app.recover_outbox());
    let prime_start = Instant::now();
    runtime.block_on(|| app.prime_snapshot());
    log::info!(
        "boot: primed cached snapshot in {}ms; NewAccounts total {}ms",
        prime_start.elapsed().as_millis(),
        boot_start.elapsed().as_millis(),
    );
    // The calendar primes from the store too, but **off** the boot path, because the mail list
    // must not wait for it. It is a few hundred milliseconds of SQLite over a real calendar,
    // and blocking boot on it delayed the app's *primary* surface to pay for one the user has
    // not opened yet.
    //
    // Spawned, it is warm long before the Calendar tab is tapped, and it signals
    // `Surface::Calendar` when it lands so a host already sitting there re-pulls. Tap it inside
    // that window and the grid honestly says "loading this period…", which is what an unprimed
    // cache means, and what it said before any of this existed.
    //
    // Only the *painting* half is here. The sync that fills the store is in `reconnect_all`,
    // because at this point an interactive boot has provider-less placeholders and there is
    // nothing to sync with (`docs/calendar.md` §5).
    runtime.spawn({
        let app = Arc::clone(&app);
        async move { app.prime_calendar().await }
    });
    let background = Arc::new(BackgroundManager::new(
        Arc::clone(&app),
        Arc::clone(&registry),
        runtime.handle().clone(),
    ));
    // The MCP server is built beside the background manager and on the same runtime, but starts
    // STOPPED: it has no endpoint until a desktop host calls `set_mcp_host`, and no accounts
    // until the user ticks one. A mobile host never calls either, so it never listens.
    let agent_ui: crate::agent_ui::AgentUiSlot = Arc::new(Mutex::new(None));
    let mcp = crate::mcp::server(&app, &agent_ui, runtime.handle());
    let mailcal = Arc::new(MailcalApp {
        runtime,
        app,
        account_connect_errors: Mutex::new(account_errors),
        notice_book: Mutex::default(),
        waiting_update: Mutex::default(),
        registry,
        _in_use: in_use,
        background,
        mcp,
        mcp_host: Mutex::new(None),
        agent_ui,
        #[cfg(feature = "allodia-license")]
        allodia_tokens: crate::allodia_tokens::Tokens::default(),
        #[cfg(feature = "allodia-license")]
        allodia_health: Mutex::new(crate::AllodiaGrantHealth::Ok),
        #[cfg(feature = "allodia-license")]
        allodia_purchases: Mutex::new(allodia_license::Ledger::default()),
        #[cfg(feature = "allodia-license")]
        allodia_entitlement: crate::allodia_entitlement::EntitlementState::load(&base),
        allodia_sync: crate::allodia_devices::Devices::default(),
        allodia: Mutex::new(allodia),
        credential_store,
        disconnected,
        redialling: Arc::default(),
        account_work: Arc::default(),
        composer_files: crate::composer_file_list::ComposerFileLists::default(),
        device_zone: device_tz,
        platform,
        // The real account path: detection reaches the network, as it must.
        showcase: false,
        rediscovery: crate::dav_rediscovery::Rediscovery::default(),
    });
    crate::nextcloud_wipe::answer_refusals(Arc::downgrade(&mailcal), refused);
    // Seed the analytics account mix from the registry we just populated. A no-op unless the user
    // has consented, but it must happen before the first event, or a consented install's very
    // first batch would report zero accounts.
    mailcal.rediscovery.adopt(&mailcal);
    mailcal.read_mail_rows_ahead();
    mailcal.install_ai(ai_key);
    mailcal.install_rules_runner();
    mailcal.install_labels_runner();
    // Only an interactive app reads each account's automatic reply: a background worker's brief
    // pass has no notice to draw. Nor does it stay long enough to bring an account back.
    if start_live_sync {
        mailcal.act_on_grant_news();
        mailcal.watch_unsaved_sign_ins();
        mailcal.install_automatic_replies();
        mailcal.install_scheduling();
        mailcal.install_zoom(zoom);
    }
    #[cfg(feature = "allodia-license")]
    mailcal.install_allodia_relay();
    #[cfg(feature = "allodia-license")]
    mailcal.refresh_allodia_entitlement();
    // A refresh that widens a grant opens a use the dial before it was planned without; dial it
    // again now. Off the runtime, whose thread must not drop the last handle on the app.
    let widened = Arc::downgrade(&mailcal);
    mailcal.registry.on_grant_widened(Box::new(move || {
        let widened = widened.clone();
        std::thread::spawn(move || {
            if let Some(app) = widened.upgrade() {
                app.retry_connections();
            }
        });
    }));
    // Settings names which way each Gmail account syncs, which settles on the account's first
    // read, and an account whose mail cannot be reached is badged like any unreachable one.
    let settled = Arc::downgrade(&mailcal.app);
    mailcal_account::on_gmail_mail_route_change(move || {
        settled
            .upgrade()
            .inspect(|app| {
                app.accounts_changed();
                app.connectivity_changed();
            })
            .is_some()
    });
    mailcal.refresh_analytics_accounts();
    // Interactive boot: every account is a provider-less placeholder, so dial them all in the
    // background now. Each successful reconnect registers live providers (the cached mail is
    // already on screen), starts that account's IMAP IDLE watches / poll timer, and runs a
    // deferred catch-up sync: so mail then arrives on its own without blocking first paint. It
    // starts hidden and shows progress only if it downloads mail. A headless background-worker
    // build (`new_background_worker`) skips this: it already connected synchronously above and
    // does one bounded `run_background_sync` pass, so standing watches would just waste the OS's
    // brief background window before the process is suspended again.
    if start_live_sync {
        mailcal.retry_connections();
    }
    Ok(mailcal)
}

/// Whether `listed` is the account `id` or a shared store its sign-in opens.
pub(crate) fn opened_by(listed: &str, id: &str) -> bool {
    listed == id || mailcal_account::opened_by(listed, id)
}
