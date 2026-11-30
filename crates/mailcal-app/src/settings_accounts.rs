//! What the Settings pages that ask each account's server share (`docs/mail-rules.md`,
//! `docs/automatic-replies.md`): what an account is before it can be asked, and which account a
//! page shows while the person has chosen none.

use std::sync::Arc;

use engine_api::AccountId;

use crate::Account;

/// Why an account cannot be asked yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreached {
    /// It has not been dialled yet.
    NotKnownYet,
    /// It was dialled and has no mailbox, or it is gone.
    NotConnected,
}

/// `account`'s mail provider, or why there is none to ask.
pub(crate) fn connection<P>(account: Option<&Arc<Account<P>>>) -> Result<&P, Unreached> {
    let account = account.ok_or(Unreached::NotConnected)?;
    match account.providers.first() {
        Some(provider) => Ok(provider),
        None if account.dialled => Err(Unreached::NotConnected),
        None => Err(Unreached::NotKnownYet),
    }
}

/// The account a page shows while none is chosen: the first of `senders` that `offered` answers
/// for, else the first.
pub(crate) fn first_offering(
    senders: &[(AccountId, String)],
    offered: impl Fn(&AccountId) -> bool,
) -> Option<AccountId> {
    senders
        .iter()
        .find(|(id, _)| offered(id))
        .or(senders.first())
        .map(|(id, _)| id.clone())
}
