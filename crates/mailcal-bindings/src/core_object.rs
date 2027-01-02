//! The object every client holds: the state its methods, spread over this crate, work on.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use engine_api::Provider;
use mailcal_app::App;

#[cfg(feature = "allodia-license")]
use crate::{AllodiaGrantHealth, allodia_entitlement, allodia_tokens};
use crate::{
    McpHost, Platform, SharedRegistry, account_registry, account_work, agent_ui, allodia,
    allodia_devices, background::BackgroundManager, composer_file_list, credential_store,
    dav_rediscovery, notices, retry, runtime,
};

/// The FFI entry point: owns the app and an internal runtime. `dispatch` schedules
/// work and returns at once (native never awaits Rust); the app later notifies the
/// observer, and the host pulls the snapshot.
#[derive(uniffi::Object)]
pub struct MailcalApp {
    pub(crate) runtime: runtime::FfiRuntime,
    pub(crate) app: Arc<App<Box<dyn Provider>>>,
    /// The stored accounts that could not be read or connected at launch, account-prefixed;
    /// their count is the `AccountsSkipped` notice.
    pub(crate) account_connect_errors: Mutex<Vec<String>>,
    /// When each notice was first raised, and which were dismissed or reported as failed; see
    /// [`notices`].
    pub(crate) notice_book: Mutex<notices::NoticeBook>,
    /// The newer version of the app the host reported (`NoticeIntent::ReportUpdate`).
    pub(crate) waiting_update: Mutex<Option<crate::WaitingUpdate>>,
    /// Each connected account's config, keyed by account id; shared with the on-demand
    /// [`HostConnector`] and re-read when a sync-depth change reconnects an account's providers.
    pub(crate) registry: SharedRegistry,
    /// Lets go of what this core opened for its accounts once it is gone.
    pub(crate) _in_use: account_registry::InUse,
    /// The per-account background sync runtime: standing IMAP `IDLE` watches (push) and
    /// poll timers, (re)started from the core's sync-settings snapshot whenever an account
    /// is added or its sync behaviour changes. Behind an [`Arc`] so a reconnect task can restart
    /// a recovered account's watches/poll off the runtime (see [`MailcalApp::retry_connections`]).
    pub(crate) background: Arc<BackgroundManager>,
    /// The local MCP (AI assistant access) server. Off until the user turns it on **and** a host
    /// has set an endpoint; `apply` is abort-then-respawn, exactly like [`BackgroundManager`], so
    /// a settings change takes effect without a restart. A host that never calls
    /// [`MailcalApp::set_mcp_host`] can never listen, which is how iOS and Android are
    /// excluded, by construction rather than by a check.
    pub(crate) mcp: Arc<mailcal_mcp::McpServer>,
    /// Where the MCP server listens and how its relay starts, as the host set them. `None` on a
    /// platform that set none. Behind a `Mutex` because it arrives after construction.
    pub(crate) mcp_host: Mutex<Option<McpHost>>,
    /// The host's composer port, so an assistant's `create_draft` opens a prefilled, unsent
    /// draft in the app's own composer. Empty until a client installs one; a client that never
    /// does simply reports that it has no composer.
    pub(crate) agent_ui: agent_ui::AgentUiSlot,
    /// The access token the account service is called with, and what is needed to mint one. Empty
    /// until something asks. A build with no Allodia registration has no grant to refresh and no
    /// service to refresh it against, so it carries no field either.
    #[cfg(feature = "allodia-license")]
    pub(crate) allodia_tokens: allodia_tokens::Tokens,
    /// What this device has learned about its Allodia sign-in; see [`AllodiaGrantHealth`].
    /// Recorded only from evidence (a refusal the service gave, a scope set it issued): a pass
    /// that reached nothing leaves it alone, so an outage signs nobody out. Reset to `Ok` by a
    /// sign-in and by any call that succeeds.
    #[cfg(feature = "allodia-license")]
    pub(crate) allodia_health: Mutex<AllodiaGrantHealth>,
    /// Store purchases this process has not yet had granted; see [`allodia_license::Ledger`].
    /// Nothing in it is written down and nothing needs to be: the store is the durable copy.
    #[cfg(feature = "allodia-license")]
    pub(crate) allodia_purchases: Mutex<allodia_license::Ledger>,
    /// The entitlement this device last read; see [`allodia_entitlement`].
    #[cfg(feature = "allodia-license")]
    pub(crate) allodia_entitlement: allodia_entitlement::EntitlementState,
    /// What this device has synced with the account service; see [`crate::allodia_devices`].
    pub(crate) allodia_sync: allodia_devices::Devices,
    /// The signed-in **Allodia account**, restored from the host's store at boot and replaced by a
    /// sign-in. `None` when nobody is signed in, which is every build from source and every
    /// install that has not asked.
    ///
    /// Not an account in the mail sense: it has no mailbox, is in no switcher and syncs nothing.
    /// What it holds is the grant that lets the app ask Allodia's own service what this person is
    /// entitled to: so it sits beside the account list rather than in it. See [`crate::allodia`].
    pub(crate) allodia: Mutex<Option<allodia::StoredAccount>>,
    /// The host's OS-secure-store writer, supplied **at construction** and shared with the token
    /// sink so a rotated refresh token is re-persisted. One store serves all three OAuth
    /// families; it can never be absent, which is the point; see
    /// [`credential_store`](crate::credential_store) for what an absent one cost.
    pub(crate) credential_store: Arc<credential_store::CredentialWrites>,
    /// Ids of accounts that have **no live providers** this session: a boot connect that failed
    /// (kept as a placeholder so it still lists, badged unreachable), or a reconnect that met an
    /// outage. A Refresh or return-to-online drains this and re-runs the full connect for each
    /// ([`MailcalApp::retry_connections`]). An account whose sign-in the server refused is never
    /// here: it waits for a replaced credential, which dials it directly.
    pub(crate) disconnected: Arc<Mutex<HashSet<String>>>,
    /// Ids being dialled again right now, so a second Refresh or a return to online while one
    /// is still under way does not start another dial of the same account; each carries whether
    /// a dial was asked for it meanwhile ([`MailcalApp::retry_connections`]).
    pub(crate) redialling: retry::Redialling,
    /// What each account's page has running, and what its last change came to.
    pub(crate) account_work: Arc<account_work::AccountWork>,
    /// The files attached to each open composition; see [`composer_file_list`].
    pub(crate) composer_files: composer_file_list::ComposerFileLists,
    /// The device's display zone (resolved at construction), used as the `Prefer:
    /// outlook.timezone` a reconnecting Microsoft account rebinds its Graph calendar provider
    /// with: so a recurring series expands DST-correctly. Fixed for the app's lifetime; the
    /// user's *chosen* display zone re-projects the agenda in the view-model, this only anchors
    /// the Graph read (one display zone per provider, per the engine's documented limitation).
    pub(crate) device_zone: engine_api::TimeZoneId,
    /// The platform the host reported at construction, which names the app password a Nextcloud
    /// sign-in obtains. `None` for a build that reported none: the in-memory and showcase boots.
    pub(crate) platform: Option<Platform>,
    /// What looking again for a calendar or address-book server that stopped answering needs.
    pub(crate) rediscovery: dav_rediscovery::Rediscovery,
    /// Whether this app was built by [`MailcalApp::new_showcase`]: the seeded, offline
    /// screenshot dataset.
    ///
    /// Read by exactly one thing: [`MailcalApp::detect_account_settings`], the only FFI call that
    /// would otherwise reach the network from a showcase build. Detection is a network
    /// operation, so without this a screenshot would show a spinner or whatever the developer's
    /// own DNS answered, which is neither deterministic nor safe to publish.
    ///
    /// A flag rather than a reserved domain: a build that has not opted into the showcase
    /// behaves identically for every address.
    pub(crate) showcase: bool,
}

impl Drop for MailcalApp {
    /// Waits for the renewals under way, which end with the runtime, and offers once more what the
    /// host's store refused: nothing does so after this. A store that does not answer may hold a
    /// task of the runtime too, so one bound is that of all three.
    fn drop(&mut self) {
        let finish = |until| self.finish_renewals(until);
        let until = self.credential_store.store_refused_at_the_end(finish);
        self.runtime.shut_down_by(until);
    }
}
