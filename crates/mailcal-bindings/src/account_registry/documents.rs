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
    collections::{BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    sync::{Mutex, MutexGuard, PoisonError},
};

use tokio::sync::watch;

use crate::under_way::{Count, UnderWay};

/// The documents of one data directory's accounts.
#[derive(Default)]
pub(crate) struct Documents {
    hasher: RandomState,
    accounts: Mutex<HashMap<String, Known>>,
    /// Moves when a store refuses a document or an erase.
    refusals: watch::Sender<()>,
    /// The writes and erases the store has not answered yet, or that wait for their turn.
    changes: Count,
}

#[derive(Default)]
struct Known {
    /// Each document handed in or stored for the account.
    seen: HashSet<u64>,
    /// `None` when the host has handed in the last one.
    latest: Option<Latest>,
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
    /// Whether the last one was the first, or the first that a person made.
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
        if matches!(&known.latest, Some(Latest::Document(latest)) if self.hash(latest) == hash) {
            known.latest = None;
            known.refusal = None;
        }
        unseen
    }

    /// Lets go of the last document of `id`, also when it was still to be stored: a core opens the
    /// account from one that somebody else stored after it.
    pub(crate) fn overtaken(&self, id: &str) {
        if let Some(known) = self.accounts().get_mut(id) {
            known.latest = None;
            known.refusal = None;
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
            known.refusal = None;
        }
    }

    /// Notes that `id` is to be erased, and that the store refused to, or that a person `declined`.
    pub(crate) fn refuse_erase(&self, id: &str, declined: bool) {
        self.accounts().entry(id.to_owned()).or_default().latest = Some(Latest::Erased);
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
        if let Some(refusal) = self
            .accounts()
            .get_mut(id)
            .and_then(|known| known.refusal.as_mut())
        {
            refusal.offered_again = false;
        }
        self.refusals.send_replace(());
    }

    /// Notes that the store refused `id` when it was offered again, as one of `offer`, which nobody
    /// has to hear.
    /// Answers as [`Self::is_news`].
    pub(crate) fn count_refusal(&self, id: &str, declined: bool, offer: Offer) -> bool {
        let mut accounts = self.accounts();
        let known = accounts.entry(id.to_owned()).or_default();
        let refusal = known.refusal.get_or_insert_default();
        refusal.news = refusal.times == 0 || (declined && !refusal.ever_declined);
        refusal.times += 1;
        refusal.offered_again |= refusal.declined && offer == Offer::OnceMore;
        refusal.declined = declined;
        refusal.ever_declined |= declined;
        refusal.news
    }

    /// Notes that nothing of `id` is to be offered to the store again.
    pub(crate) fn settle(&self, id: &str) {
        if let Some(known) = self.accounts().get_mut(id) {
            known.refusal = None;
        }
    }

    /// How often the store has refused `id` since it last took it.
    pub(crate) fn refused(&self, id: &str) -> u32 {
        let accounts = self.accounts();
        let refusal = accounts.get(id).and_then(|known| known.refusal.as_ref());
        refusal.map_or(0, |refusal| refusal.times)
    }

    /// Whether the last refusal of `id` was the first since the store took it, or the first that a
    /// person made: what is said of one of the two is not true of the other.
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

    /// Hears of every refusal from now on.
    pub(crate) fn refusals(&self) -> watch::Receiver<()> {
        self.refusals.subscribe()
    }

    /// Of what `document` says: the same for one written out in another way.
    fn hash(&self, document: &str) -> u64 {
        let normal = toml::from_str::<toml::Table>(document)
            .ok()
            .and_then(|table| toml::to_string(&table).ok());
        self.hasher.hash_one(normal.as_deref().unwrap_or(document))
    }

    fn accounts(&self) -> MutexGuard<'_, HashMap<String, Known>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credential_store::{
        StoredCredential, config_from_credential_record, credential_record_from_config,
    };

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

    /// A host that keeps records gives back the document it was handed, written out anew.
    #[test]
    fn a_document_is_recognised_however_it_is_written_out() {
        let (stored, read) = (
            "[a]\nx = 1\nscopes = [\"one\", \"two\"]\n[b]\ny = 'z'\n",
            "# read\nb.y = \"z\"\n[a]\nscopes = [\n  \"one\",\n  \"two\",\n]\nx = 1\n",
        );
        let documents = Documents::default();
        documents.read("a", "[a]\nx = 0\n");
        documents.stored("a", stored);

        assert!(!documents.read("a", read), "it was taken for another's");
        assert!(
            documents.accounts()["a"].latest.is_none(),
            "the text is still held"
        );
        assert_ne!(
            documents.hash("[a]\nx = 1\n"),
            documents.hash("[a]\nx = 2\n")
        );
        assert_ne!(
            documents.hash("not = = toml"),
            documents.hash("nor = = this")
        );
    }

    /// Windows keeps an account in slots as a record, which has the grant's token apart from the
    /// rest.
    #[test]
    fn a_document_kept_as_a_record_is_recognised() {
        let grant = "refresh_token = \"t1\"\nscopes = [\"mail\"]\nclient_id = \"c\"\n";
        for (rest, table) in [
            ("", "microsoft"),
            ("capabilities = [\"mail\"]\n", "google"),
            ("", "zoom"),
            ("", "allodia"),
            ("[imap]\nusername = \"a\"\n", "oauth"),
            ("[jmap]\nemail = \"a@example.org\"\n", "jmap.oauth"),
        ] {
            let stored = format!("{rest}[{table}]\n{grant}");
            let record = credential_record_from_config(stored.clone(), None).expect("a record");
            let StoredCredential::Config { config_toml } = config_from_credential_record(record)
            else {
                panic!("[{table}] did not come back");
            };
            let documents = Documents::default();
            documents.stored("a", &stored);
            assert!(!documents.read("a", &config_toml), "[{table}] is another's");
        }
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
        assert_eq!(
            documents.every_refused(Offer::Everything),
            Vec::<String>::new()
        );
    }
}
