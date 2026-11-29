//! What a mail account should be asked for at setup: sign in with the provider, or type a
//! password.
//!
//! Account setup is where people give up, so this decides as much as it can from evidence
//! rather than asking. Three answers, in the order they are preferred:
//!
//! 1. **Sign in.** The server takes an OAuth token *and* an authorization server was found that
//!    this install can register with (RFC 8414 → RFC 7591), or that this build already holds a
//!    registration for. The user signs in at their provider and types nothing here.
//! 2. **Sign-in exists, but not for us.** The server takes a token and no usable authorisation
//!    server was found: the provider admits only applications it registered in advance. Saying so
//!    is worth a line of copy, because "use a password instead" without the reason reads like the
//!    app is broken.
//! 3. **Password.** The server advertises no OAuth mechanism at all. Today's form, unchanged.
//!
//! # The order of evidence matters
//!
//! The server is asked **first** ([`provider_imap::probe_imap_auth`]), before any of the
//! OAuth discovery runs. A domain can publish an authorization server for its web sessions
//! and take only a password on IMAP, and offering sign-in on that evidence produces a token
//! the mailbox refuses. The capability line is what the account will actually be judged by.
//!
//! # Where an issuer may come from
//!
//! Two channels, both the provider describing itself, never a third party
//! ([`docs/account-autodetect.md`](../../../docs/account-autodetect.md) rule 7):
//!
//! - the `<oAuth2><issuer>` of the provider's **own** HTTPS autoconfig, which detection already
//!   fetched and which the parser carries through;
//! - failing that, an RFC 8414 probe of the **email domain**, the **IMAP server's registrable
//!   domain** and the IMAP server itself, at their own well-known locations.
//!
//! The order is a preference: every candidate is asked at once ([`imap_issuer`]).
//!
//! A JMAP account gets its issuer from an RFC 9728 `401` challenge instead. IMAP has no such
//! HTTP surface to be challenged on, which is why this exists at all.

use std::time::Duration;

use futures::{StreamExt, stream::FuturesOrdered};
use mailcal_oauth::AuthServerMetadata;
use provider_imap::{AuthOffer, ImapSecurity, probe_imap_auth, probe_smtp_auth};

use crate::{ConnectionSecurity, tls::tls_with};

/// What setup should ask this account for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImapAuth {
    /// Offer "sign in with your provider" as the primary action.
    SignIn {
        /// The authorization server that will be used, for the diagnostic log and for the
        /// host to show which server it is about to send the user to.
        issuer: String,
        /// The provider's name for the button, when this build holds a **static**
        /// registration that names one. `None` for a server discovered from the standards,
        /// which tells us no name to print, and where the button says so generically.
        provider_label: Option<String>,
        /// Whether the server also accepts a password, so the client can offer "use a
        /// password instead" beside the button. `false` on a server that has switched
        /// password auth off, where that link would be a dead end.
        password_also_works: bool,
    },
    /// The server takes an OAuth token, but only from an application it registered in
    /// advance, and this build holds no registration for it.
    RegistrationNeeded {
        /// Whether a password still works. Almost always `true`: a provider in this position
        /// generally issues app-specific passwords precisely because not every client can do
        /// its OAuth.
        password_also_works: bool,
    },
    /// The server advertises no OAuth mechanism, or did not answer. Ask for a password, which
    /// is what works everywhere.
    Password,
}

/// Where to look for an authorization server, and what the mail server already said.
#[derive(Debug, Clone)]
pub struct ImapAuthQuery {
    /// The IMAP server to probe: a host, or `host:port`.
    pub imap_host: String,
    /// How the IMAP connection is secured, so the probe reads the capability the session
    /// would actually see.
    pub imap_security: ConnectionSecurity,
    /// The account's email address, whose domain is both an issuer candidate and the `EHLO`
    /// name a submission would introduce itself with.
    pub email: String,
    /// The issuer the provider's own autoconfig named, when detection found one.
    pub autoconfig_issuer: Option<String>,
}

/// Decides what setup should ask for. **Blocking-ish**: makes one TLS connection to the mail
/// server, then searches for an issuer, each for a few seconds at most.
///
/// Never fails. Every unanswered question resolves to [`ImapAuth::Password`], which works
/// everywhere; a setup screen that showed an error here would be blocking the user on a
/// question they did not ask.
pub async fn decide_imap_auth(query: &ImapAuthQuery) -> ImapAuth {
    let Some(offer) = probe(query, PROBE_BUDGET).await else {
        return ImapAuth::Password;
    };
    if !offer.oauth {
        log::info!(
            "imap auth: the server advertises no OAuth mechanism; offering a password (it offers: {})",
            mechanisms(&offer),
        );
        return ImapAuth::Password;
    }
    let password_also_works = offer.password;

    // A registration we already hold beats discovery: it means the provider has told us in
    // advance which client we are, and re-registering would be neither possible nor wanted.
    let host = host_of(&query.imap_host);
    if let Some(provider) =
        mailcal_oauth::provider_for_host(&mailcal_oauth::static_mail_providers(), host)
    {
        log::info!(
            "imap auth: using this build's registration for {} at {}",
            provider.label,
            provider.issuer,
        );
        return ImapAuth::SignIn {
            issuer: provider.issuer.to_owned(),
            provider_label: Some(provider.label.to_owned()),
            password_also_works,
        };
    }

    if let Some(metadata) = imap_issuer_within(query, ISSUER_SEARCH_BUDGET).await {
        log::info!(
            "imap auth: {} offers open registration; sign-in can be offered",
            metadata.issuer,
        );
        return ImapAuth::SignIn {
            issuer: metadata.issuer,
            provider_label: None,
            password_also_works,
        };
    }
    log::info!(
        "imap auth: the server takes an OAuth token but names no authorization server we can register with"
    );
    ImapAuth::RegistrationNeeded {
        password_also_works,
    }
}

/// Whether the mail server says it accepts a password, for an account that signs in through its
/// provider and could switch. `false` when it did not answer: a password it may refuse is not a
/// switch to offer.
pub async fn imap_offers_password(query: &ImapAuthQuery) -> bool {
    probe(query, PROBE_BUDGET)
        .await
        .is_some_and(|offer| offer.password)
}

/// How long the capability probe may take. A server can complete the handshake and then say
/// nothing, and neither the probe nor the TLS connector bounds that wait; with
/// [`ISSUER_SEARCH_BUDGET`] after it, the whole decision stays inside the 10 s a client waits.
const PROBE_BUDGET: Duration = Duration::from_secs(3);

/// Asks the mail server what it accepts, or `None` when it did not answer within `budget`.
///
/// Over verified TLS only: nothing has been accepted before an account exists, so a server
/// whose certificate does not verify gets no answer, which is the password form, and the
/// certificate question is asked there, by the connect that meets it.
///
/// The **IMAP** answer decides, because that is the session the account is built on; the SMTP
/// probe runs only to say something useful in the log when the two disagree, which is a
/// provider misconfiguration a user would otherwise meet as "sending doesn't work" weeks
/// later.
async fn probe(query: &ImapAuthQuery, budget: Duration) -> Option<AuthOffer> {
    let tls = tls_with(&[]).ok()?;
    let host = host_of(&query.imap_host);
    let addr = dial_addr(&query.imap_host, query.imap_security);
    let security = engine_security(query.imap_security);
    let connector = tls.connector();
    let asked = probe_imap_auth(&addr, host, security, &connector);
    let Ok(answered) = tokio::time::timeout(budget, asked).await else {
        log::info!(
            "imap auth: {host} did not answer the capability probe within {} s",
            budget.as_secs()
        );
        return None;
    };
    match answered {
        Ok(offer) => {
            log::info!(
                "imap auth: {host} offers [{}] (oauth: {}, password: {})",
                mechanisms(&offer),
                offer.oauth,
                offer.password,
            );
            Some(offer)
        }
        Err(err) => {
            log::info!("imap auth: {host} did not answer the capability probe; {err}");
            None
        }
    }
}

/// How long the decision searches for an issuer before answering without one.
///
/// A client stops waiting 10 s after it asked (`docs/mail-oauth.md` rule 8), and the capability
/// probe comes first, so the search must finish inside what is left for its answer to be drawn
/// at all. [`STALL_BOUND`] ends a candidate that stops answering; this ends one that keeps
/// answering too slowly to finish.
const ISSUER_SEARCH_BUDGET: Duration = Duration::from_secs(6);

/// [`imap_issuer`], giving up after `budget`. Running out is an issuer not found; the requests
/// still in flight are dropped with it.
async fn imap_issuer_within(query: &ImapAuthQuery, budget: Duration) -> Option<AuthServerMetadata> {
    let found = tokio::time::timeout(budget, imap_issuer(query)).await;
    found.unwrap_or_else(|_| {
        log::info!(
            "imap auth: no authorization server answered within {} s",
            budget.as_secs()
        );
        None
    })
}

/// Finds an authorization server for this account, preferring what the provider's own
/// autoconfig named and falling back to the well-known locations of the domains the account
/// actually involves.
///
/// A candidate is only accepted when its metadata advertises a `registration_endpoint`, which
/// is what mints this install's client id, and a scope covering IMAP and SMTP. A server without
/// the first has told us it does not admit clients it has not met; one without the second would
/// issue a token the mailbox refuses. Either is [`ImapAuth::RegistrationNeeded`].
///
/// Returns the **metadata**, not just the issuer, because the caller that goes on to register
/// needs every field of it and re-fetching would be a second round trip that could disagree
/// with the first.
pub async fn imap_issuer(query: &ImapAuthQuery) -> Option<AuthServerMetadata> {
    let http = issuer_search_client(STALL_BOUND)?;
    let host = host_of(&query.imap_host);
    first_usable_issuer(&http, issuer_candidates(query, host)).await
}

/// How long a candidate may take to complete a connection, and then go without sending a byte,
/// before it is an issuer not found. A working issuer connects in well under half a second, so
/// 2 s leaves a slow mobile link room; a mail host with nothing behind its 443 never connects.
const STALL_BOUND: Duration = Duration::from_secs(2);

/// The discovery client, with `stall` bounding every connection and every read. Bounded here
/// rather than in the discovery client, which a sign-in's own requests also run on.
fn issuer_search_client(stall: Duration) -> Option<reqwest::Client> {
    mailcal_oauth::discovery_client_builder(&crate::tls::setup_trust_policy())
        .ok()?
        .connect_timeout(stall)
        .read_timeout(stall)
        .build()
        .ok()
}

/// The metadata of the first of `candidates`, in their order, that a sign-in can use. Every
/// candidate is asked at once, so one that stalls costs [`STALL_BOUND`] rather than holding
/// back the ones after it, and an answer is taken once every candidate before it has failed.
async fn first_usable_issuer(
    http: &reqwest::Client,
    candidates: Vec<String>,
) -> Option<AuthServerMetadata> {
    let mut answers: FuturesOrdered<_> = candidates
        .into_iter()
        .map(|issuer| async move {
            let found = mailcal_oauth::discover_auth_server(http, &issuer).await;
            (issuer, found)
        })
        .collect();
    while let Some((issuer, found)) = answers.next().await {
        match found {
            Ok(metadata) if metadata.registration_endpoint.is_none() => log::info!(
                "imap auth: {} publishes metadata but no registration endpoint",
                metadata.issuer,
            ),
            Ok(metadata) if !covers_imap_mail(&metadata) => log::info!(
                "imap auth: {} offers no scope covering IMAP and SMTP among [{}]",
                metadata.issuer,
                metadata.scopes_supported.join(", "),
            ),
            Ok(metadata) => return Some(metadata),
            Err(err) => log::debug!("imap auth: no authorization server at {issuer}; {err}"),
        }
    }
    None
}

/// Whether a sign-in at `metadata` would grant what an IMAP account needs: the same test the
/// sign-in applies before it registers, so the setup screen never offers a sign-in that the
/// button then refuses.
fn covers_imap_mail(metadata: &AuthServerMetadata) -> bool {
    let protocol = mailcal_oauth::MailProtocol::Imap;
    mailcal_oauth::grants_mail_access(
        metadata,
        &mailcal_oauth::select_scopes(metadata, protocol),
        protocol,
    )
}

/// The issuers to try, in order: the one the provider's own autoconfig named, then the email
/// domain, then the mail server's registrable domain.
///
/// The last is what covers a self-hosted server whose mailboxes are `@example.com` while the
/// server answers as `mail.example.com`, and a hosted provider whose customer domain
/// publishes nothing of its own.
fn issuer_candidates(query: &ImapAuthQuery, host: &str) -> Vec<String> {
    let mut candidates: Vec<String> = query.autoconfig_issuer.iter().cloned().collect();
    let mut add = |domain: &str| {
        let candidate = format!("https://{domain}");
        if !domain.is_empty() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    };
    if let Some((_, domain)) = query.email.trim().rsplit_once('@') {
        add(&domain.trim().to_ascii_lowercase());
    }
    add(&registrable_domain(host));
    add(host);
    candidates
}

/// The registrable domain of `host`: its last two labels.
///
/// Deliberately not a Public Suffix List lookup. This produces a *candidate to probe*, and a
/// wrong guess costs one HTTPS request that finds nothing; the PSL matters where a wrong
/// answer would be acted on, which is the MX-derivation in `mailcal-autodetect`, and that is
/// where it lives.
fn registrable_domain(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty()).collect();
    if labels.len() < 2 {
        return host.to_owned();
    }
    labels[labels.len() - 2..].join(".")
}

/// The host part of a `host` or `host:port` server field.
fn host_of(server: &str) -> &str {
    crate::server_address_host(server)
}

/// The `host:port` to dial, applying the standard port for the chosen security when the field
/// carries none: the setup builder's own defaulting, so a probe and the connect that follows it
/// reach the same server.
fn dial_addr(server: &str, security: ConnectionSecurity) -> String {
    crate::setup::host_and_addr(server, crate::imap_default_port(security)).1
}

/// The engine's transport enum for this account's connection security.
const fn engine_security(security: ConnectionSecurity) -> ImapSecurity {
    match security {
        ConnectionSecurity::ImplicitTls => ImapSecurity::ImplicitTls,
        ConnectionSecurity::StartTls => ImapSecurity::StartTls,
    }
}

/// The advertised mechanisms as one log-safe string. Protocol atoms, never a credential.
fn mechanisms(offer: &AuthOffer) -> String {
    if offer.mechanisms.is_empty() {
        "none".to_owned()
    } else {
        offer.mechanisms.join(" ")
    }
}

/// Reports what a submission server accepts, for the log only.
///
/// Called after an account is decided rather than as part of deciding, because IMAP is what
/// the account is built on and a submission server that disagrees is a provider
/// misconfiguration, not a different setup screen. Logging it at setup is what turns
/// "sending stopped working" months later into a line somebody can find.
pub async fn log_smtp_auth(smtp_host: &str, security: ConnectionSecurity, email: &str) {
    let Ok(tls) = tls_with(&[]) else { return };
    let host = host_of(smtp_host);
    let port = match security {
        ConnectionSecurity::ImplicitTls => 465,
        ConnectionSecurity::StartTls => 587,
    };
    let addr = if host_of(smtp_host) == smtp_host.trim() {
        format!("{host}:{port}")
    } else {
        smtp_host.trim().to_owned()
    };
    let ehlo = email
        .trim()
        .rsplit_once('@')
        .map_or("localhost", |(_, domain)| domain);
    match probe_smtp_auth(
        &addr,
        host,
        engine_security(security),
        ehlo,
        &tls.connector(),
    )
    .await
    {
        Ok(offer) => log::info!(
            "imap auth: submission at {host} offers [{}] (oauth: {}, password: {})",
            mechanisms(&offer),
            offer.oauth,
            offer.password,
        ),
        Err(err) => log::info!("imap auth: submission at {host} did not answer; {err}"),
    }
}

#[cfg(test)]
#[path = "imap_auth_tests.rs"]
mod tests;
