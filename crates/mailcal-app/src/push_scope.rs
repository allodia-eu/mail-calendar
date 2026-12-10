//! What an account's push is switched on, decided once per account. Every reader takes it from
//! [`push_scope`]: the settings row the account's page draws, and the background runtime that
//! decides which watches to open. A source of push that is new to the product is one more
//! [`PushScope`] variant mapped here.

use engine_api::Provider;
use mailcal_account::MAX_PUSH_FOLDERS;
use mailcal_viewmodel::PushScope;

use crate::{accounts::Account, sync_unbound::scope_folder};

/// The scope of `account`'s push: none where no provider advertises it, one watch per folder
/// where its mail syncs per folder (IMAP `IDLE`), one for the account where one provider covers
/// every folder (a JMAP `EventSource` stream).
pub(crate) fn push_scope<P: Provider>(account: &Account<P>) -> PushScope {
    let pushes = account
        .providers
        .iter()
        .any(|provider| provider.connection_info().capabilities.idle());
    if !pushes {
        return PushScope::None;
    }
    let per_folder = account
        .providers
        .iter()
        .any(|provider| scope_folder(&provider.email_scope(&account.id)).is_some());
    if per_folder {
        PushScope::PerFolder {
            limit: u8::try_from(MAX_PUSH_FOLDERS).unwrap_or(u8::MAX),
        }
    } else {
        PushScope::Account
    }
}
