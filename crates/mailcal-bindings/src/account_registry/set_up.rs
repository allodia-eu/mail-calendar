//! Whether an account is already set up: one mailbox registered under two ids.

use engine_api::AccountId;

use super::{AccountRegistry, OpenedAccount, Registered, stored_accounts::Entries};

/// The account other than `except` that is the mailbox `ids` name: keyed by one of them, or
/// whose own servers derive one (its id pinned before an edit of its own).
pub(super) fn set_up_as(
    entries: &Entries,
    ids: &[&AccountId],
    except: Option<&str>,
) -> Option<String> {
    entries
        .every_one()
        .find(|(other, entry)| {
            Some(other.as_str()) != except
                && ids.iter().any(|id| {
                    other.as_str() == id.as_str()
                        || entry.derived_account_id().as_ref() == Some(*id)
                })
        })
        .map(|(other, _)| other.clone())
}

impl AccountRegistry {
    /// The account already set up as the mailbox `id` and `derived` name, if any.
    pub(crate) fn already_set_up(
        &self,
        id: &AccountId,
        derived: Option<&AccountId>,
    ) -> Option<String> {
        let entries = self.entries();
        set_up_as(&entries, &ids(id, derived), None)
    }

    /// [`AccountRegistry::pre_register`] for an account that must not be set up already, checked
    /// under the same lock that inserts it, so two adds of one mailbox cannot both pass.
    ///
    /// # Errors
    ///
    /// Returns the id of the account already set up, and registers nothing.
    pub(crate) fn pre_register_new(
        &self,
        id: &AccountId,
        derived: Option<&AccountId>,
        opened: OpenedAccount,
    ) -> Result<Registered, String> {
        let key = id.as_str();
        let opened = self.with_stored_dav_starts(key, opened);
        let registered = {
            let mut entries = self.entries();
            if let Some(existing) = set_up_as(&entries, &ids(id, derived), None) {
                return Err(existing);
            }
            self.try_out(&mut entries, key.to_owned(), opened)
        };
        self.forget_answers(key);
        Ok(registered)
    }
}

fn ids<'a>(id: &'a AccountId, derived: Option<&'a AccountId>) -> Vec<&'a AccountId> {
    std::iter::once(id).chain(derived).collect()
}
