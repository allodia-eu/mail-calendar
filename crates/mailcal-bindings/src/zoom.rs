//! Zoom accounts connected for video meetings alone (`docs/conferencing.md` rule 17): the grants
//! kept for them, connecting one once its sign-in completes, and Disconnect. The sign-in itself
//! is a browser sign-in the core holds, run by `app_zoom_sign_in.rs` (`docs/waiting.md`).
//!
//! Zoom's public client is PKCE alone, and it returns to the client's loopback address at its
//! `/zoom` path on every platform (`docs/provider-oauth.md`, "Zoom").
//!
//! Each grant is an entry in the host's secure store under the account's id, written through the
//! one port every credential takes ([`crate::credential_store`]), as the Allodia grant is. It
//! comes back at launch among the stored configs, and boot takes it out before any mail parser
//! sees it ([`take_stored`]).

use std::sync::Arc;

use async_trait::async_trait;
use engine_api::AccountId;
use mailcal_account::{Secret, SignInCredential, SignInNumber, TokenSink, ZoomConfig};
use mailcal_oauth::{GrantedScopes, OAuthClient, OAuthProviderConfig};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::{
    MailcalApp, MailcalError,
    account_page::browser::{Began, Pending},
    account_registry::ZoomGrant,
    account_work::AccountWork,
    credential_store::CredentialWrites,
};

/// What the browser sign-in out names as its account while it connects a Zoom account: the
/// account has no id until Zoom has said whose it is.
pub(crate) const SIGN_IN: &str = "zoom-sign-in";

/// The path Zoom returns to, which its app registers.
const REDIRECT_PATH: &str = "/zoom";

#[derive(Serialize, Deserialize)]
struct PendingZoomLogin {
    client_id: String,
    redirect_uri: String,
    state: String,
    verifier: String,
}

/// `loopback` at Zoom's path, or `None` for an address that is not a loopback one: Zoom's public
/// client returns nowhere else.
fn zoom_redirect(loopback: &str) -> Option<String> {
    let mut url = url::Url::parse(loopback).ok()?;
    let loopback_host = match url.host()? {
        url::Host::Ipv4(ip) => ip.is_loopback(),
        url::Host::Ipv6(ip) => ip.is_loopback(),
        url::Host::Domain(name) => name == "localhost",
    };
    if url.scheme() != "http" || !loopback_host {
        return None;
    }
    url.set_path(REDIRECT_PATH);
    url.set_query(None);
    url.set_fragment(None);
    Some(url.into())
}

/// Starts a Zoom sign-in returning to the client's loopback address `redirect_uri`.
pub(crate) fn begin(redirect_uri: &str) -> Result<Began, MailcalError> {
    let client_id = mailcal_oauth::credentials::zoom_client_id()
        .ok_or_else(|| MailcalError::Config("this build carries no Zoom sign-in".to_owned()))?;
    let redirect_uri = zoom_redirect(redirect_uri).ok_or_else(|| {
        MailcalError::Config("Zoom returns only to a loopback address".to_owned())
    })?;
    let client = OAuthClient::new(OAuthProviderConfig::zoom(&client_id, &redirect_uri))
        .map_err(|err| MailcalError::Config(err.to_string()))?;
    let request = client.begin(None);
    let pending = serde_json::to_string(&PendingZoomLogin {
        client_id,
        redirect_uri: redirect_uri.clone(),
        state: request.state,
        verifier: request.pkce.verifier().to_owned(),
    })
    .map_err(|err| MailcalError::Config(err.to_string()))?;
    Ok(Began {
        pending: Pending::Zoom(pending),
        url: request.authorization_url,
        redirect_uri: Some(redirect_uri),
        unreached: Vec::new(),
    })
}

/// A completed exchange: the grant to keep, and the access token just issued with its expiry.
struct Authorized {
    config: ZoomConfig,
    access_token: String,
    expires_at: OffsetDateTime,
}

/// Checks the redirect, exchanges the code and asks Zoom whose account it is.
async fn authorize(
    pending: &str,
    callback_url: &str,
    now: OffsetDateTime,
) -> Result<Authorized, MailcalError> {
    let pending: PendingZoomLogin =
        serde_json::from_str(pending).map_err(|err| MailcalError::Config(err.to_string()))?;
    let provider = OAuthProviderConfig::zoom(&pending.client_id, &pending.redirect_uri);
    let client = OAuthClient::new(provider).map_err(|err| MailcalError::Config(err.to_string()))?;
    let tokens = client
        .complete(callback_url, &pending.state, &pending.verifier, now)
        .await
        .map_err(|err| crate::error::exchange_error(&err))?;
    let refresh_token = tokens
        .refresh_token
        .ok_or_else(|| MailcalError::Connect("Zoom issued no refresh token".to_owned()))?;
    let access_token = tokens.access_token.expose().to_owned();
    let email = mailcal_account::fetch_zoom_address(&access_token)
        .await
        .map_err(|err| MailcalError::Connect(err.to_string()))?;
    Ok(Authorized {
        config: ZoomConfig {
            email,
            client_id: pending.client_id,
            redirect_uri: pending.redirect_uri,
            refresh_token: Secret::new(refresh_token.expose().to_owned()),
            sign_in_ended: false,
        },
        access_token,
        expires_at: tokens.expires_at,
    })
}

/// Takes every Zoom grant out of the host's stored configs, leaving the rest. Called at launch,
/// unconditionally, for the reason `allodia::take_stored` is.
pub(crate) fn take_stored(configs: &mut Vec<String>) -> Vec<ZoomConfig> {
    let mut found = Vec::new();
    configs.retain(|config| match mailcal_account::load_zoom_str(config) {
        Ok(zoom) => {
            found.push(zoom);
            false
        }
        Err(_) => true,
    });
    found
}

/// Whether a stored entry is a Zoom grant.
pub(crate) fn is_zoom_config(config: &str) -> bool {
    mailcal_account::load_zoom_str(config).is_ok()
}

/// Keeps one Zoom sign-in current in the host's store: Zoom rotates the refresh token on every
/// refresh, and the superseded one no longer works. A grant Zoom refused is stored as ended, so
/// its notice stands across launches until the account is connected again.
///
/// A sign-in the account no longer has writes nothing and says nothing.
struct ZoomSink {
    store: Arc<CredentialWrites>,
    work: Arc<AccountWork>,
    /// Has the notices read again, once Zoom refused the grant.
    notices_moved: Box<dyn Fn() + Send + Sync>,
}

impl ZoomSink {
    /// Changes the grant and stores it, under the account's lock; `false` when the account has
    /// another sign-in, or none, and nothing was done.
    fn change(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        change: impl FnOnce(&mut ZoomConfig),
    ) -> Result<bool, MailcalError> {
        self.store.store(account.as_str(), || {
            let mut grants = self.store.registry().accounts().zoom();
            let grant = grants
                .get_mut(account.as_str())
                .filter(|grant| grant.credential.number() == sign_in)?;
            change(&mut grant.config);
            Some(grant.config.to_toml().map_err(|err| err.to_string()))
        })
    }
}

#[async_trait]
impl TokenSink for ZoomSink {
    async fn refresh_token_rotated(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    ) {
        let written = self.change(account, sign_in, |config| {
            config.refresh_token = Secret::new(new_refresh_token.to_owned());
        });
        let handle = mailcal_account::account_log_handle(account.as_str());
        match written {
            Ok(true) => {}
            Ok(false) => log::info!(
                "zoom: [{handle}] Zoom renewed a sign-in this account no longer uses; nothing was \
                 changed",
            ),
            Err(_) if self.store.refused_before(account.as_str()) => {}
            Err(err) => log::error!(
                "zoom: [{handle}] Zoom renewed this account's sign-in, but the new one could not \
                 be saved ({err}). {}; if the app closes before that works, the account has to be \
                 connected again",
                self.store.tried_again(account.as_str()),
            ),
        }
    }

    async fn scopes_granted(
        &self,
        _account: &AccountId,
        _sign_in: SignInNumber,
        _granted: &GrantedScopes,
    ) {
    }

    async fn sign_in_refused(&self, account: &AccountId, sign_in: SignInNumber) {
        let mut moved = false;
        let written = self.change(account, sign_in, |config| {
            config.sign_in_ended = true;
            moved = self
                .work
                .zoom
                .note_ended(account.as_str(), &config.email, true);
        });
        if let Err(err) = written {
            log::warn!(
                "zoom: [{}] Zoom ended this account's sign-in, and that could not be saved \
                 ({err}); its notice returns at the next meeting made through it",
                mailcal_account::account_log_handle(account.as_str()),
            );
        }
        if moved {
            (self.notices_moved)();
        }
    }
}

/// A Zoom sign-in ready to be the account's: everything that can fail has been built.
struct ReadyZoom {
    id: AccountId,
    config: ZoomConfig,
    credential: SignInCredential,
    meetings: Arc<dyn engine_api::MeetingService>,
}

impl MailcalApp {
    /// Completes a Zoom sign-in from its `pending` handle and the redirect the browser came back
    /// to: exchanges the code, asks Zoom whose account it is, stores the grant and offers its
    /// meetings on every writable calendar. Signing in to an account already connected replaces
    /// its grant. Nothing is stored or connected when it fails.
    pub(crate) fn connect_signed_in_zoom(
        &self,
        pending: &str,
        callback_url: &str,
    ) -> Result<(), MailcalError> {
        let now = OffsetDateTime::now_utc();
        let authorized = self
            .runtime
            .block_on(|| authorize(pending, callback_url, now))?;
        let issued = (authorized.access_token, authorized.expires_at);
        self.keep_zoom_sign_in(&authorized.config, Some(issued))
    }

    /// Stores the sign-in `config` is the grant of and connects it, in place of the one its
    /// account had. Nothing is connected when the host's store refused it.
    fn keep_zoom_sign_in(
        &self,
        config: &ZoomConfig,
        issued: Option<(String, OffsetDateTime)>,
    ) -> Result<(), MailcalError> {
        let credential = SignInCredential::new(config.refresh_token.expose().to_owned());
        let ready = self.ready_zoom(config.clone(), credential, issued)?;
        let document = config
            .to_toml()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        let moved = self
            .credential_store
            .store_new(ready.id.as_str(), document, || self.adopt_zoom(&ready))?;
        log::info!(
            "zoom: [{}] connected for video meetings",
            mailcal_account::account_log_handle(ready.id.as_str())
        );
        self.offer_zoom(ready, moved);
        Ok(())
    }

    /// Connects the Zoom account `config` is the stored grant of, with the grant as another core
    /// of this process has it when one does.
    fn connect_stored_zoom(&self, config: ZoomConfig) -> Result<(), MailcalError> {
        let id = config
            .account_id()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        let (ready, moved) = self.registry.accounts().writing(id.as_str(), || {
            let held = self
                .registry
                .accounts()
                .zoom()
                .get(id.as_str())
                .map(|grant| (grant.config.clone(), grant.credential.clone()));
            let (config, credential) = held.unwrap_or_else(|| {
                let token = config.refresh_token.expose().to_owned();
                (config, SignInCredential::new(token))
            });
            let ready = self.ready_zoom(config, credential, None)?;
            let moved = self.adopt_zoom(&ready);
            Ok::<_, MailcalError>((ready, moved))
        })?;
        self.offer_zoom(ready, moved);
        Ok(())
    }

    /// Builds what `config`'s account is used through, refreshing through a token source built
    /// here. It is not the account's yet: that is [`Self::adopt_zoom`].
    fn ready_zoom(
        &self,
        config: ZoomConfig,
        credential: SignInCredential,
        issued: Option<(String, OffsetDateTime)>,
    ) -> Result<ReadyZoom, MailcalError> {
        let id = config
            .account_id()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        let tokens = mailcal_account::zoom_token_source(
            &config,
            Some(Arc::new(self.zoom_sink())),
            Some(credential.clone()),
        )
        .map_err(|err| MailcalError::Connect(err.to_string()))?;
        if let Some((access_token, expires_at)) = issued {
            tokens.seed_access_token(access_token, expires_at);
        }
        let meetings = mailcal_account::zoom_meetings(tokens)
            .map_err(|err| MailcalError::Connect(err.to_string()))?;
        Ok(ReadyZoom {
            id,
            config,
            credential,
            meetings,
        })
    }

    fn zoom_sink(&self) -> ZoomSink {
        // Weak: the app holds the meetings, their token source holds this, and this holds the
        // stored accounts, which would then never leave memory.
        let app = Arc::downgrade(&self.app);
        ZoomSink {
            store: Arc::clone(&self.credential_store),
            work: Arc::clone(&self.account_work),
            notices_moved: Box::new(move || {
                if let Some(app) = app.upgrade() {
                    app.signal_notices();
                }
            }),
        }
    }

    /// Makes `ready` the sign-in its account has; whether the notices moved.
    fn adopt_zoom(&self, ready: &ReadyZoom) -> bool {
        let grant = ZoomGrant {
            config: ready.config.clone(),
            credential: ready.credential.clone(),
        };
        self.registry
            .accounts()
            .zoom()
            .insert(ready.id.as_str().to_owned(), grant);
        self.account_work.zoom.note_ended(
            ready.id.as_str(),
            &ready.config.email,
            ready.config.sign_in_ended,
        )
    }

    /// The sign-in the Zoom account `account` has, or `None`.
    fn zoom_sign_in(&self, account: &str) -> Option<SignInNumber> {
        let grants = self.registry.accounts().zoom();
        grants.get(account).map(|grant| grant.credential.number())
    }

    /// Offers `ready`'s meetings, unless its account was disconnected or signed in again since.
    fn offer_zoom(&self, ready: ReadyZoom, notices_moved: bool) {
        if notices_moved {
            self.app.signal_notices();
        }
        self.runtime.block_on(|| async {
            let _offering = self.account_work.zoom.offering().await;
            if self.zoom_sign_in(ready.id.as_str()) == Some(ready.credential.number()) {
                self.app
                    .connect_meeting_account(ready.id, ready.config.email, ready.meetings)
                    .await;
            }
        });
    }

    /// Connects each Zoom account whose grant the host stored. Only an interactive app does: a
    /// background worker makes no meetings, and a second refresher of a rotating grant would
    /// spend the token the first one holds.
    pub(crate) fn install_zoom(&self, stored: Vec<ZoomConfig>) {
        for config in stored {
            if let Err(err) = self.connect_stored_zoom(config) {
                log::warn!("zoom: a stored Zoom account could not be connected ({err})");
            }
        }
    }

    /// Disconnects `account` on a thread of its own, since the host's store is written: its grant
    /// is erased first, and its meetings are offered no more once it is. Pressed twice, it runs
    /// once; an id no Zoom account has does nothing. It is the sign-in the account has at the press
    /// that is disconnected: one that completes since stays.
    pub(crate) fn disconnect_zoom(self: Arc<Self>, account: String) {
        let Some(address) = self
            .app
            .service_accounts()
            .into_iter()
            .find(|connected| connected.account == account)
            .map(|connected| connected.address)
        else {
            return;
        };
        let Ok(id) = AccountId::try_from(account.as_str()) else {
            return;
        };
        if !self.account_work.zoom.disconnect(&account) {
            return;
        }
        let pressed = self.zoom_sign_in(&account);
        self.app.settings_changed();
        std::thread::spawn(move || {
            let failure = match self.erase_zoom(&account, &address, pressed) {
                Ok(()) => {
                    self.withdraw_zoom(&id);
                    None
                }
                Err(err) => {
                    log::warn!("zoom: the host's store kept a Zoom account's sign-in ({err})");
                    Some(ZoomFailure::Disconnect { address })
                }
            };
            self.account_work.zoom.disconnected(&account, failure);
            self.app.settings_changed();
        });
    }

    /// Erases `account`'s grant, while its sign-in is still `sign_in`.
    fn erase_zoom(
        &self,
        account: &str,
        address: &str,
        sign_in: Option<SignInNumber>,
    ) -> Result<(), MailcalError> {
        let mut notices_moved = false;
        let still = || self.zoom_sign_in(account) == sign_in;
        let erased = self.credential_store.erase_if(account, still, || {
            self.registry.accounts().zoom().remove(account);
            notices_moved = self.account_work.zoom.note_ended(account, address, false);
        });
        if notices_moved {
            self.app.signal_notices();
        }
        erased
    }

    /// Offers the meetings of `id` no more, unless it was signed in again: then they are that
    /// sign-in's.
    fn withdraw_zoom(&self, id: &AccountId) {
        self.runtime.block_on(|| async {
            let _offering = self.account_work.zoom.offering().await;
            if self.zoom_sign_in(id.as_str()).is_none() {
                self.app.disconnect_meeting_account(id).await;
            }
        });
    }
}

#[path = "zoom_section.rs"]
mod section;
pub(crate) use section::ZoomWork;
pub use section::{ZoomAccount, ZoomFailure, ZoomSection};

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "zoom_late_tests.rs"]
mod late_tests;
