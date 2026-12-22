//! Constructs the shared core for the Linux host.

#[cfg(debug_assertions)]
mod dev;
mod stored;

use std::{fs, path::PathBuf, sync::Arc};

#[cfg(debug_assertions)]
use dev::{dev_credential_store, dev_secrets, with_stored_reserved};
use mailcal_bindings::{
    AccountCredentialStore, Appearance, DeviceClass, DeviceInfo, Intent, LogLevel, MailcalApp,
    Observer, Platform, PreferenceIntent, device_time_zone,
};
pub(crate) use stored::LaunchFailure;
use stored::{core_failed, stored_accounts};

use crate::{
    logger::FileLogger,
    preferences,
    secrets::{SecretSink, SecretStore},
};

/// The shared app plus production-only host services used after construction.
pub(crate) struct BootedApp {
    pub(crate) app: Arc<MailcalApp>,
    pub(crate) secrets: Option<Arc<SecretStore>>,
    /// Whether the keyring holds an account the core could not open. With no other account the
    /// mailbox then opens empty under the notice that says so, and never on first-run setup.
    pub(crate) keeps_unread: bool,
}

impl std::fmt::Debug for BootedApp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BootedApp")
            .field("has_secrets", &self.secrets.is_some())
            .finish_non_exhaustive()
    }
}

/// Opens the debug namespace a fixture launch keeps its own credentials in.
///
/// These launches connect canned accounts rather than the developer's, so for a long time they
/// were handed a store that refused every write; the safe answer while the only thing that could
/// have been written was a fixture with no grant behind it. Signing in to an **Allodia account**
/// is not that: it is a real grant, obtained by a real person, and refusing to keep it made the
/// harness the one mode where signing in never stuck.
///
/// So the fixture launches get a real store on a namespace of their own, keyed by the dev account
/// (`dev`, `dev-imap`, `dev-multi`), the shape the Windows client already uses. Nothing a harness
/// run writes can land among the real accounts, and nothing it reads can see them.
///
/// A keyring that will not open is **not** fatal here, unlike the production path: a fixture
/// launch has canned accounts to show either way, and a developer without a working Secret Service
/// should still get an app. The sign-in card reports the refusal when they try to use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BootMode {
    Accounts,
    #[cfg(debug_assertions)]
    Demo,
    #[cfg(debug_assertions)]
    StalwartJmap,
    /// The same harness over JMAP as **two** accounts ([`crate::dev_account`]).
    #[cfg(debug_assertions)]
    StalwartMulti,
    #[cfg(debug_assertions)]
    StalwartImap,
    /// Alice's mailbox beside two calendar-and-contacts accounts ([`crate::dev_account`]).
    #[cfg(debug_assertions)]
    StalwartLinked,
    /// The seeded, offline screenshot dataset ([`crate::showcase`]).
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    Showcase,
}

/// Builds either the Secret Service-backed production shape or a debug-only deterministic provider.
///
/// **This is also where diagnostics begin, and everything before it is deliberately uncovered.**
/// The core installs the `log` sink and the panic hook as it constructs the app, so a panic or a
/// GTK critical raised earlier: reading preferences, `set_locale_override`, GTK's own start-up,
/// building the window root; reaches the file log nowhere. Hoisting the sink into a global so
/// `main` could arm a hook first was considered and rejected: the window it would cover is exactly
/// the window in which there is no window, so the user cannot reach Settings → Diagnostics to hand
/// the file over, and a developer with shell access already has stderr and the journal, where the
/// default GLib handler and the default panic hook both still print. It would buy a line nobody
/// can retrieve, at the cost of a second logger instance over one file.
pub(crate) fn app(observer: Box<dyn Observer>) -> Result<BootedApp, LaunchFailure> {
    let logger = Box::new(FileLogger::new());
    let timezone = device_time_zone();
    let log_level = if preferences::global().diagnostics_debug() {
        LogLevel::Debug
    } else {
        LogLevel::Info
    };
    match boot_mode().map_err(LaunchFailure::CoreFailed)? {
        BootMode::Accounts => {
            let (secrets, mut stored) = stored_accounts(SecretStore::open(), logger.as_ref())?;
            let app = real_app(
                observer,
                logger,
                log_level,
                timezone,
                std::mem::take(&mut stored.configs),
                None,
                Box::new(SecretSink::new(Arc::clone(&secrets))),
            )?;
            // After the core: it has logged these as left out and raised this launch's notice, and
            // its logger is now in place.
            stored::after_the_core(&secrets, &stored);
            // Where this device remembers what it has synced with the account service, beside the
            // engine store; installing it is what lets the core keep the account list in step
            // with the person's other devices. Only here: a dev launch's accounts belong to the
            // local test server, and sending those up would put a harness mailbox on the
            // developer's own phone. A store that cannot be read leaves syncing off for this
            // launch rather than starting from nothing, which would re-adopt every record and
            // re-offer every account.
            if let Err(error) = app.use_allodia_sync_state_store(Box::new(
                crate::allodia_sync_store::FileSyncStateStore::in_data_dir(&data_dir(None)),
            )) {
                log::warn!(
                    "allodia: the sync state could not be read ({error}); not syncing this launch"
                );
            }
            Ok(BootedApp {
                app,
                secrets: Some(secrets),
                keeps_unread: stored.keeps_unread,
            })
        }
        #[cfg(debug_assertions)]
        BootMode::Demo => Ok(BootedApp {
            app: MailcalApp::new_demo(observer, logger, log_level, timezone),
            secrets: None,
            keeps_unread: false,
        }),
        // In-memory and offline, so it needs neither a data directory nor a credential store,
        // and must not be handed one, because nothing a screenshot run does should reach the
        // developer's keyring.
        //
        // The add-account capture takes the account-less boot instead. That screen is the one
        // somebody meets before they have a mailbox, and the offer it has to carry is made once and
        // never again to somebody who already has an account (docs/onboarding.md), so the seeded
        // two-account dataset cannot reach it: photographing it over those two would come out as a
        // bare address field, which is a true picture of a different screen.
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        BootMode::Showcase => Ok(BootedApp {
            app: if crate::showcase::screen() == Ok(crate::showcase::ShowcaseScreen::AddAccount) {
                MailcalApp::new_showcase_first_run(
                    observer,
                    logger,
                    log_level,
                    timezone,
                    crate::showcase::seed_locale(),
                )
            } else {
                MailcalApp::new_showcase(
                    observer,
                    logger,
                    log_level,
                    timezone,
                    crate::showcase::seed_locale(),
                    DeviceClass::LinuxDesktop,
                )
            },
            secrets: None,
            keeps_unread: false,
        }),
        #[cfg(debug_assertions)]
        BootMode::StalwartJmap => {
            let config = crate::dev_account::stalwart_jmap_toml().map_err(core_failed)?;
            let secrets = dev_secrets("dev");
            let app = real_app(
                observer,
                logger,
                log_level,
                timezone,
                with_stored_reserved(vec![config], secrets.as_ref()),
                Some("dev"),
                dev_credential_store(secrets.as_ref()),
            )?;
            crate::dev_account::seed_sender_names(&app);
            Ok(BootedApp {
                app,
                secrets,
                keeps_unread: false,
            })
        }
        // Its own store (`dev-multi`), like every other fixture: two harness accounts sharing the
        // single-account store would leave bob's mail behind in it for the next `stalwart` boot.
        #[cfg(debug_assertions)]
        BootMode::StalwartMulti => {
            let first = crate::dev_account::stalwart_jmap_toml().map_err(core_failed)?;
            let second = crate::dev_account::stalwart_jmap_toml_second().map_err(core_failed)?;
            let secrets = dev_secrets("dev-multi");
            let app = real_app(
                observer,
                logger,
                log_level,
                timezone,
                with_stored_reserved(vec![first, second], secrets.as_ref()),
                Some("dev-multi"),
                dev_credential_store(secrets.as_ref()),
            )?;
            crate::dev_account::seed_sender_names(&app);
            Ok(BootedApp {
                app,
                secrets,
                keeps_unread: false,
            })
        }
        #[cfg(debug_assertions)]
        BootMode::StalwartImap => {
            let secrets = dev_secrets("dev-imap");
            let app = real_app(
                observer,
                logger,
                log_level,
                timezone,
                with_stored_reserved(
                    vec![crate::dev_account::STALWART_IMAP_TOML.to_owned()],
                    secrets.as_ref(),
                ),
                Some("dev-imap"),
                dev_credential_store(secrets.as_ref()),
            )?;
            crate::dev_account::seed_sender_names(&app);
            Ok(BootedApp {
                app,
                secrets,
                keeps_unread: false,
            })
        }
        #[cfg(debug_assertions)]
        BootMode::StalwartLinked => {
            let secrets = dev_secrets("dev-linked");
            let app = real_app(
                observer,
                logger,
                log_level,
                timezone,
                with_stored_reserved(
                    crate::dev_account::STALWART_LINKED_TOMLS
                        .map(str::to_owned)
                        .to_vec(),
                    secrets.as_ref(),
                ),
                Some("dev-linked"),
                dev_credential_store(secrets.as_ref()),
            )?;
            crate::dev_account::seed_sender_names(&app);
            Ok(BootedApp {
                app,
                secrets,
                keeps_unread: false,
            })
        }
    }
}

fn real_app(
    observer: Box<dyn Observer>,
    logger: Box<FileLogger>,
    log_level: LogLevel,
    timezone: String,
    configs: Vec<String>,
    data_subdir: Option<&str>,
    credential_store: Box<dyn AccountCredentialStore>,
) -> Result<Arc<MailcalApp>, LaunchFailure> {
    let data_dir = data_dir(data_subdir);
    fs::create_dir_all(&data_dir).map_err(|error| stored::no_data_dir(&error, logger.as_ref()))?;
    let app = MailcalApp::new_accounts(
        observer,
        logger,
        log_level,
        configs,
        data_dir.to_string_lossy().into_owned(),
        timezone,
        device_info(),
        credential_store,
    )
    .map_err(core_failed)?;
    // A notifications choice this host stored itself goes to the core, which holds it from now
    // on, before the first scan for new mail can run. Only into the person's own store: a dev
    // account's store of its own is not where it belongs.
    if data_subdir.is_none() && preferences::global().take_notifications_choice() == Some(false) {
        app.dispatch(Intent::Preferences {
            intent: PreferenceIntent::SetNewMailNotifications { on: false },
        });
    }
    // The DNS setup uses, kept so a calendar server found through an SRV record can be looked
    // for again when it stops answering.
    app.set_dns_resolver(Box::new(crate::ui::dns::NativeResolver));
    Ok(app)
}

fn data_dir(subdir: Option<&str>) -> PathBuf {
    let root = crate::storage::data_root();
    subdir.map_or(root.clone(), |name| root.join(name))
}

/// The appearance the store this launch opens has persisted, read before the core exists so the
/// launch page is painted in it. The in-memory demo and showcase have nothing on disk and follow
/// the desktop, as does a fixture this client cannot boot.
pub(crate) fn stored_appearance() -> Appearance {
    boot_mode()
        .ok()
        .and_then(store_dir)
        .map_or(Appearance::System, |dir| {
            mailcal_bindings::stored_appearance(dir.to_string_lossy().into_owned())
        })
}

/// The data directory [`app`] opens `mode`'s store in, or `None` for a store held in memory.
fn store_dir(mode: BootMode) -> Option<PathBuf> {
    match mode {
        BootMode::Accounts => Some(data_dir(None)),
        #[cfg(debug_assertions)]
        BootMode::StalwartJmap => Some(data_dir(Some("dev"))),
        #[cfg(debug_assertions)]
        BootMode::StalwartMulti => Some(data_dir(Some("dev-multi"))),
        #[cfg(debug_assertions)]
        BootMode::StalwartImap => Some(data_dir(Some("dev-imap"))),
        #[cfg(debug_assertions)]
        BootMode::StalwartLinked => Some(data_dir(Some("dev-linked"))),
        #[cfg(debug_assertions)]
        BootMode::Demo => None,
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        BootMode::Showcase => None,
    }
}

fn device_info() -> DeviceInfo {
    DeviceInfo {
        platform: Platform::Linux,
        os_version: os_version(),
        device_class: DeviceClass::LinuxDesktop,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        locale: sys_locale::get_locale().unwrap_or_else(|| "en".to_owned()),
    }
}

fn os_version() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|contents| {
            contents.lines().find_map(|line| {
                line.strip_prefix("VERSION_ID=")
                    .map(|value| value.trim_matches('"').to_owned())
            })
        })
        .unwrap_or_else(|| "unknown".to_owned())
}

#[cfg(debug_assertions)]
fn boot_mode() -> Result<BootMode, String> {
    resolve_boot_mode(
        std::env::var("MAILCAL_DEV_ACCOUNT").ok().as_deref(),
        crate::showcase::is_on(),
    )
}

#[cfg(all(not(debug_assertions), feature = "dev-harness"))]
fn boot_mode() -> Result<BootMode, String> {
    if crate::showcase::is_on() {
        return Ok(BootMode::Showcase);
    }
    match std::env::var("MAILCAL_DEV_ACCOUNT").ok().as_deref() {
        None | Some("personal") => Ok(BootMode::Accounts),
        Some(other) => Err(format!(
            "MAILCAL_DEV_ACCOUNT={other} is unavailable in an optimized fixture build; use showcase"
        )),
    }
}

#[cfg(not(any(debug_assertions, feature = "dev-harness")))]
const fn boot_mode() -> Result<BootMode, String> {
    Ok(BootMode::Accounts)
}

/// Refuses a fixture this client cannot boot, so `main` can exit before the window exists.
#[cfg(any(debug_assertions, feature = "dev-harness"))]
pub(crate) fn check_dev_account() -> Result<(), String> {
    boot_mode().map(|_| ())
}

/// Showcase wins over a dev account, because the two say different things and only one of them is
/// safe to get wrong: a capture run that quietly opened the harness would photograph a mailbox
/// nobody wrote the copy for, and one that quietly opened `personal` would photograph real mail.
///
/// An unrecognised value is an **error**, never a fall-through to the stored accounts. The switch
/// is offered by `scripts/dev/boot.sh` for every platform, so a mode this client has not
/// implemented arrives here routinely; and answering it by opening the developer's own mailbox
/// looks, to the operator who asked for a harness, exactly like a harness that seeded nothing.
#[cfg(debug_assertions)]
fn resolve_boot_mode(value: Option<&str>, showcase: bool) -> Result<BootMode, String> {
    if showcase {
        return Ok(BootMode::Showcase);
    }
    match value {
        None | Some("personal") => Ok(BootMode::Accounts),
        Some("demo") => Ok(BootMode::Demo),
        Some("stalwart") => Ok(BootMode::StalwartJmap),
        Some("stalwart-multi") => Ok(BootMode::StalwartMulti),
        Some("stalwart-imap") => Ok(BootMode::StalwartImap),
        Some("stalwart-linked") => Ok(BootMode::StalwartLinked),
        Some(other) => Err(format!(
            "MAILCAL_DEV_ACCOUNT={other} is not a fixture this client can boot \
             (demo, stalwart, stalwart-multi, stalwart-imap, stalwart-linked, personal)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{BootMode, resolve_boot_mode};

    #[test]
    fn only_known_debug_values_select_fixture_accounts() {
        assert_eq!(resolve_boot_mode(Some("demo"), false), Ok(BootMode::Demo));
        assert_eq!(
            resolve_boot_mode(Some("stalwart"), false),
            Ok(BootMode::StalwartJmap)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-multi"), false),
            Ok(BootMode::StalwartMulti)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-imap"), false),
            Ok(BootMode::StalwartImap)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-linked"), false),
            Ok(BootMode::StalwartLinked)
        );
    }

    /// Only an explicit request opens the developer's own mailbox.
    #[test]
    fn the_stored_accounts_need_asking_for() {
        assert_eq!(resolve_boot_mode(None, false), Ok(BootMode::Accounts));
        assert_eq!(
            resolve_boot_mode(Some("personal"), false),
            Ok(BootMode::Accounts)
        );
    }

    /// `boot.sh` offers every mode on every platform, so a fixture this client has not implemented
    /// arrives here in normal use. Answering it with the stored accounts shows the operator their
    /// real mail under the impression it is a harness seeded with nothing.
    #[test]
    fn an_unimplemented_fixture_refuses_instead_of_opening_real_accounts() {
        let refusal = resolve_boot_mode(Some("stalwart-quad"), false)
            .expect_err("an unimplemented fixture must not resolve to a boot mode");
        assert!(refusal.contains("stalwart-quad"), "{refusal}");
        assert!(refusal.contains("stalwart-multi"), "{refusal}");
    }

    #[test]
    fn showcase_outranks_every_dev_account_including_personal() {
        assert_eq!(resolve_boot_mode(None, true), Ok(BootMode::Showcase));
        assert_eq!(
            resolve_boot_mode(Some("stalwart"), true),
            Ok(BootMode::Showcase)
        );
        // The one that matters: a capture run must never open the developer's real accounts.
        assert_eq!(
            resolve_boot_mode(Some("personal"), true),
            Ok(BootMode::Showcase)
        );
    }
}
