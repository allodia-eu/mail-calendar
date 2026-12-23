//! The one erase the core does not make itself: a host that removes everything it stores.
//!
//! An iPhone or iPad does so for accounts that stay unreadable, when no core could be opened over
//! them (`docs/boot-sequence.md`, rule 4). An entry that cannot be read has no id the core knows,
//! so the host removes them all at once, past the port.

use std::path::Path;

use crate::account_registry::StoredAccounts;

/// Lets go of every stored account of `data_dir`, whose host has just removed all it stores.
///
/// A core of a background pass may still be open over the same accounts, and a renewed sign-in the
/// store refused is kept to be offered again. Either would store an account the person had removed.
/// After this neither does; what one stored before it is the host's to remove once more.
///
/// It waits for a write of an account that is under way, so never on a UI thread.
#[uniffi::export]
#[expect(
    clippy::needless_pass_by_value,
    reason = "an exported function takes owned strings"
)]
pub fn forget_stored_accounts(data_dir: String) {
    StoredAccounts::of(Path::new(&data_dir)).forget_every_one();
}
