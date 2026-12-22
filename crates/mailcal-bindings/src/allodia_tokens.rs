//! The access token every call to the account service is made with.
//!
//! What a device keeps between launches is a refresh token, in the host's secure store beside the
//! mail accounts; what a request needs is an access token that lives about an hour. This is the
//! piece in between, and it holds one for the process rather than minting one per call: a sync
//! pass makes several requests, and paying a token round trip for each would triple the time
//! somebody is waiting.
//!
//! **A rotation is stored before the token it came with is used.** The service may hand back a
//! replacement refresh token, and the one it replaced is spent the moment the response is written.
//! A replacement that reaches no store is a grant the next launch cannot present, and against a
//! server that treats a replayed refresh token as theft, presenting the old one revokes the whole
//! grant rather than merely failing. `credential_store` carries the long version.

use std::{
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use allodia_license::Refresher;
use mailcal_oauth::TokenSet;
use time::{Duration, OffsetDateTime};

use crate::{AllodiaGrantHealth, MailcalApp, MailcalError, allodia::ACCOUNT_ID};

/// How long before expiry a token is treated as spent.
///
/// The same margin the mail providers use, and for the same reason: a token handed out with
/// seconds left dies mid-request, and the failure that follows names the request rather than
/// the token.
const REFRESH_SKEW: Duration = Duration::minutes(5);

/// What this process is holding, and what it needs to mint one.
#[derive(Debug, Default)]
pub(crate) struct Tokens {
    /// The discovered client, built once. Discovery is two requests whose answer does not
    /// change between them.
    refresher: tokio::sync::OnceCell<Arc<Refresher>>,
    /// The access token in hand, until it is near expiry.
    access: Mutex<Option<TokenSet>>,
    /// How many callers are inside the refresh path at this instant.
    ///
    /// Kept only so the log can say that two of them were, which is the one thing a report of a
    /// refused grant cannot otherwise establish: a refusal reads identically whether the sign-in
    /// is genuinely dead or whether this device raced itself and presented a token it had already
    /// spent a moment earlier.
    asking: AtomicUsize,
    /// Serialises the refresh, so one grant is never presented twice.
    ///
    /// Async, because it is deliberately held across the network round trip; `access` never
    /// is.
    refreshing: tokio::sync::Mutex<()>,
    /// How often the sign-in was replaced or ended, changed under `access`: a token minted for an
    /// earlier one is not held for the next.
    replaced: AtomicUsize,
}

/// An access token, and which sign-in it is of. It outlives that sign-in by up to an hour, and the
/// service refuses it from the moment another replaces it.
pub(crate) struct Access {
    pub(crate) token: String,
    pub(crate) sign_in: SignInCount,
}

/// How often the sign-in had been replaced or ended when this one was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SignInCount(usize);

impl Tokens {
    /// The token in hand, if it will still be live when it arrives.
    fn live(&self, now: OffsetDateTime) -> Option<Access> {
        let access = self.access.lock().expect("allodia token lock");
        access
            .as_ref()
            .filter(|tokens| !tokens.is_expired(now, REFRESH_SKEW))
            .map(|tokens| Access {
                token: tokens.access_token.expose().to_owned(),
                sign_in: self.sign_in(),
            })
    }

    /// The sign-in there is now.
    pub(crate) fn sign_in(&self) -> SignInCount {
        SignInCount(self.replaced.load(Ordering::SeqCst))
    }

    /// Runs `note` if `sign_in` is still the one there is, and has none replace it meanwhile.
    fn while_current(&self, sign_in: SignInCount, note: impl FnOnce()) -> bool {
        let _access = self.access.lock().expect("allodia token lock");
        let current = self.sign_in() == sign_in;
        if current {
            note();
        }
        current
    }

    /// Holds `tokens` as if they had been minted, for a test that must not reach the service.
    #[cfg(test)]
    pub(crate) fn hold(&self, tokens: TokenSet) {
        *self.access.lock().expect("allodia token lock") = Some(tokens);
    }

    /// The token in hand now, for a test.
    #[cfg(test)]
    pub(crate) fn held(&self) -> Option<String> {
        self.live(OffsetDateTime::now_utc())
            .map(|access| access.token)
    }

    /// Note that a caller has entered the refresh path, and how many are now in it.
    ///
    /// The returned guard leaves the count correct on every exit, including the `?` that a refusal
    /// takes.
    fn asking(&self) -> (Asking<'_>, usize) {
        let count = self.asking.fetch_add(1, Ordering::SeqCst) + 1;
        (Asking(&self.asking), count)
    }

    /// Mint an access token, with at most one refresh in flight for this process.
    ///
    /// ⚠️ **The re-check inside the gate is the load-bearing half, not a fast path.** A caller that
    /// merely waited its turn and then refreshed anyway would present the refresh token the winner
    /// has already spent, and a rotating service answers `invalid_grant`. What that looks like is a
    /// device that has just signed in being told, a fraction of a second later, that it is signed
    /// out: signing in is what reaches this, because storing the new grant drops the held token and
    /// every subsystem asks for one at the same instant.
    async fn minted<F, Fut>(&self, reason: &str, refresh: F) -> Result<Access, MailcalError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<TokenSet, MailcalError>>,
    {
        let _gate = self.refreshing.lock().await;
        if let Some(access) = self.live(OffsetDateTime::now_utc()) {
            log::info!("allodia: {reason} waited for another caller's refresh");
            return Ok(access);
        }
        let sign_in = self.sign_in();
        let minted = refresh().await?;
        let token = minted.access_token.expose().to_owned();
        let mut access = self.access.lock().expect("allodia token lock");
        if self.sign_in() == sign_in {
            *access = Some(minted);
        }
        Ok(Access { token, sign_in })
    }

    /// Drop what is held, because the service refused it.
    fn forget(&self) {
        *self.access.lock().expect("allodia token lock") = None;
    }

    /// Drop what is held and what is being minted, because the grant they come from is gone.
    pub(crate) fn grant_replaced(&self) {
        let mut access = self.access.lock().expect("allodia token lock");
        self.replaced.fetch_add(1, Ordering::SeqCst);
        *access = None;
    }
}

/// Holds the refresh path's occupancy count up for as long as a caller is in it.
struct Asking<'a>(&'a AtomicUsize);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl MailcalApp {
    /// An access token for the account service, minting one if what is held has run out.
    ///
    /// **Blocking**: it can make up to three round trips (discovery, twice, and the refresh).
    /// Every caller is already a blocking FFI method a host runs off its main thread.
    ///
    /// # Errors
    ///
    /// [`MailcalError::Config`] when nobody is signed in: a caller that reached here without
    /// checking has a wiring bug, not a person to tell. [`MailcalError::Connect`] when the
    /// service could not be reached or refused the grant; the second is a sign-in that has to
    /// be made again, and is reported rather than acted on, because a service having a bad
    /// afternoon must not sign anybody out.
    ///
    /// `reason` names what the token is for, in the words the person would use for it, and appears
    /// in the log beside the number of callers asking at once.
    pub(crate) fn allodia_access_token(&self, reason: &str) -> Result<Access, MailcalError> {
        let now = OffsetDateTime::now_utc();
        if let Some(access) = self.allodia_tokens.live(now) {
            return Ok(access);
        }
        let (_asking, asking) = self.allodia_tokens.asking();
        // Built outside the gate: discovery has a `OnceCell` of its own, and holding the refresh
        // gate across it would serialise the one part that is already shared.
        let refresher = self.allodia_refresher()?;
        self.runtime.block_on(|| {
            self.allodia_tokens.minted(reason, || async {
                let now = OffsetDateTime::now_utc();
                // Read inside the gate rather than on the way in: a caller that waited must present
                // what the winner stored, never the token it saw before the winner rotated it.
                let refresh_token = {
                    let signed_in = self.allodia.lock().expect("allodia account lock");
                    let stored = signed_in.as_ref().ok_or_else(|| {
                        MailcalError::Config("no Allodia account is signed in".to_owned())
                    })?;
                    stored.refresh_token.clone()
                };
                log::info!(
                    "allodia: the access token has run out; refreshing the grant for {reason} \
                     ({asking} asking at once)"
                );
                let minted = refresher
                    .refresh(&refresh_token, now)
                    .await
                    .map_err(|error| {
                        // Whether this says anything about the grant, and what. A refusal the
                        // service gave is evidence; anything else is a bad
                        // afternoon and must change nothing.
                        if let allodia_license::SignInError::OAuth(oauth) = &error
                            && let Some(health) = AllodiaGrantHealth::from_refusal(oauth.refusal())
                        {
                            self.note_refused_allodia_grant(&refresh_token, health);
                        }
                        log::warn!("allodia: the grant could not be refreshed; {error}");
                        MailcalError::Connect(error.to_string())
                    })?;

                // A refresh that worked is the strongest evidence there is that the sign-in is
                // alive, and the response may also name a scope set narrower than this build
                // wants: the state a person is in after a scope is added. Both are recorded here
                // rather than guessed at the point some feature fails. Inside the gate, so the
                // rotation reaches the store before the next caller can read it.
                self.record_allodia_grant_scopes(&refresh_token, &minted);
                if let Some(rotated) = &minted.refresh_token {
                    self.store_rotated_allodia_grant(&refresh_token, rotated.expose());
                }
                Ok(minted)
            })
        })
    }

    /// The discovered client, built on first use and kept for the process.
    fn allodia_refresher(&self) -> Result<Arc<Refresher>, MailcalError> {
        let built = self.runtime.block_on(|| {
            self.allodia_tokens
                .refresher
                .get_or_try_init(|| async { Refresher::discover().await.map(Arc::new) })
        });
        let refresher = built.cloned().map_err(|error| {
            log::warn!("allodia: the account service's metadata could not be read; {error}");
            MailcalError::Connect(error.to_string())
        })?;
        // Discovery has just run (or ran earlier this process), so the current sign-out endpoint is
        // in hand for free. Spend it while we have it.
        self.adopt_discovered_end_session(refresher.end_session_endpoint());
        Ok(refresher)
    }

    /// Take the sign-out endpoint discovery reports, when it differs from the stored one.
    ///
    /// The stored grant carries this endpoint so a sign-out can erase first and touch no network:
    /// one that had to discover before it could erase would be a sign-out that fails offline. The
    /// price of that is a copy written once, at sign-in, and staleness in it is not theoretical.
    /// Moving the account service to another host stranded every existing grant on the old host's
    /// endpoint, so signing out asked a service that no longer held the session to end it, and the
    /// one it did hold stayed open.
    ///
    /// Discovery already runs once per launch to build the refresher above, which makes the fresh
    /// answer free at exactly the moment somebody is using the account. Adopting it here is what
    /// turns that stored copy from wrong-forever into wrong-until-the-next-launch.
    ///
    /// Deliberately **not** a sign-out-time discovery. That would be exact, and it would also mean
    /// a sign-out on a plane either blocks on a network round trip or has to explain itself; this
    /// keeps sign-out offline and instant and settles for one launch of lag.
    ///
    /// Best-effort and quiet, like the rotation below: a convenience for a later sign-out, never
    /// something a token mint may fail on.
    fn adopt_discovered_end_session(&self, discovered: Option<&str>) {
        let moved = {
            let mut signed_in = self.allodia.lock().expect("allodia account lock");
            let Some(stored) = signed_in.as_mut() else {
                // Nobody signed in: there is no grant to keep current, and writing one would
                // invent an account.
                return;
            };
            if stored.end_session_endpoint.as_deref() == discovered {
                false
            } else {
                stored.end_session_endpoint = discovered.map(str::to_owned);
                true
            }
        };
        // Same rule as the scope set above: a store write per refresh is a keychain prompt's worth
        // of noise on some hosts, for a value that changes about once in the life of a service.
        if moved {
            log::info!(
                "allodia: the service's sign-out endpoint has moved; adopting what discovery reports"
            );
            self.persist_allodia_grant();
        }
    }

    /// Throw away the access token held for the process, because the service refused it.
    ///
    /// Replacing or ending the sign-in is [`Tokens::grant_replaced`]: the token is cached until it
    /// is near expiry, about an hour, and the service refuses one whose grant was superseded.
    /// Presented all the same, it reads as being signed out a fraction of a second after signing
    /// in.
    pub(crate) fn forget_allodia_access_token(&self) {
        self.allodia_tokens.forget();
    }

    /// Record what this device now knows about its sign-in.
    ///
    /// Idempotent and quiet when nothing changed: the log line is what a support session reads to
    /// see when a person's grant stopped being usable, and repeating it every refresh would bury
    /// the moment it happened.
    pub(crate) fn note_allodia_health(&self, health: AllodiaGrantHealth) {
        let banner_moved = self.hold_allodia_health(health);
        self.allodia_banner_moved(banner_moved);
    }

    /// [`Self::note_allodia_health`] for what an answer to `sign_in` says; `false`, and nothing
    /// recorded, when another sign-in has replaced it since.
    pub(crate) fn note_allodia_health_of(
        &self,
        sign_in: SignInCount,
        health: AllodiaGrantHealth,
    ) -> bool {
        let mut banner_moved = false;
        let current = self.allodia_tokens.while_current(sign_in, || {
            banner_moved = self.hold_allodia_health(health);
        });
        self.allodia_banner_moved(banner_moved);
        current
    }

    /// Records that the service refused the sign-in that presented `presented`, unless another
    /// has replaced it since.
    fn note_refused_allodia_grant(&self, presented: &str, health: AllodiaGrantHealth) {
        let banner_moved = {
            let signed_in = self.allodia.lock().expect("allodia account lock");
            signed_in
                .as_ref()
                .is_some_and(|stored| stored.refresh_token == presented)
                && self.hold_allodia_health(health)
        };
        self.allodia_banner_moved(banner_moved);
    }

    /// Takes `health` over; whether the banner is raised or taken down by it.
    fn hold_allodia_health(&self, health: AllodiaGrantHealth) -> bool {
        let mut held = self.allodia_health.lock().expect("allodia health lock");
        if *held == health {
            return false;
        }
        // Never who: a log line describes the user's mail and names no address
        // (`docs/logging.md`).
        match health {
            AllodiaGrantHealth::Ok => log::info!("allodia: the sign-in is usable again"),
            AllodiaGrantHealth::NeedsReauth => log::warn!(
                "allodia: the stored sign-in predates a permission this build needs; the account \
                 list stays put until the person signs in again"
            ),
            AllodiaGrantHealth::SignedOut => log::warn!(
                "allodia: the account service REFUSED the stored sign-in; it was revoked here or \
                 the account was removed elsewhere"
            ),
        }
        let banner_moved =
            (*held == AllodiaGrantHealth::SignedOut) != (health == AllodiaGrantHealth::SignedOut);
        *held = health;
        banner_moved
    }

    fn allodia_banner_moved(&self, banner_moved: bool) {
        // The connectivity snapshot carries the refusal as a banner, so the host is told to read
        // it again whenever it is raised or taken down.
        // The Allodia account's card draws the refusal too, and the writing assistant's relay
        // asks for a sign-in while it stands, and is not offered.
        if banner_moved {
            self.app.signal_connectivity();
            self.app.allodia_changed();
            self.app.ai_relay_changed();
            self.publish_ai_entitlement();
        }
    }

    /// Whose sign-in the service refused, for the banner, or `None`.
    pub(crate) fn allodia_refused_address(&self) -> Option<String> {
        if self.allodia_health() != AllodiaGrantHealth::SignedOut {
            return None;
        }
        self.allodia
            .lock()
            .expect("allodia account lock")
            .as_ref()
            .map(|stored| stored.email.clone())
    }

    /// What this device knows about its Allodia sign-in.
    pub(crate) fn allodia_health(&self) -> AllodiaGrantHealth {
        *self.allodia_health.lock().expect("allodia health lock")
    }

    /// Store the scope set the refresh of `presented` named, and read the health off it.
    ///
    /// A refresh that names none leaves the stored set as it is (`GrantedScopes::from_refresh`
    /// holds that rule), and so does one of a sign-in that has been replaced. Persisting it is what
    /// makes the next launch's check local instead of a round trip that fails.
    fn record_allodia_grant_scopes(&self, presented: &str, minted: &TokenSet) {
        let Some(granted) = mailcal_oauth::GrantedScopes::from_refresh(&minted.scope) else {
            return;
        };
        let (changed, banner_moved) = {
            let mut signed_in = self.allodia.lock().expect("allodia account lock");
            let Some(stored) = signed_in
                .as_mut()
                .filter(|stored| stored.refresh_token == presented)
            else {
                return;
            };
            let changed = !stored
                .granted_scopes
                .as_deref()
                .is_some_and(|held| granted.same_as(held));
            stored.granted_scopes = Some(granted.as_slice().to_vec());
            let health = crate::allodia_health::health_from_scopes(stored.granted_scopes.as_ref());
            let banner_moved = health.is_some_and(|health| self.hold_allodia_health(health));
            (changed, banner_moved)
        };
        self.allodia_banner_moved(banner_moved);
        // Written back only when it actually moved. A store write per refresh is a keychain
        // prompt's worth of noise on some hosts, for a value that changes about once a release.
        if changed {
            self.persist_allodia_grant();
            self.app.ai_relay_changed();
        }
    }

    /// Record the refresh token that replaces `presented`, in memory and in the host's store.
    /// Nothing for a sign-in that has ended or been replaced: writing it back would resurrect it.
    ///
    /// Nothing is returned and nothing is rolled back, because there is nothing to roll back
    /// to: the token this replaces is already spent, and the session carries on from the one
    /// in hand. A store that refused is offered it again until it takes it.
    fn store_rotated_allodia_grant(&self, presented: &str, rotated: &str) {
        {
            let mut signed_in = self.allodia.lock().expect("allodia account lock");
            let Some(stored) = signed_in
                .as_mut()
                .filter(|stored| stored.refresh_token == presented)
            else {
                log::info!("allodia: a sign-in no longer used was renewed; nothing was changed");
                return;
            };
            rotated.clone_into(&mut stored.refresh_token);
        }
        match self.store_allodia_grant() {
            Ok(_) => log::info!("allodia: the rotated grant is stored"),
            Err(_) if self.credential_store.refused_before(ACCOUNT_ID) => {}
            Err(error) => log::error!(
                "allodia: the renewed sign-in could not be stored ({error}). {}; if the app closes \
                 before that works, signing in again is needed",
                self.credential_store.tried_again(ACCOUNT_ID),
            ),
        }
    }

    /// Write the stored grant back as it now stands.
    ///
    /// Best-effort, like the rotation above: what is in memory is what this session uses, and a
    /// store that refused costs the next launch a re-read it can survive: the scope set goes back
    /// to not-known, which withholds nothing.
    fn persist_allodia_grant(&self) {
        if let Err(error) = self.store_allodia_grant() {
            log::warn!("allodia: the grant's permissions could not be stored; {error}");
        }
    }

    /// Stores the grant in memory; nothing while nobody is signed in.
    fn store_allodia_grant(&self) -> Result<bool, MailcalError> {
        self.credential_store.store(ACCOUNT_ID, || {
            let signed_in = self.allodia.lock().expect("allodia account lock");
            signed_in
                .as_ref()
                .map(|stored| stored.to_toml().map_err(|err| err.to_string()))
        })
    }
}

#[cfg(test)]
#[path = "allodia_tokens_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "allodia_late_tests.rs"]
mod late_tests;
