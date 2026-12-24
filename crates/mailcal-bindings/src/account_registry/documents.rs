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
//! ([`CredentialWrites`](crate::credential_store::CredentialWrites)). So is an erase it refused.
//!
//! Documents are compared by what they say, not by how that is written out: a host that keeps
//! records hands in a document it put together again.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use mailcal_account::sign_in_part;
use tokio::sync::watch;

use crate::under_way::{Count, UnderWay};

/// The documents of one data directory's accounts.
#[derive(Default)]
pub(crate) struct Documents {
    hasher: RandomState,
    accounts: Mutex<HashMap<String, Known>>,
    /// Moves when a store refuses a document or an erase.
    refusals: watch::Sender<()>,
    /// [`Self::unsaved`], as `accounts` has it.
    unsaved: watch::Sender<Unsaved>,
    /// The writes and erases the store has not answered yet, or that wait for their turn.
    changes: Count,
}

/// The accounts whose last document a person declined to have stored.
pub(crate) type Unsaved = BTreeMap<String, NotStored>;

/// Of a document a person declined to have stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotStored {
    /// Whether the store is being offered it now.
    pub(crate) offering: bool,
    /// Whether the sign-in in it is another than the store has, or may be. If not, only something
    /// else of the account is.
    pub(crate) sign_in: bool,
}

/// What a document says, as hashes to compare it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Said {
    whole: u64,
    /// Of its [`sign_in_part`].
    sign_in: u64,
}

#[derive(Default)]
struct Known {
    /// Each document handed in or stored for the account.
    seen: HashSet<u64>,
    /// `None` when the host has handed in the last one.
    latest: Option<Latest>,
    /// The document the store has, where that is known.
    held: Option<Said>,
    /// How many are offering the store this account now, or wait for their turn to.
    offers: usize,
    /// What the store last said of `latest`, while that is still to be stored or erased.
    refusal: Option<Refusal>,
}

/// That the store refused the last document or erase of an account.
#[derive(Default)]
struct Refusal {
    /// How often, one it replaced included, since the store last took one.
    times: u32,
    /// Whether a person declined it the last time.
    declined: bool,
    /// Whether it had its one [`Offer::OnceMore`] after a person declined it, whatever came of
    /// that.
    offered_again: bool,
    /// Whether a person declined any of them.
    ever_declined: bool,
    /// Whether the last one was the first, or a person's after one that was nobody's, or the other
    /// way round.
    news: bool,
}

/// Which of the refused are offered to the store again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    /// All of them.
    Everything,
    /// Those no person declined, and those one did that have not been offered as such since.
    OnceMore,
    /// Those no person declined, who would be asked again.
    NotDeclined,
}

/// What is to be done again for an account.
pub(crate) enum Owed {
    Store(String),
    Erase,
}

enum Latest {
    Document(String),
    Erased,
}

impl Refusal {
    const fn is_in(&self, offer: Offer) -> bool {
        match offer {
            Offer::Everything => true,
            Offer::OnceMore => !(self.declined && self.offered_again),
            Offer::NotDeclined => !self.declined,
        }
    }
}

impl Known {
    /// Whether a person declined to have the last document stored, and it still is not. A later
    /// refusal that is nobody's leaves it so.
    fn is_unsaved(&self) -> bool {
        matches!(self.latest, Some(Latest::Document(_)))
            && self.refusal.as_ref().is_some_and(|it| it.ever_declined)
    }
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
        self.changing(id, |known| {
            let unseen = known.seen.insert(hash);
            if matches!(&known.latest, Some(Latest::Document(latest)) if self.hash(latest) == hash)
            {
                known.latest = None;
                known.refusal = None;
            }
            if known.latest.is_none() {
                known.held = Some(self.said(document));
            } else if unseen {
                // The store has had another one since, before or after the last one from here.
                known.held = None;
            }
            unseen
        })
    }

    /// Lets go of the last document of `id`, also when it was still to be stored: a core opens the
    /// account from `document`, which somebody else stored after it.
    pub(crate) fn overtaken(&self, id: &str, document: &str) {
        self.changing_known(id, |known| {
            known.latest = None;
            known.held = Some(self.said(document));
            known.refusal = None;
        });
    }

    /// Notes that `document` is stored for `id`.
    pub(crate) fn stored(&self, id: &str, document: &str) {
        self.supersede(id, document);
        self.taken(id);
    }

    /// Notes that the store took the last document of `id`.
    pub(crate) fn taken(&self, id: &str) {
        self.changing_known(id, |known| {
            if let Some(Latest::Document(latest)) = &known.latest {
                known.held = Some(self.said(latest));
            }
            known.refusal = None;
        });
    }

    /// Whether the store has the last document of `id` already, because the change a person
    /// declined to have stored was undone: a declined write leaves what was there.
    pub(crate) fn is_undone(&self, id: &str) -> bool {
        let accounts = self.accounts();
        let Some(known) = accounts.get(id).filter(|known| known.is_unsaved()) else {
            return false;
        };
        match &known.latest {
            Some(Latest::Document(latest)) => known.held == Some(self.said(latest)),
            _ => false,
        }
    }

    /// Notes that `document` is what `id` has to be opened from now on, stored or not.
    pub(crate) fn supersede(&self, id: &str, document: &str) {
        let hash = self.hash(document);
        self.changing(id, |known| {
            known.seen.insert(hash);
            known.latest = Some(Latest::Document(document.to_owned()));
        });
    }

    /// Notes that `id` was erased from the host's store.
    pub(crate) fn erased(&self, id: &str) {
        self.changing_known(id, |known| {
            known.latest = Some(Latest::Erased);
            known.held = None;
            known.refusal = None;
        });
    }

    /// Notes that `id` is to be erased, and that the store refused to, or that a person `declined`.
    pub(crate) fn refuse_erase(&self, id: &str, declined: bool) {
        self.changing(id, |known| known.latest = Some(Latest::Erased));
        self.refuse(id, declined);
    }

    /// Every account a document was handed in or stored for.
    pub(crate) fn every_account(&self) -> BTreeSet<String> {
        self.accounts().keys().cloned().collect()
    }

    /// Notes that a write or an erase is asked for, before it waits for its turn, until the answer
    /// is dropped.
    pub(crate) fn begin_change(&self) -> UnderWay {
        self.changes.begin()
    }

    /// The writes and erases under way.
    pub(crate) const fn changes(&self) -> &Count {
        &self.changes
    }

    /// Notes that the store refused the last document of `id`, or that a person `declined` it.
    /// Nobody has been asked about that one before.
    pub(crate) fn refuse(&self, id: &str, declined: bool) {
        self.count_refusal(id, declined, Offer::Everything);
        self.changing_known(id, |known| {
            if let Some(refusal) = known.refusal.as_mut() {
                refusal.offered_again = false;
            }
        });
        self.refusals.send_replace(());
    }

    /// Notes that the store refused `id` when it was offered again, as one of `offer`. Nobody has
    /// to hear of it, unless a person declined it before and nobody did now: then it is offered by
    /// itself again. Answers as [`Self::is_news`].
    pub(crate) fn count_refusal(&self, id: &str, declined: bool, offer: Offer) -> bool {
        let (news, nobodys_again) = self.changing(id, |known| {
            // What a write that failed left behind is not known; one that was declined left
            // nothing.
            if !declined {
                known.held = None;
            }
            let refusal = known.refusal.get_or_insert_default();
            let nobodys_again = refusal.declined && !declined;
            refusal.news = refusal.times == 0 || declined != refusal.declined;
            refusal.times += 1;
            refusal.offered_again |= refusal.declined && offer == Offer::OnceMore;
            refusal.declined = declined;
            refusal.ever_declined |= declined;
            (refusal.news, nobodys_again)
        });
        if nobodys_again {
            self.refusals.send_replace(());
        }
        news
    }

    /// Notes that nothing of `id` is to be offered to the store again.
    pub(crate) fn settle(&self, id: &str) {
        self.changing_known(id, |known| known.refusal = None);
    }

    /// How often the store has refused `id` since it last took it.
    pub(crate) fn refused(&self, id: &str) -> u32 {
        let accounts = self.accounts();
        let refusal = accounts.get(id).and_then(|known| known.refusal.as_ref());
        refusal.map_or(0, |refusal| refusal.times)
    }

    /// Whether the last refusal of `id` was the first since the store took it, or a person's after
    /// one that was nobody's, or the other way round: what is said of one of the two is not true
    /// of the other.
    pub(crate) fn is_news(&self, id: &str) -> bool {
        self.of_refusal(id, |refusal| refusal.news)
    }

    /// Whether the last refusal of `id` was a person's.
    pub(crate) fn is_declined(&self, id: &str) -> bool {
        self.of_refusal(id, |refusal| refusal.declined)
    }

    fn of_refusal(&self, id: &str, is: impl Fn(&Refusal) -> bool) -> bool {
        let accounts = self.accounts();
        let refusal = accounts.get(id).and_then(|known| known.refusal.as_ref());
        refusal.is_some_and(is)
    }

    /// The accounts whose last document or erase the store has refused, of those `offer` says.
    pub(crate) fn every_refused(&self, offer: Offer) -> Vec<String> {
        self.accounts()
            .iter()
            .filter(|(_, known)| known.refusal.as_ref().is_some_and(|it| it.is_in(offer)))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// What is to be done again for `id`, if `offer` says so.
    pub(crate) fn owed(&self, id: &str, offer: Offer) -> Option<Owed> {
        let accounts = self.accounts();
        let known = accounts.get(id)?;
        known.refusal.as_ref().filter(|it| it.is_in(offer))?;
        match known.latest.as_ref()? {
            Latest::Document(document) => Some(Owed::Store(document.clone())),
            Latest::Erased => Some(Owed::Erase),
        }
    }

    /// Notes that the store is offered `id` again, until the answer is dropped. `None` when it is
    /// being offered that already, a write of the account's own included, or `offer` does not say
    /// so.
    pub(crate) fn begin_offer(self: &Arc<Self>, id: &str, offer: Offer) -> Option<Offering> {
        self.changing(id, |known| {
            let refused = known.refusal.as_ref().is_some_and(|it| it.is_in(offer));
            (known.offers == 0 && refused).then(|| self.offering(id, known))
        })
    }

    /// Notes that the store is written to or erased from for `id`, until the answer is dropped.
    /// `None` for an account whose last document no person declined.
    pub(crate) fn begin_write(self: &Arc<Self>, id: &str) -> Option<Offering> {
        let mut accounts = self.accounts();
        let known = accounts.get_mut(id).filter(|known| known.is_unsaved())?;
        let offering = self.offering(id, known);
        self.publish(id, known);
        Some(offering)
    }

    fn offering(self: &Arc<Self>, id: &str, known: &mut Known) -> Offering {
        known.offers += 1;
        Offering {
            documents: Arc::clone(self),
            id: id.to_owned(),
            _under_way: self.begin_change(),
        }
    }

    /// Whether the store is being offered any account now, which may be asking a person.
    pub(crate) fn is_offering(&self) -> bool {
        self.accounts().values().any(|known| known.offers > 0)
    }

    /// Hears of every refusal from now on.
    pub(crate) fn refusals(&self) -> watch::Receiver<()> {
        self.refusals.subscribe()
    }

    /// The accounts a person declined to have stored, and still to be stored.
    pub(crate) fn unsaved(&self) -> Unsaved {
        self.unsaved.borrow().clone()
    }

    /// Hears of every change to [`Self::unsaved`] from now on.
    pub(crate) fn unsaved_changes(&self) -> watch::Receiver<Unsaved> {
        self.unsaved.subscribe()
    }

    /// Runs `change` on what is known of `id`, nothing yet included, and says so when
    /// [`Self::unsaved`] moved with it.
    fn changing<T>(&self, id: &str, change: impl FnOnce(&mut Known) -> T) -> T {
        let mut accounts = self.accounts();
        let known = accounts.entry(id.to_owned()).or_default();
        let answer = change(known);
        self.publish(id, known);
        answer
    }

    /// [`Self::changing`], where something is known of `id`.
    fn changing_known(&self, id: &str, change: impl FnOnce(&mut Known)) {
        if let Some(known) = self.accounts().get_mut(id) {
            change(known);
            self.publish(id, known);
        }
    }

    /// Under the lock `known` is read by, so that the last change is the last one published.
    fn publish(&self, id: &str, known: &Known) {
        let now = match &known.latest {
            Some(Latest::Document(latest)) if known.is_unsaved() => Some(NotStored {
                offering: known.offers > 0,
                sign_in: known
                    .held
                    .is_none_or(|held| held.sign_in != self.said(latest).sign_in),
            }),
            _ => None,
        };
        self.unsaved.send_if_modified(|unsaved| {
            if unsaved.get(id).copied() == now {
                return false;
            }
            match now {
                Some(now) => unsaved.insert(id.to_owned(), now),
                None => unsaved.remove(id),
            };
            true
        });
    }

    /// Of what `document` says: the same for one written out in another way.
    fn hash(&self, document: &str) -> u64 {
        let normal = toml::from_str::<toml::Table>(document)
            .ok()
            .and_then(|table| toml::to_string(&table).ok());
        self.hasher.hash_one(normal.as_deref().unwrap_or(document))
    }

    fn said(&self, document: &str) -> Said {
        Said {
            whole: self.hash(document),
            sign_in: self.hash(sign_in_part(document).as_deref().unwrap_or(document)),
        }
    }

    fn accounts(&self) -> MutexGuard<'_, HashMap<String, Known>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// That the store is being offered an account, until it is dropped.
pub(crate) struct Offering {
    documents: Arc<Documents>,
    id: String,
    _under_way: UnderWay,
}

impl Drop for Offering {
    fn drop(&mut self) {
        self.documents
            .changing_known(&self.id, |known| known.offers -= 1);
    }
}

#[cfg(test)]
#[path = "documents_tests.rs"]
mod tests;
