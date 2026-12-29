//! The in-memory app builders: the demo (a tiny fixture the verify gates assert on) and the
//! showcase (a richer, seeded dataset for store screenshots). Split out of `boot.rs` to keep it
//! under the 500-line limit; neither connects a real account or touches the network, so they
//! share none of the credential/reconnect machinery the real-account boot needs.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use engine_api::{AccountId, EmailAddress, Engine, Provider, TimeZoneId};
use mailcal_account::{AccountShape, Capability, JmapAccountConfig};
use mailcal_app::{Account, App, Intent as AppIntent, Telemetry, TimeZoneInit};
use mailcal_rules::SignatureSlotKind;

use crate::{
    LogLevel, Logger, MailcalApp, Observer,
    account_registry::OpenedAccount,
    background::BackgroundManager,
    demo::DemoProvider,
    device_zone, logging,
    observer::{DebouncedObserver, ObserverBridge},
    runtime::{FfiRuntime, runtime},
    showcase::{ShowcaseCalendarProvider, ShowcaseMailProvider},
    showcase_contacts::ShowcaseContactsProvider,
    showcase_data::{self, ShowcaseLocale},
};

/// Builds an in-memory demo app: the body of [`MailcalApp::new_demo`].
pub(crate) fn build_demo(
    observer: Box<dyn Observer>,
    logger: Box<dyn Logger>,
    log_level: LogLevel,
    device_timezone: String,
) -> Arc<MailcalApp> {
    logging::install_logger(logger, log_level);
    log::info!("demo app starting (in-memory engine)");
    let device_tz = device_zone(device_timezone);
    let engine = Engine::open_in_memory().expect("in-memory engine opens");
    let account = Account {
        id: AccountId::try_from("demo").expect("valid account id"),
        providers: vec![Box::new(DemoProvider::new()) as Box<dyn Provider>].into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: EmailAddress::new("demo@allodia.local"),
        dialled: true,
        uses_mail: true,
    };

    let app = App::new(
        engine,
        vec![account],
        TimeZoneInit {
            device_zone: device_tz.clone(),
            prefs_path: None,
        },
        // The demo has no real account to connect, so no on-demand connector.
        None,
        std::sync::Arc::new(DebouncedObserver::new(ObserverBridge { foreign: observer })),
        // No device, no sink, no preferences file: the demo cannot phone home even if a consent
        // decision were somehow recorded in it.
        Telemetry::off(),
    );
    let runtime = runtime();
    let app = Arc::new(app);
    crate::list_count::install_runner(&app, &runtime);
    let registry = crate::account_registry::AccountRegistry::new();
    let in_use = registry.in_use();
    let credential_store = no_stored_credentials(&registry);
    app.set_links_source(registry.links_source());
    // The demo has no real accounts to push/poll, so the manager is built but never started.
    let background = Arc::new(BackgroundManager::new(
        Arc::clone(&app),
        Arc::clone(&registry),
        runtime.handle().clone(),
    ));
    // A real server object, so the type is uniform across every build, but one that is never
    // given an endpoint, and therefore cannot listen whatever a setting says.
    let agent_ui: crate::agent_ui::AgentUiSlot = Arc::new(Mutex::new(None));
    let mcp = crate::mcp::server(&app, &agent_ui, runtime.handle());
    let mailcal = Arc::new(MailcalApp {
        runtime,
        app,
        account_connect_errors: Mutex::new(Vec::new()),
        notice_book: Mutex::default(),
        waiting_update: Mutex::default(),
        registry,
        _in_use: in_use,
        background,
        mcp,
        mcp_host: Mutex::new(None),
        agent_ui,
        // A bundled-fixture app signs in to nothing.
        #[cfg(feature = "allodia-license")]
        allodia_tokens: crate::allodia_tokens::Tokens::default(),
        #[cfg(feature = "allodia-license")]
        allodia_health: Mutex::new(crate::AllodiaGrantHealth::Ok),
        #[cfg(feature = "allodia-license")]
        allodia_purchases: Mutex::new(allodia_license::Ledger::default()),
        #[cfg(feature = "allodia-license")]
        allodia_entitlement: crate::allodia_entitlement::EntitlementState::default(),
        allodia_sync: crate::allodia_devices::Devices::default(),
        allodia: Mutex::new(None),
        credential_store,
        // The demo connects no real accounts, so nothing is ever disconnected.
        disconnected: Arc::new(Mutex::new(HashSet::new())),
        redialling: Arc::default(),
        account_work: Arc::default(),
        composer_files: crate::composer_file_list::ComposerFileLists::default(),
        device_zone: device_tz,
        platform: None,
        // The demo fixture is what the CI verify gates assert on; it must keep behaving like a
        // real app, detection included.
        showcase: false,
        rediscovery: crate::dav_rediscovery::Rediscovery::default(),
    });
    // An account page's change runs on a thread of its own, which holds the app by this.
    mailcal.rediscovery.adopt(&mailcal);
    mailcal.read_mail_rows_ahead();
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    super::showcase_staging::offer_ai_on_request(&mailcal, Some(("demo", "demo@allodia.local")));
    mailcal
}

/// Builds an in-memory **showcase** app: the body of [`MailcalApp::new_showcase`]. Two fictional
/// accounts over one ephemeral engine (a primary mailbox with folders, a threaded conversation, an
/// attachment and a calendar; a lighter mail-only second so the unified inbox and switcher look
/// real), served from bundled `locale` sample content, nothing persisted or connected.
pub(crate) fn build_showcase(
    observer: Box<dyn Observer>,
    logger: Box<dyn Logger>,
    log_level: LogLevel,
    device_timezone: String,
    locale: ShowcaseLocale,
    device_class: mailcal_app::DeviceClass,
) -> Arc<MailcalApp> {
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    let offer_ai = super::showcase_staging::ai_requested();
    #[cfg(not(any(debug_assertions, feature = "dev-harness")))]
    let offer_ai = false;
    build_showcase_with(
        observer,
        logger,
        log_level,
        device_timezone,
        locale,
        device_class,
        offer_ai,
    )
}

/// [`build_showcase`], with the sent mail `MAILCAL_OFFER_AI` stages when `offer_ai`: a
/// development build alone stages it, and a showcase without it is the seed unchanged.
pub(crate) fn build_showcase_with(
    observer: Box<dyn Observer>,
    logger: Box<dyn Logger>,
    log_level: LogLevel,
    device_timezone: String,
    locale: ShowcaseLocale,
    device_class: mailcal_app::DeviceClass,
    offer_ai: bool,
) -> Arc<MailcalApp> {
    logging::install_logger(logger, log_level);
    log::info!(
        "showcase (screenshot) app starting (in-memory engine, seeded {locale:?} sample content)"
    );
    let device_tz = device_zone(device_timezone);
    let engine = Engine::open_in_memory().expect("in-memory engine opens");
    // A pinned wall clock, not the moment of capture: a screenshot that differs only because
    // time passed is republished for nothing, and hides the changes that matter.
    let now = showcase_data::seeded_now(&device_tz);
    let primary = showcase_data::primary(locale, now);
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    let primary = super::showcase_staging::primary_seed(primary, now, offer_ai);
    #[cfg(not(any(debug_assertions, feature = "dev-harness")))]
    let _ = offer_ai;
    let (calendars, events) = showcase_data::primary_calendar(locale, now);
    let primary_account = Account {
        id: AccountId::try_from(primary.identity.as_str()).expect("valid account id"),
        providers: vec![Box::new(ShowcaseMailProvider::new(
            primary.mailboxes,
            primary.messages,
            primary.bodies,
        )) as Box<dyn Provider>]
        .into(),
        calendar_provider: Some(Box::new(ShowcaseCalendarProvider::new(
            calendars,
            events,
            showcase_data::availability(locale, now),
        )) as Box<dyn Provider>),
        meetings: None,
        contact_providers: vec![Box::new(ShowcaseContactsProvider::new(
            crate::showcase_contacts::primary_contacts(),
        )) as Box<dyn engine_api::ContactsProvider>],
        identity: EmailAddress::new(primary.identity.clone()),
        dialled: true,
        uses_mail: true,
    };

    let secondary = showcase_data::secondary(locale, now);
    // Held before the seeds are moved into the Account values below, so the signature and
    // sender-name assignments can name each account afterwards.
    let primary_identity = primary_account.id.as_str().to_owned();
    let primary_sender_name = primary.sender_name.clone();
    let secondary_sender_name = secondary.sender_name.clone();
    let secondary_account = Account {
        id: AccountId::try_from(secondary.identity.as_str()).expect("valid account id"),
        providers: vec![Box::new(ShowcaseMailProvider::new(
            secondary.mailboxes,
            secondary.messages,
            secondary.bodies,
        )) as Box<dyn Provider>]
        .into(),
        // The second account is mail-only, so the calendar comes solely from the primary.
        calendar_provider: None,
        // It does carry contacts, though; one of them the same person as the primary's, which
        // is what makes the merged "in 2 accounts" row visible in the showcase.
        meetings: None,
        contact_providers: vec![Box::new(ShowcaseContactsProvider::new(
            crate::showcase_contacts::secondary_contacts(),
        )) as Box<dyn engine_api::ContactsProvider>],
        identity: EmailAddress::new(secondary.identity.clone()),
        dialled: true,
        uses_mail: true,
    };
    let secondary_identity = secondary_account.id.as_str().to_owned();

    let app = App::new(
        engine,
        vec![primary_account, secondary_account],
        TimeZoneInit {
            device_zone: device_tz.clone(),
            prefs_path: None,
        },
        // Everything is served from one account-wide snapshot, so no on-demand connector.
        None,
        std::sync::Arc::new(DebouncedObserver::new(ObserverBridge { foreign: observer })),
        // Screenshot mode: no device, no sink, no preferences file; it cannot phone home.
        Telemetry::off(),
    );
    // The calendar opens in the device's shape, as `boot::build_accounts` decides it.
    app.adopt_device_defaults(device_class);
    let runtime = runtime();
    let app = Arc::new(app);
    crate::list_count::install_runner(&app, &runtime);
    // The address books first, so the inbox below is built with its senders' faces: a row's
    // photo comes from a synced card, and a real boot has its cards in the store already.
    runtime.block_on(|| {
        app.dispatch(AppIntent::Contacts(
            mailcal_app::ContactsIntent::RefreshContacts,
        ))
    });
    // Prime the seeded inbox synchronously (like the real path's prime_snapshot) so the host
    // paints rows on connect, not racing a post-boot RefreshMail; Android came up blank.
    runtime.block_on(|| app.dispatch(AppIntent::RefreshMail));
    // …and the calendar with it, which the real path gets from `prime_calendar` reading the
    // on-disk store. This boot has no store to prime from, so the equivalent is one sync over the
    // in-memory provider; microseconds, and it is what makes the *invitation* card honest: the
    // card says "we have not looked at your calendar" (and hides its day preview) until the
    // calendar cache actually covers the meeting's day, and mail otherwise syncs first. Without
    // this the invitation screenshot would show a card with no picture under it.
    runtime.block_on(|| app.dispatch(AppIntent::RefreshCalendar));
    // Seed the signature library and point both slots of each account at its own signature.
    // Persistence is off in this boot (`prefs_path: None`), so this lives only for the run;
    // which is exactly right for a screenshot dataset. Without it the composer's Signature
    // control never appears (it is hidden while the library is empty) and the Settings category
    // shows its empty state, so a store capture would advertise neither.
    seed_signatures(&app, locale, &primary_identity, &secondary_identity);
    // Give each account the name it sends under (`docs/sending.md`). Without it both accounts
    // send as a bare address, which is a real state but not the one a screenshot should
    // advertise, and the seeded mail already addresses this person by name: the From picker
    // would then show an address for the same person the Inbox greets by name.
    runtime.block_on(|| {
        seed_sender_names(
            &app,
            [
                (&primary_identity, &primary_sender_name),
                (&secondary_identity, &secondary_sender_name),
            ],
        )
    });
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    super::showcase_staging::stage_on_request(
        &app,
        &runtime,
        &primary_identity,
        &primary.identity,
        &device_tz,
    );
    let registered = [
        listed(
            &primary_identity,
            [Capability::Mail, Capability::Calendar, Capability::Contacts],
        ),
        listed(
            &secondary_identity,
            [Capability::Mail, Capability::Contacts],
        ),
    ];
    finish_showcase(app, runtime, device_tz, registered)
}

/// The registry entry that lists the showcase account `id` in Settings → Accounts, used for
/// `uses`: the providers its seed binds. A JMAP account holding a secret, because that is the
/// kind whose page offers nothing that dials: it has no servers to edit, and asks for a new
/// secret only once one has stopped working. The entry is never dialled; the account's providers
/// are the seeded ones, and a change the page asks for is refused by the showcase's credential
/// store, which keeps none.
fn listed(id: &str, uses: impl IntoIterator<Item = Capability>) -> (String, OpenedAccount) {
    let config = JmapAccountConfig {
        email: id.to_owned(),
        base_url: "https://mail.example.com".to_owned(),
        password: None,
        token: None,
        oauth: None,
        shape: AccountShape {
            id: Some(AccountId::try_from(id).expect("valid account id")),
            capabilities: Some(uses.into_iter().collect()),
            ..AccountShape::default()
        },
    };
    (id.to_owned(), OpenedAccount::jmap(config, None))
}

/// The store of an app whose accounts are bundled fixtures.
fn no_stored_credentials(
    registry: &crate::SharedRegistry,
) -> Arc<crate::credential_store::CredentialWrites> {
    let store = Arc::new(crate::credential_store::NoStoredCredentials);
    crate::credential_store::CredentialWrites::new(store, registry)
}

/// Wraps a built showcase [`App`] in the FFI object: the half both showcase boots share,
/// which is everything that does not depend on whether the dataset seeded any accounts.
/// `registered` is what Settings → Accounts lists, one entry per seeded account.
fn finish_showcase(
    app: Arc<App<Box<dyn Provider>>>,
    runtime: FfiRuntime,
    device_tz: TimeZoneId,
    registered: impl IntoIterator<Item = (String, OpenedAccount)>,
) -> Arc<MailcalApp> {
    let registered: Vec<_> = registered.into_iter().collect();
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    let first = registered.first().map(|(id, _)| id.clone());
    let registry = crate::account_registry::AccountRegistry::new();
    let in_use = registry.in_use();
    let credential_store = no_stored_credentials(&registry);
    for (id, entry) in registered {
        registry.register_stored(&id, entry);
    }
    app.set_links_source(registry.links_source());
    let background = Arc::new(BackgroundManager::new(
        Arc::clone(&app),
        Arc::clone(&registry),
        runtime.handle().clone(),
    ));
    // A real server object, so the type is uniform across every build, but one that is never
    // given an endpoint, and therefore cannot listen whatever a setting says.
    let agent_ui: crate::agent_ui::AgentUiSlot = Arc::new(Mutex::new(None));
    let mcp = crate::mcp::server(&app, &agent_ui, runtime.handle());
    let mailcal = Arc::new(MailcalApp {
        runtime,
        app,
        account_connect_errors: Mutex::new(Vec::new()),
        notice_book: Mutex::default(),
        waiting_update: Mutex::default(),
        registry,
        _in_use: in_use,
        background,
        mcp,
        mcp_host: Mutex::new(None),
        agent_ui,
        // A bundled-fixture app signs in to nothing.
        #[cfg(feature = "allodia-license")]
        allodia_tokens: crate::allodia_tokens::Tokens::default(),
        #[cfg(feature = "allodia-license")]
        allodia_health: Mutex::new(crate::AllodiaGrantHealth::Ok),
        #[cfg(feature = "allodia-license")]
        allodia_purchases: Mutex::new(allodia_license::Ledger::default()),
        #[cfg(feature = "allodia-license")]
        allodia_entitlement: crate::allodia_entitlement::EntitlementState::default(),
        allodia_sync: crate::allodia_devices::Devices::default(),
        allodia: Mutex::new(None),
        credential_store,
        // The showcase connects no real accounts, so nothing is ever disconnected.
        disconnected: Arc::new(Mutex::new(HashSet::new())),
        redialling: Arc::default(),
        account_work: Arc::default(),
        composer_files: crate::composer_file_list::ComposerFileLists::default(),
        device_zone: device_tz,
        platform: None,
        // The one build where account detection answers from a script instead of the network;
        // see `MailcalApp::detect_account_settings`.
        showcase: true,
        rediscovery: crate::dav_rediscovery::Rediscovery::default(),
    });
    // An account page's change runs on a thread of its own, which holds the app by this.
    mailcal.rediscovery.adopt(&mailcal);
    mailcal.read_mail_rows_ahead();
    // A showcase account is named by its address.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    super::showcase_staging::offer_ai_on_request(&mailcal, first.as_deref().map(|id| (id, id)));
    mailcal
}

/// Builds an in-memory **showcase** app holding **no account**: the body of
/// [`MailcalApp::new_showcase_first_run`]. The same offline, unpersisted engine
/// [`build_showcase`] opens, seeded with nothing, so a host comes up on the screen somebody sees
/// before they have added a mailbox.
///
/// A separate boot rather than a flag on the seeded one, because the screen it reaches is defined
/// by the **absence** of accounts: the Allodia offer above the address field is put once, and never
/// again to somebody who already has an account (`docs/onboarding.md`). A dataset holding two of
/// them cannot reach that screen, and a client that drew the offer anyway would be photographing a
/// state the product never shows.
///
/// `locale` seeds nothing here, and is taken anyway so that this line of the log records which
/// language the host asked for. That record is what every capture script matches before it fires
/// the shutter, to prove both that the process really is on the fictional dataset and that the
/// language it was asked for reached *this* process; a screenshot set is per language, and this
/// screen is captured in each of them like any other. Keeping it in the core is what stops four
/// clients each growing a line of their own for the scripts to keep in step with.
pub(crate) fn build_showcase_first_run(
    observer: Box<dyn Observer>,
    logger: Box<dyn Logger>,
    log_level: LogLevel,
    device_timezone: String,
    locale: ShowcaseLocale,
) -> Arc<MailcalApp> {
    logging::install_logger(logger, log_level);
    log::info!(
        "showcase (screenshot) app starting (in-memory engine, no account, {locale:?} language)"
    );
    let device_tz = device_zone(device_timezone);
    let engine = Engine::open_in_memory().expect("in-memory engine opens");
    let app = App::new(
        engine,
        Vec::new(),
        TimeZoneInit {
            device_zone: device_tz.clone(),
            prefs_path: None,
        },
        // Everything is served from one account-wide snapshot, so no on-demand connector.
        None,
        std::sync::Arc::new(DebouncedObserver::new(ObserverBridge { foreign: observer })),
        // Screenshot mode: no device, no sink, no preferences file; it cannot phone home.
        Telemetry::off(),
    );
    // Nothing to prime and nothing to seed: both are per account, and this boot has none.
    let (app, runtime) = (Arc::new(app), runtime());
    crate::list_count::install_runner(&app, &runtime);
    finish_showcase(app, runtime, device_tz, [])
}

/// Sets each showcase account's sender name, so the composer's From reads `Name <address>`
/// and the Settings card shows a name rather than its first-run empty state.
///
/// Persistence is off in this boot (`prefs_path: None`), so these live only for the run, which
/// is what a screenshot dataset wants.
async fn seed_sender_names(app: &App<Box<dyn Provider>>, accounts: [(&str, &str); 2]) {
    for (account, name) in accounts {
        app.set_account_sender_name(account, name).await;
    }
}

/// Seeds the showcase signature library: one signature per account, each pointed at by **both**
/// of that account's slots, so a new message and a reply/forward both open with one.
///
/// Assigning both slots is what makes the screenshots honest rather than lucky: the reply
/// capture composes from the primary account, and a `NewMessage`-only assignment would leave it
/// with no signature while the Settings screen said it had one.
fn seed_signatures(
    app: &App<Box<dyn Provider>>,
    locale: ShowcaseLocale,
    primary: &str,
    secondary: &str,
) {
    let seeds = showcase_data::signatures(locale);
    for (account, seed) in [(primary, &seeds.primary), (secondary, &seeds.secondary)] {
        let id = app.signatures().new_id;
        app.change_signature_now(mailcal_app::SignatureChange::Save {
            id: id.clone(),
            name: seed.name.to_owned(),
            body_html: seed.body_html.to_owned(),
            body_plain: seed.body_plain.to_owned(),
        });
        for slot in [
            SignatureSlotKind::NewMessage,
            SignatureSlotKind::ReplyForward,
        ] {
            app.assign_signature(account, slot, Some(id.clone()));
        }
    }
}
