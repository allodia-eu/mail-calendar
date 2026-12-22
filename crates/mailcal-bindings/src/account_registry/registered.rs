//! An account's entry written **before** the connect that may rotate its credential, and the one
//! it replaced, until the replacement is kept or given up.
//!
//! Signing in again, a typed password and an edited server all replace an account that is still
//! there. Until the replacement has connected and been stored, the sign-in before it is the one
//! that is known to work: it goes on refreshing, it is the one stored, and it comes back when the
//! replacement fails.

use std::sync::atomic::Ordering;

use mailcal_account::{AccountLinks, AccountShape};

use super::{AccountRegistry, Encoded};
use crate::ConnectedAccount;

/// The proof that an entry was registered, kept or given up once its connect has answered
/// (`CredentialWrites::keep`, `CredentialWrites::give_up`).
#[derive(Debug)]
pub(crate) struct Registered {
    pub(super) id: String,
    /// Which [`Replaced`] holds the entry this one displaced; `None` where there was none.
    pub(super) replaced: Option<u64>,
}

impl Registered {
    /// The account it registered.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
}

/// The entry a replacement displaced.
#[derive(Debug)]
pub(super) struct Replaced {
    by: u64,
    pub(super) entry: ConnectedAccount,
    /// The settings the replacement started with, to tell what was changed since.
    since: AccountShape,
}

impl AccountRegistry {
    /// Writes `entry` into the registry **before** the connect that may rotate its credential, and
    /// returns the token that proves it is there.
    ///
    /// It takes the entry by value and returns nothing borrowed, so a caller cannot keep a second
    /// copy to write back later.
    pub(crate) fn pre_register(&self, id: String, entry: ConnectedAccount) -> Registered {
        self.forget_answers(&id);
        let entry = self.with_stored_dav_starts(&id, entry);
        let since = entry.shape().clone();
        let mut entries = self.entries();
        let replaced = entries.insert(id.clone(), entry).map(|displaced| {
            let by = self.replacements.fetch_add(1, Ordering::Relaxed);
            self.replaced()
                .entry(id.clone())
                .or_default()
                .push(Replaced {
                    by,
                    entry: displaced,
                    since,
                });
            by
        });
        Registered { id, replaced }
    }

    /// [`Self::pre_register`] for an account read from the host's store, which nothing has to
    /// prove first. The later of two with one id is the one there is.
    pub(crate) fn register_stored(&self, id: &str, entry: ConnectedAccount) {
        let registered = self.pre_register(id.to_owned(), entry);
        self.keep(&registered);
    }

    /// Forgets `id`, with anything it was being replaced by: the account has been removed.
    pub(crate) fn remove(&self, id: &str) {
        self.forget_answers(id);
        self.forget_dav_starts(id);
        let mut entries = self.entries();
        entries.remove(id);
        self.replaced().remove(id);
    }

    /// `id` as the host's store has to hold it, or `None` for an account that is not registered:
    /// its entry, or while a replacement is being tried the one before it.
    pub(crate) fn to_store(&self, id: &str) -> Option<Encoded> {
        let entries = self.entries();
        let replaced = self.replaced();
        replaced
            .get(id)
            .and_then(|waiting| waiting.first())
            .map(|first| &first.entry)
            .or_else(|| entries.get(id))
            .map(encoded)
    }

    /// The entry `registered` wrote, as the host's store has to hold it once it is kept; `None`
    /// when the account was removed meanwhile.
    pub(crate) fn replacement_to_store(&self, registered: &Registered) -> Option<Encoded> {
        let entries = self.entries();
        let Some(by) = registered.replaced else {
            return entries.get(&registered.id).map(encoded);
        };
        let replaced = self.replaced();
        let waiting = replaced.get(&registered.id)?;
        let at = waiting.iter().position(|one| one.by == by)?;
        waiting
            .get(at + 1)
            .map(|next| &next.entry)
            .or_else(|| entries.get(&registered.id))
            .map(encoded)
    }

    /// Lets go of the entry `registered` displaced.
    pub(crate) fn keep(&self, registered: &Registered) {
        let mut replaced = self.replaced();
        let Some(waiting) = replaced.get_mut(&registered.id) else {
            return;
        };
        if let Some(at) = waiting
            .iter()
            .position(|one| Some(one.by) == registered.replaced)
        {
            waiting.drain(..=at);
        }
        if waiting.is_empty() {
            replaced.remove(&registered.id);
        }
    }

    /// Puts back the entry `registered` displaced, with the settings changed since, or removes the
    /// one it added. An account removed meanwhile stays removed.
    pub(crate) fn give_up(&self, registered: &Registered) {
        let mut entries = self.entries();
        let Some(by) = registered.replaced else {
            entries.remove(&registered.id);
            return;
        };
        let mut replaced = self.replaced();
        let Some(waiting) = replaced.get_mut(&registered.id) else {
            return;
        };
        let Some(at) = waiting.iter().position(|one| one.by == by) else {
            return;
        };
        let mut before = waiting.remove(at);
        // The entry given up is the one a later replacement displaced, when there is one.
        let given_up = match waiting.get_mut(at) {
            Some(next) => Some(&mut next.entry),
            None => entries.get_mut(&registered.id),
        };
        if let Some(given_up) = given_up {
            carry_over(before.entry.shape_mut(), &before.since, given_up.shape());
            *given_up = before.entry;
        }
        if waiting.is_empty() {
            replaced.remove(&registered.id);
        }
    }

    /// Runs `change` on the entry of `id` whose refresh token is `held`.
    pub(super) fn of_sign_in<T>(
        &self,
        id: &str,
        held: &str,
        change: impl FnOnce(&mut ConnectedAccount) -> T,
    ) -> SignIn<T> {
        let mut entries = self.entries();
        let mut replaced = self.replaced();
        let Some(entry) = entries.get_mut(id) else {
            return SignIn::Unregistered;
        };
        let holding = std::iter::once(entry)
            .chain(
                replaced
                    .get_mut(id)
                    .into_iter()
                    .flatten()
                    .map(|one| &mut one.entry),
            )
            .find(|entry| {
                entry
                    .refresh_token()
                    .is_some_and(|token| token.expose() == held)
            });
        holding.map_or(SignIn::Superseded, |entry| SignIn::Changed(change(entry)))
    }
}

/// What came of an answer to one of an account's sign-ins.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SignIn<T> {
    /// The account still has that sign-in, and its entry was changed.
    Changed(T),
    /// The account has another sign-in now; nothing changed.
    Superseded,
    /// There is no such account.
    Unregistered,
}

fn encoded(entry: &ConnectedAccount) -> Encoded {
    entry.to_toml().map_err(|err| err.to_string())
}

/// Copies onto `shape` each setting that differs between `since` and `now`.
fn carry_over(shape: &mut AccountShape, since: &AccountShape, now: &AccountShape) {
    fn carry<T: Clone + PartialEq>(kept: &mut T, since: &T, now: &T) {
        if now != since {
            kept.clone_from(now);
        }
    }
    let AccountShape {
        id,
        capabilities,
        links:
            AccountLinks {
                calendar,
                contacts,
                mail,
            },
        shared_stores,
    } = shape;
    carry(id, &since.id, &now.id);
    carry(capabilities, &since.capabilities, &now.capabilities);
    carry(calendar, &since.links.calendar, &now.links.calendar);
    carry(contacts, &since.links.contacts, &now.links.contacts);
    carry(mail, &since.links.mail, &now.links.mail);
    carry(shared_stores, &since.shared_stores, &now.shared_stores);
}
