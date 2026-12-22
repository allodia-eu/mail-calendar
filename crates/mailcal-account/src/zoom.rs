//! A Zoom account connected for video meetings alone (`docs/conferencing.md` rule 17): the stored
//! grant, its token source, and the meetings made through it.
//!
//! It is not a mail account. It holds no mailbox, calendar or address book, and its entry in the
//! host's secure store is one of the core's own (`[zoom]`), which no mail parser accepts.

use std::sync::Arc;

use async_trait::async_trait;
use engine_api::{Conference, ConferenceService, MeetingRequest, MeetingService};
use engine_provider::{Credential, CredentialSource, FixedCredential, ProviderResult};
use engine_tls::TlsClientConfig;
use mailcal_oauth::{OAuthClient, OAuthProviderConfig};
use provider_zoom::ZoomMeetings;
use serde::Deserialize;

use crate::{
    AccountError, ConfigError, GraphTokenSource, Secret, SignInCredential, TokenSink, tls::tls_with,
};

/// After the lowercased address in a Zoom account's id, as `mail.google.com` is for a Google one:
/// no mail account derives an id ending in it.
const ZOOM_ID_HOST: &str = "zoom.us";

/// One Zoom account's stored grant: the `[zoom]` table of its entry in the host's secure store.
#[derive(Debug, Clone, Deserialize)]
pub struct ZoomConfig {
    /// The address Zoom names the signed-in user by.
    pub email: String,
    /// The public client id the grant was issued to. Not a secret.
    pub client_id: String,
    /// The redirect the grant was issued for; Zoom asks for it again on no refresh, but a grant
    /// is kept with what it was made with.
    pub redirect_uri: String,
    /// The refresh token, rotated by every refresh.
    pub refresh_token: Secret,
    /// Zoom refused the refresh token: no meeting is made through it until the account is
    /// connected again, which stores a grant without this.
    #[serde(default)]
    pub sign_in_ended: bool,
}

#[derive(Deserialize)]
struct ZoomDocument {
    zoom: ZoomConfig,
}

/// Whether `id` is one [`ZoomConfig::account_id`] gives: an address, then `zoom.us`.
#[must_use]
pub fn is_zoom_account_id(id: &str) -> bool {
    id.strip_suffix(ZOOM_ID_HOST)
        .and_then(|id| id.strip_suffix('@'))
        .is_some_and(|address| address.contains('@'))
}

impl ZoomConfig {
    /// The id the account is kept under: its lowercased address and `zoom.us`.
    ///
    /// # Errors
    ///
    /// [`engine_core::ids::IdError`] for an empty address.
    pub fn account_id(&self) -> Result<engine_api::AccountId, engine_core::ids::IdError> {
        let email = self.email.trim().to_lowercase();
        if email.is_empty() {
            return engine_api::AccountId::try_from("");
        }
        engine_api::AccountId::try_from(format!("{email}@{ZOOM_ID_HOST}").as_str())
    }

    /// Zoom's OAuth endpoints and this grant's client.
    #[must_use]
    pub fn provider_config(&self) -> OAuthProviderConfig {
        OAuthProviderConfig::zoom(self.client_id.clone(), self.redirect_uri.clone())
    }

    /// The entry the host stores: one `[zoom]` table. Written by hand, so the secret needs no
    /// `Serialize`.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Serialize`] on a serialisation error.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        let mut zoom = toml::Table::new();
        zoom.insert("email".into(), self.email.clone().into());
        zoom.insert("client_id".into(), self.client_id.clone().into());
        zoom.insert("redirect_uri".into(), self.redirect_uri.clone().into());
        zoom.insert(
            "refresh_token".into(),
            self.refresh_token.expose().to_owned().into(),
        );
        if self.sign_in_ended {
            zoom.insert("sign_in_ended".into(), true.into());
        }
        let mut root = toml::Table::new();
        root.insert("zoom".into(), zoom.into());
        Ok(toml::to_string(&root)?)
    }
}

/// Reads a stored Zoom grant.
///
/// # Errors
///
/// [`ConfigError::Parse`] when `text` holds no complete `[zoom]` table.
pub fn load_zoom_str(text: &str) -> Result<ZoomConfig, ConfigError> {
    Ok(toml::from_str::<ZoomDocument>(text)?.zoom)
}

/// The token source a Zoom account refreshes through; each rotation is handed to `sink`.
///
/// `credential` is the sign-in's when another source already refreshes it, which this one then
/// shares; `None` makes one from the stored grant.
///
/// # Errors
///
/// [`AccountError::Zoom`] when the OAuth client cannot be built.
pub fn zoom_token_source(
    config: &ZoomConfig,
    sink: Option<Arc<dyn TokenSink>>,
    credential: Option<SignInCredential>,
) -> Result<Arc<GraphTokenSource>, AccountError> {
    let account = config
        .account_id()
        .map_err(|err| AccountError::Zoom(err.to_string()))?;
    let oauth = OAuthClient::new(config.provider_config())
        .map_err(|err| AccountError::Zoom(err.to_string()))?;
    Ok(GraphTokenSource::from_parts(
        oauth,
        account,
        &config.email,
        credential
            .unwrap_or_else(|| SignInCredential::new(config.refresh_token.expose().to_owned())),
        sink,
        "zoom",
    ))
}

/// The address Zoom names the user of `access_token` by, asked once at sign-in, before the
/// account has an id to keep a token source under.
///
/// # Errors
///
/// [`AccountError::Zoom`] when Zoom refused or did not answer.
pub async fn fetch_zoom_address(access_token: &str) -> Result<String, AccountError> {
    address_at(provider_zoom::ZOOM_API, access_token).await
}

/// [`fetch_zoom_address`], asking the API at `base`: a test's server.
async fn address_at(base: &str, access_token: &str) -> Result<String, AccountError> {
    let source = FixedCredential::unique(Credential::bearer(access_token.to_owned()));
    ZoomMeetings::with_base(
        base,
        Arc::new(source),
        &tls_with(&[])?,
        &crate::throttle::ungated_retry(),
        &crate::user_agent(),
    )
    .map_err(|err| AccountError::Zoom(err.to_string()))?
    .signed_in_as()
    .await
    .map_err(|err| AccountError::Zoom(err.to_string()))
}

/// Zoom meetings made as the signed-in user, each call on a client of its own, as Teams meetings
/// are (`account_meetings`).
struct AccountZoom {
    tokens: Arc<GraphTokenSource>,
    tls: TlsClientConfig,
    /// Zoom's API, or a test's server.
    base: String,
}

impl AccountZoom {
    fn zoom(&self) -> ProviderResult<ZoomMeetings> {
        ZoomMeetings::with_base(
            &self.base,
            Arc::clone(&self.tokens) as Arc<dyn CredentialSource>,
            &self.tls,
            &self.tokens.retry(),
            &crate::user_agent(),
        )
    }
}

#[async_trait]
impl MeetingService for AccountZoom {
    fn service(&self) -> ConferenceService {
        ConferenceService::Zoom
    }

    async fn create_meeting(&self, request: &MeetingRequest) -> ProviderResult<Conference> {
        self.zoom()?.create_meeting(request).await
    }

    async fn delete_meeting(&self, meeting: &Conference) -> ProviderResult<()> {
        self.zoom()?.delete_meeting(meeting).await
    }
}

/// The Zoom meetings a Zoom account makes, through its token source.
///
/// # Errors
///
/// [`AccountError::Tls`] when the trust policy cannot be built.
pub fn zoom_meetings(
    tokens: Arc<GraphTokenSource>,
) -> Result<Arc<dyn MeetingService>, AccountError> {
    Ok(Arc::new(AccountZoom {
        tokens,
        tls: tls_with(&[])?,
        base: provider_zoom::ZOOM_API.to_owned(),
    }))
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
