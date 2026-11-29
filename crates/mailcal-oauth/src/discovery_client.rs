//! The HTTP client the discovery chain runs on.

use crate::OAuthError;

/// Builds the HTTP client the discovery chain runs on, using the **shared TLS policy** every
/// other network path in the product uses.
///
/// Not a convenience: `reqwest::Client::builder().build()` *panics* in this workspace. The build
/// pins `rustls-no-provider`, so a client constructed without going through
/// [`engine_tls::client_config`] has no crypto provider installed and dies at the first request
/// , and because discovery is a fail-soft path whose errors are deliberately swallowed, that
/// panic surfaces as "this server doesn't support sign-in" rather than as anything diagnosable.
/// Callers must use this rather than rolling their own client.
///
/// **Redirects are not followed.** `draft-ietf-mailmaint-oauth-public` requires it of a
/// metadata fetch, and the reason is that a redirect moves the document to a URL the issuer
/// did not name: the issuer-match check (RFC 8414 §3.3) would then be validating a document
/// that arrived from somewhere else. A redirect is treated exactly as an error response.
///
/// The policy is set on the whole client rather than per fetch, which reqwest has no way to
/// express, so the resource probe that opens the chain follows its own redirects, within the
/// resource's origin only (`resource_probe`).
///
/// # Errors
///
/// Returns [`OAuthError::Tls`] if the shared TLS policy cannot be built, or
/// [`OAuthError::Transport`] if the client cannot be constructed.
pub fn discovery_client() -> Result<reqwest::Client, OAuthError> {
    discovery_client_with(&engine_tls::TlsPolicy::bundled_and_system())
}

/// [`discovery_client`] over the caller's trust `policy`, for the account layer, which decides
/// what a mail account's setup trusts.
///
/// # Errors
///
/// As [`discovery_client`].
pub fn discovery_client_with(
    policy: &engine_tls::TlsPolicy,
) -> Result<reqwest::Client, OAuthError> {
    discovery_client_builder(policy)?
        .build()
        .map_err(OAuthError::Transport)
}

/// [`discovery_client_with`] before it is built, for a caller that bounds its own requests.
///
/// # Errors
///
/// Returns [`OAuthError::Tls`] if the trust `policy` cannot be built.
pub fn discovery_client_builder(
    policy: &engine_tls::TlsPolicy,
) -> Result<reqwest::ClientBuilder, OAuthError> {
    let tls = engine_tls::client_config(policy).map_err(OAuthError::Tls)?;
    Ok(tls
        .reqwest_builder()
        .user_agent(mailcal_user_agent::HEADER)
        .redirect(reqwest::redirect::Policy::none()))
}
