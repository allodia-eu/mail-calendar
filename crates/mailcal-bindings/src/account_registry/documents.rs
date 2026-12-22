//! Whether a stored config the host hands a new core is the last one this process stored.
//!
//! A host reads its store and then builds the core. Whatever another core of the process stores
//! between the two is missing from what the new one is handed: a grant with a spent token, a
//! setting undone, an account that was removed. While the other core lives the new one takes the
//! account from it; this is for when it is gone by then.
//!
//! **What is kept in memory, and until when**: for an account whose stored document changed in
//! this process since the host last handed it in, the document as last stored, until the host
//! hands in that one, or the account is erased. Of every other document, a keyed hash.
//!
//! A document the store **refused** is the same case: the account goes on from it, so it is the
//! last one, and it is offered to the store again until that takes it
//! ([`CredentialWrites`](crate::credential_store::CredentialWrites)).

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    sync::{Mutex, MutexGuard, PoisonError},
};

use tokio::sync::watch;

/// The documents of one data directory's accounts.
#[derive(Default)]
pub(crate) struct Documents {
    hasher: RandomState,
    accounts: Mutex<HashMap<String, Known>>,
    /// Moves when a store refuses a document.
    refusals: watch::Sender<()>,
}

#[derive(Default)]
struct Known {
    /// Each document handed in or stored for the account.
    seen: HashSet<u64>,
    /// `None` when the host has handed in the last one.
    latest: Option<Latest>,
    /// How often the store has refused the last document, or one it replaced, since it last took
    /// one; none while nothing is to be stored again.
    refused: u32,
    /// Whether a person declined it the last time: it is not offered again by itself.
    declined: bool,
}

enum Latest {
    Document(String),
    Erased,
}

impl Documents {
    /// The document to use where the host hands in `document`; `None` when the account it is of
    /// was erased.
    pub(crate) fn newest(&self, document: &str) -> Option<String> {
        let hash = self.hash(document);
        let accounts = self.accounts();
        let latest = accounts
            .values()
            .find(|known| known.seen.contains(&hash))
            .and_then(|known| known.latest.as_ref());
        match latest {
            None => Some(document.to_owned()),
            Some(Latest::Document(latest)) => Some(latest.clone()),
            Some(Latest::Erased) => None,
        }
    }

    /// Notes that `document` is what the host handed in for `id`: when that is the last one, its
    /// store is up to date and the text is let go. Answers whether it had never been seen here,
    /// and so was stored by somebody else.
    pub(crate) fn read(&self, id: &str, document: &str) -> bool {
        let hash = self.hash(document);
        let mut accounts = self.accounts();
        let known = accounts.entry(id.to_owned()).or_default();
        let unseen = known.seen.insert(hash);
        if matches!(&known.latest, Some(Latest::Document(latest)) if latest == document) {
            known.latest = None;
            known.refused = 0;
        }
        unseen
    }

    /// Lets go of the last document of `id`, also when it was still to be stored: a core opens the
    /// account from one that somebody else stored after it.
    pub(crate) fn overtaken(&self, id: &str) {
        if let Some(known) = self.accounts().get_mut(id) {
            known.latest = None;
            known.refused = 0;
        }
    }

    /// Notes that `document` is stored for `id`.
    pub(crate) fn stored(&self, id: &str, document: &str) {
        self.supersede(id, document);
        self.settle(id);
    }

    /// Notes that `document` is what `id` has to be opened from now on, stored or not.
    pub(crate) fn supersede(&self, id: &str, document: &str) {
        let hash = self.hash(document);
        let mut accounts = self.accounts();
        let known = accounts.entry(id.to_owned()).or_default();
        known.seen.insert(hash);
        known.latest = Some(Latest::Document(document.to_owned()));
    }

    /// Notes that `id` was erased from the host's store.
    pub(crate) fn erased(&self, id: &str) {
        if let Some(known) = self.accounts().get_mut(id) {
            known.latest = Some(Latest::Erased);
            known.refused = 0;
        }
    }

    /// Every account a document was handed in or stored for.
    pub(crate) fn every_account(&self) -> BTreeSet<String> {
        self.accounts().keys().cloned().collect()
    }

    /// Notes that the store refused the last document of `id`, or that a person `declined` it.
    pub(crate) fn refuse(&self, id: &str, declined: bool) {
        self.count_refusal(id, declined);
        self.refusals.send_replace(());
    }

    /// Notes that the store refused it again when it was offered again, which nobody has to hear.
    pub(crate) fn count_refusal(&self, id: &str, declined: bool) {
        let mut accounts = self.accounts();
        let known = accounts.entry(id.to_owned()).or_default();
        known.refused += 1;
        known.declined = declined;
    }

    /// Notes that nothing of `id` is to be offered to the store again. Answers how often it had
    /// refused it.
    pub(crate) fn settle(&self, id: &str) -> u32 {
        self.accounts()
            .get_mut(id)
            .map_or(0, |known| std::mem::take(&mut known.refused))
    }

    /// How often the store has refused `id` since it last took it.
    pub(crate) fn refused(&self, id: &str) -> u32 {
        self.accounts().get(id).map_or(0, |known| known.refused)
    }

    /// The accounts whose last document the store has refused.
    pub(crate) fn every_refused(&self) -> Vec<String> {
        self.every(|known| known.refused > 0)
    }

    /// Those of [`Self::every_refused`] to offer the store again without being asked.
    pub(crate) fn every_to_offer(&self) -> Vec<String> {
        self.every(|known| known.refused > 0 && !known.declined)
    }

    fn every(&self, of: impl Fn(&Known) -> bool) -> Vec<String> {
        self.accounts()
            .iter()
            .filter(|(_, known)| of(known))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The last document of `id`, while it is to be offered to the store again.
    pub(crate) fn to_store_again(&self, id: &str) -> Option<String> {
        match self.accounts().get(id) {
            Some(Known {
                latest: Some(Latest::Document(document)),
                refused: 1..,
                declined: false,
                ..
            }) => Some(document.clone()),
            _ => None,
        }
    }

    /// Hears of every refusal from now on.
    pub(crate) fn refusals(&self) -> watch::Receiver<()> {
        self.refusals.subscribe()
    }

    fn hash(&self, document: &str) -> u64 {
        self.hasher.hash_one(document)
    }

    fn accounts(&self) -> MutexGuard<'_, HashMap<String, Known>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_nobody_here_stored_is_used_as_it_is() {
        let documents = Documents::default();
        documents.read("a", "one");
        assert_eq!(documents.newest("one").as_deref(), Some("one"));
        assert_eq!(documents.newest("other").as_deref(), Some("other"));
    }

    #[test]
    fn an_older_document_gives_the_last_one_until_the_host_hands_that_in() {
        let documents = Documents::default();
        documents.read("a", "one");
        documents.stored("a", "two");
        documents.stored("a", "three");
        for older in ["one", "two", "one"] {
            assert_eq!(documents.newest(older).as_deref(), Some("three"));
            documents.read("a", older);
        }

        documents.read("a", "three");

        let accounts = documents.accounts();
        assert!(accounts["a"].latest.is_none(), "the text is still held");
    }

    #[test]
    fn an_erased_account_stays_erased_until_it_is_stored_again() {
        let documents = Documents::default();
        documents.read("a", "one");
        documents.erased("a");
        assert_eq!(documents.newest("one"), None);

        documents.stored("a", "one");
        assert_eq!(documents.newest("one").as_deref(), Some("one"));
    }

    /// Another process of the same user stored it after the last one stored here.
    #[test]
    fn a_document_never_seen_here_is_the_newest() {
        let documents = Documents::default();
        documents.read("a", "one");
        documents.stored("a", "two");
        documents.refuse("a", false);
        for _ in 0..2 {
            let theirs = documents.newest("somebody else's");
            assert_eq!(theirs.as_deref(), Some("somebody else's"));
            if documents.read("a", "somebody else's") {
                documents.overtaken("a");
            }
        }
        assert_eq!(documents.every_refused(), Vec::<String>::new());
    }
}
