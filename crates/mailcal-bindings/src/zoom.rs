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

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use engine_api::AccountId;
use mailcal_account::{CredentialOrigin, Secret, TokenSink, ZoomConfig};
use mailcal_oauth::{GrantedScopes, OAuthClient, OAuthProviderConfig};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::{
    MailcalApp, MailcalError,
    account_page::browser::{Began, Pending},
    credential_store::AccountCredentialStore,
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

/// What a Zoom grant's sink calls with the account and its address once Zoom refused it.
type ZoomEnded = Box<dyn Fn(&AccountId, &str) + Send + Sync>;

/// Keeps one Zoom grant current in the host's store: Zoom rotates the refresh token on every
/// refresh, and the superseded one no longer works. A grant Zoom refused is stored as ended, so
/// its notice stands across launches until the account is connected again.
struct ZoomSink {
    config: Mutex<ZoomConfig>,
    store: Arc<dyn AccountCredentialStore>,
    /// Told the account and its address once Zoom refused the grant.
    ended: ZoomEnded,
}

#[async_trait]
impl TokenSink for ZoomSink {
    async fn refresh_token_rotated(&self, account: &AccountId, new_refresh_token: &str) {
        let handle = mailcal_account::account_log_handle(account.as_str());
        let stored = {
            let mut config = self.config.lock().expect("zoom grant poisoned");
            config.refresh_token = Secret::new(new_refresh_token.to_owned());
            config.to_toml()
        };
        let written = stored.map_err(|err| err.to_string()).and_then(|toml| {
            self.store
                .persist(account.as_str().to_owned(), toml)
                .map_err(|err| err.to_string())
        });
        if let Err(err) = written {
            log::error!(
                "zoom: [{handle}] Zoom renewed this account's sign-in, but the new one could not \
                 be saved ({err}). Zoom meetings can be made until the app is restarted; after \
                 that the account has to be connected again",
            );
        }
    }

    async fn scopes_granted(&self, _account: &AccountId, _granted: &GrantedScopes) {}

    async fn sign_in_refused(&self, account: &AccountId) {
        let (address, stored) = {
            let mut config = self.config.lock().expect("zoom grant poisoned");
            config.sign_in_ended = true;
            (config.email.clone(), config.to_toml())
        };
        if let Err(err) = stored.map_err(|err| err.to_string()).and_then(|toml| {
            self.store
                .persist(account.as_str().to_owned(), toml)
                .map_err(|err| err.to_string())
        }) {
            log::warn!(
                "zoom: [{}] Zoom ended this account's sign-in, and that could not be saved \
                 ({err}); its notice returns at the next meeting made through it",
                mailcal_account::account_log_handle(account.as_str()),
            );
        }
        (self.ended)(account, &address);
    }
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
        let id = authorized
            .config
            .account_id()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        let stored = authorized
            .config
            .to_toml()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        self.credential_store
            .persist(id.as_str().to_owned(), stored)
            .map_err(|err| MailcalError::Connect(err.to_string()))?;
        log::info!(
            "zoom: [{}] connected for video meetings",
            mailcal_account::account_log_handle(id.as_str())
        );
        self.connect_zoom(
            authorized.config,
            CredentialOrigin::FreshSignIn,
            Some((authorized.access_token, authorized.expires_at)),
        )
    }

    /// Connects the Zoom account `config` is the grant of, refreshing through a token source
    /// built here; the one for its id from now on.
    fn connect_zoom(
        &self,
        config: ZoomConfig,
        origin: CredentialOrigin,
        issued: Option<(String, OffsetDateTime)>,
    ) -> Result<(), MailcalError> {
        let id = config
            .account_id()
            .map_err(|err| MailcalError::Config(err.to_string()))?;
        let address = config.email.clone();
        let ended = config.sign_in_ended;
        let sink = Arc::new(ZoomSink {
            config: Mutex::new(config.clone()),
            store: Arc::clone(&self.credential_store),
            ended: self.note_zoom_ended(),
        });
        let tokens = mailcal_account::zoom_token_source(&config, Some(sink), origin)
            .map_err(|err| MailcalError::Connect(err.to_string()))?;
        if let Some((access_token, expires_at)) = issued {
            tokens.seed_access_token(access_token, expires_at);
        }
        let meetings = mailcal_account::zoom_meetings(tokens)
            .map_err(|err| MailcalError::Connect(err.to_string()))?;
        if self
            .account_work
            .zoom
            .note_ended(id.as_str(), &address, ended)
        {
            self.app.signal_notices();
        }
        let app = Arc::clone(&self.app);
        self.runtime
            .block_on(|| async move { app.connect_meeting_account(id, address, meetings).await });
        Ok(())
    }

    /// What a Zoom grant's sink does once Zoom refused it: raises its notice.
    fn note_zoom_ended(&self) -> ZoomEnded {
        let work = Arc::clone(&self.account_work);
        let app = Arc::clone(&self.app);
        Box::new(move |account, address| {
            if work.zoom.note_ended(account.as_str(), address, true) {
                app.signal_notices();
            }
        })
    }

    /// Connects each Zoom account whose grant the host stored. Only an interactive app does: a
    /// background worker makes no meetings, and a second refresher of a rotating grant would
    /// spend the token the first one holds.
    pub(crate) fn install_zoom(&self, stored: Vec<ZoomConfig>) {
        for config in stored {
            if let Err(err) = self.connect_zoom(config, CredentialOrigin::Stored, None) {
                log::warn!("zoom: a stored Zoom account could not be connected ({err})");
            }
        }
    }

    /// Disconnects `account` on a thread of its own, since the host's store is written: its grant
    /// is erased first, and its meetings are offered no more once it is. Pressed twice, it runs
    /// once; an id no Zoom account has does nothing.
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
        self.app.settings_changed();
        std::thread::spawn(move || {
            let failure = match self.credential_store.delete(account.clone()) {
                Ok(()) => {
                    if self.account_work.zoom.note_ended(&account, &address, false) {
                        self.app.signal_notices();
                    }
                    let app = Arc::clone(&self.app);
                    self.runtime
                        .block_on(|| async move { app.disconnect_meeting_account(&id).await });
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
}

#[path = "zoom_section.rs"]
mod section;
pub(crate) use section::ZoomWork;
pub use section::{ZoomAccount, ZoomFailure, ZoomSection};

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
