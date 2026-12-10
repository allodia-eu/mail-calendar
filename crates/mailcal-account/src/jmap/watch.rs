//! The standing change-notification stream of a JMAP account (RFC 8620 §7.3), the JMAP
//! counterpart of [`connect_imap_watcher`](crate::connect_imap_watcher).

use engine_core::{ids::SharedAccountId, sync::JmapDataType};
use engine_provider::Watch;
use provider_jmap::{DEFAULT_EVENT_SOURCE_PING, JmapWatcher};

use super::{JmapAccountConfig, connect::bind_shared};
use crate::{AccountError, AccountTokens, tls::tls_with};

/// What a change in the mail store moves: messages and the folders they sit in.
const WATCHED: [JmapDataType; 2] = [JmapDataType::Email, JmapDataType::Mailbox];

/// Opens the account's `EventSource` stream, boxed behind the engine's neutral [`Watch`]
/// contract. **One stream covers the whole account**: JMAP's mail scope is account-wide, so the
/// host runs one watch per account, not one per folder, and syncs when it reports
/// [`WatchEvent`](engine_provider::WatchEvent)`::Changed`.
///
/// The stream is a connection of its own, opened over the account's credential source, which the
/// engine asks for the token it presents. A stream outlives an access token and does not renew
/// it, so a host reconnects after any failure and each connect presents the token current then.
/// `tokens` is the account's shared OAuth token source, or `None` for a stored-secret account.
/// `shared` binds the stream to a mailbox shared with the account rather than its own.
///
/// # Errors
///
/// Returns [`AccountError::MissingCredential`] when the account has no credential to present, and
/// [`AccountError::Watch`] when the connection fails, the server refuses the credential, or the
/// session advertises no `EventSource` (the host then polls).
pub async fn connect_jmap_watcher(
    config: &JmapAccountConfig,
    tokens: AccountTokens<'_>,
    shared: Option<&SharedAccountId>,
) -> Result<Box<dyn Watch>, AccountError> {
    let account = config
        .account_id()
        .map_err(|err| AccountError::Jmap(err.to_string()))?;
    let source = config.credential_source(&account, tokens)?;
    let engine_config = bind_shared(
        config.engine_config(source, tls_with(&[])?, &account),
        shared,
    );
    let watcher = JmapWatcher::connect(engine_config, &WATCHED, DEFAULT_EVENT_SOURCE_PING)
        .await
        .map_err(|err| AccountError::Watch(err.to_string()))?;
    Ok(Box::new(watcher))
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
