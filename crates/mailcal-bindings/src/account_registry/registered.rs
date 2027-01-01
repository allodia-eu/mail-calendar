//! An account being tried, registered **before** the connect that may rotate its credential, until
//! it is kept or given up.
//!
//! Signing in again, a typed password and an edited server all replace an account that is still
//! there. Until the replacement has connected and been stored, the sign-in before it is the one
//! that is known to work: it goes on refreshing, it is the one stored and used, and settings are
//! changed on it. So the replacement stands beside it, and giving it up is forgetting it.

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_account::{Capability, ImapConnections, SignInNumber};

use super::{
    AccountDial, AccountRegistry, Encoded,
    merged::with_settings,
    opened::{Live, OpenedAccount, SignIn},
    stored_accounts::{StoredAccounts, Trial},
};
use crate::ConnectedAccount;

/// The proof that an account was registered to be tried. Kept with
/// [`CredentialWrites::keep`](crate::credential_store::CredentialWrites::keep) once its connect
/// has answered; given up when it is dropped.
#[must_use = "an account being tried is given up when this is dropped"]
pub(crate) struct Registered {
    accounts: Arc<StoredAccounts>,
    id: String,
    trial: u64,
    live: Live,
}

impl Registered {
    /// The account being tried.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// Starts it on the access token its sign-in minted.
    #[cfg(test)]
    pub(crate) fn seed_access_token(&self, token: String, expires_at: time::OffsetDateTime) {
        self.live.seed_access_token(token, expires_at);
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        self.accounts.entries().give_up(self.trial);
    }
}

/// Why an account being tried cannot be kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gone {
    /// The account was removed meanwhile.
    Removed,
    /// Another sign-in, started after this one, has been kept.
    Superseded,
}

impl AccountRegistry {
    /// Registers `opened` as `id` **before** the connect that may rotate its credential, and
    /// returns the token that proves it is there.
    ///
    /// It takes the account by value and returns nothing borrowed, so a caller cannot keep a
    /// second copy to write back later.
    pub(crate) fn pre_register(&self, id: String, opened: OpenedAccount) -> Registered {
        self.forget_answers(&id);
        let opened = self.with_stored_dav_starts(&id, opened);
        let mut entries = self.entries();
        self.try_out(&mut entries, id, opened)
    }

    /// [`Self::pre_register`] under a lock the caller holds.
    pub(super) fn try_out(
        &self,
        entries: &mut super::stored_accounts::Entries,
        id: String,
        opened: OpenedAccount,
    ) -> Registered {
        let OpenedAccount {
            mut stored,
            live,
            since,
        } = opened;
        if let Some(now) = entries.get(&id) {
            let since = since.unwrap_or_else(|| stored.shape().clone());
            *stored.shape_mut() = with_settings(&stored, &since, now);
        }
        let since = entries
            .get(&id)
            .map_or_else(|| stored.shape().clone(), |now| now.shape().clone());
        let given = entries.take_up(&id, &mut stored, &live.sign_in);
        entries.last_trial += 1;
        let number = entries.last_trial;
        entries.trials.push(Trial {
            number,
            id: id.clone(),
            stored,
            sign_in: live.sign_in.clone(),
            given,
            since,
        });
        Registered {
            accounts: Arc::clone(&self.accounts),
            id,
            trial: number,
            live,
        }
    }

    /// [`Self::pre_register`] for the standards account `id` as it is, less `uses`, which moved to
    /// the account `moved_to`. It keeps the sign-in it has, and the source that renews it: a token
    /// renewed while this is tried is the account's either way. `None` when `id` is no standards
    /// account of this core.
    pub(crate) fn pre_register_split(
        &self,
        id: &str,
        uses: &[Capability],
        moved_to: &AccountId,
    ) -> Option<Registered> {
        self.forget_answers(id);
        let mut entries = self.entries();
        let ConnectedAccount::Imap { config, talk } = entries.get(id)? else {
            return None;
        };
        let stored = ConnectedAccount::Imap {
            config: config.without_uses(uses, Some(moved_to)),
            talk: talk.clone(),
        };
        let since = config.shape.clone();
        let live = Live {
            connections: Some(ImapConnections::new()),
            ..self.live().get(id)?.clone()
        };
        if !live.opens(entries.sign_ins.get(id)?) {
            return None;
        }
        let opened = OpenedAccount::new(stored, live).changing(Some(since));
        Some(self.try_out(&mut entries, id.to_owned(), opened))
    }

    /// Registers an account read from the host's store, which nothing has to prove first. The
    /// later of two with one id is the one there is.
    pub(crate) fn register_stored(&self, id: &str, opened: OpenedAccount) {
        let OpenedAccount { stored, live, .. } = self.with_stored_dav_starts(id, opened);
        if let SignIn::Grant(credential) = &live.sign_in {
            self.accounts.restored(id, credential);
        }
        let mut entries = self.entries();
        entries.install(id, stored, live.sign_in.clone());
        self.live().insert(id.to_owned(), live);
    }

    /// The account `id` as another core of this process has it, with its sign-in; `None` when none
    /// has it, or this core does already.
    pub(crate) fn held_by_another_core(&self, id: &str) -> Option<(ConnectedAccount, SignIn)> {
        let entries = self.entries();
        if self.live().contains_key(id) {
            return None;
        }
        Some((entries.get(id)?.clone(), entries.sign_ins.get(id)?.clone()))
    }

    /// Has this core use the account `id` another core registered, through `live`.
    pub(crate) fn share(&self, id: &str, live: Live) {
        self.live().insert(id.to_owned(), live);
    }

    /// Forgets `id`, with anything it was being replaced by: the account has been removed.
    pub(crate) fn remove(&self, id: &str) {
        self.forget_answers(id);
        self.forget_dav_starts(id);
        {
            let mut entries = self.entries();
            entries.forget(id);
            self.live().remove(id);
        }
        self.accounts.forget_renewals(id);
    }

    /// `id` as the host's store has to hold it, or `None` for an account that is not registered or
    /// is only being tried.
    pub(crate) fn to_store(&self, id: &str) -> Option<Encoded> {
        self.entries().get(id).map(encoded)
    }

    /// [`Self::to_store`] while `id`'s sign-in is `sign_in`.
    pub(crate) fn sign_in_to_store(&self, id: &str, sign_in: SignInNumber) -> Option<Encoded> {
        let entries = self.entries();
        let current = entries.sign_ins.get(id)?.number();
        (current == sign_in).then(|| entries.get(id).map(encoded))?
    }

    /// The account `registered` is, as the host's store has to hold it once it is kept.
    pub(crate) fn replacement_to_store(&self, registered: &Registered) -> Result<Encoded, Gone> {
        let entries = self.entries();
        let trial = entries
            .trials
            .iter()
            .find(|one| one.number == registered.trial)
            .ok_or_else(|| {
                if entries.contains_key(&registered.id) {
                    Gone::Superseded
                } else {
                    Gone::Removed
                }
            })?;
        Ok(encoded(&settled(trial, entries.get(&registered.id))))
    }

    /// Makes the account `registered` is the one its id has, with the settings changed since it
    /// was started, and lets go of any other that was started before it, or that keeps the sign-in
    /// this one replaces.
    pub(crate) fn keep(&self, registered: &Registered) {
        let mut entries = self.entries();
        let id = &registered.id;
        let Some(at) = entries
            .trials
            .iter()
            .position(|one| one.number == registered.trial)
        else {
            return;
        };
        let trial = entries.trials.remove(at);
        let stored = settled(&trial, entries.get(id));
        let sign_in = trial.sign_in.number();
        let before = entries.sign_ins.get(id).map(SignIn::number);
        let gone = before.filter(|&before| before != sign_in);
        // Before anything else can find it here. One that keeps the account's sign-in says nothing
        // new about that.
        if let SignIn::Grant(credential) = &trial.sign_in {
            self.accounts.signed_in(id, credential);
        }
        entries.install(id, stored, trial.sign_in);
        entries.given_up.remove(id);
        entries.trials.retain(|one| {
            one.id != *id || (one.number > registered.trial && Some(one.sign_in.number()) != gone)
        });
        self.live().insert(id.clone(), registered.live.clone());
    }

    /// How to dial the account `registered` is; `None` once it was removed or superseded.
    pub(crate) fn dial_registered(&self, registered: &Registered) -> Option<AccountDial> {
        let entries = self.entries();
        let trial = entries
            .trials
            .iter()
            .find(|one| one.number == registered.trial)?;
        Some(AccountDial::of(&trial.stored, &registered.live)?.named_by(&self.gmail_naming))
    }

    /// Runs `change` on every account of `id` whose sign-in is `sign_in`: the one there is, and
    /// each being tried that keeps or brings that sign-in. Answers what it answered last.
    pub(super) fn of_sign_in<T>(
        &self,
        id: &str,
        sign_in: SignInNumber,
        mut change: impl FnMut(&mut ConnectedAccount) -> T,
    ) -> Answered<T> {
        let mut entries = self.entries();
        let mut changed = None;
        for trial in &mut entries.trials {
            if trial.id == id && trial.sign_in.number() == sign_in {
                changed = Some(change(&mut trial.stored));
            }
        }
        let current = entries.sign_ins.get(id).map(SignIn::number);
        if current == Some(sign_in)
            && let Some(entry) = entries.get_mut(id)
        {
            changed = Some(change(entry));
        }
        match (changed, current) {
            (Some(changed), _) => Answered::Changed(changed),
            (None, Some(_)) => Answered::Superseded,
            (None, None) => Answered::Unregistered,
        }
    }
}

/// What came of an answer to one of an account's sign-ins.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answered<T> {
    /// The account has that sign-in, or is being tried with it, and it was changed.
    Changed(T),
    /// The account does not have that sign-in now; nothing changed.
    Superseded,
    /// There is no such account.
    Unregistered,
}

/// `trial` with the settings it is kept with, where the account is `now`.
fn settled(trial: &Trial, now: Option<&ConnectedAccount>) -> ConnectedAccount {
    let mut stored = trial.stored.clone();
    if let Some(now) = now {
        *stored.shape_mut() = with_settings(&trial.stored, &trial.since, now);
    }
    stored
}

fn encoded(entry: &ConnectedAccount) -> Encoded {
    entry.to_toml().map_err(|err| err.to_string())
}
