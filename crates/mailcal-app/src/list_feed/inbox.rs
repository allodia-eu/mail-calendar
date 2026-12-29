//! What the engine's watcher reports, gathered until the feed gets to it.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use engine_api::{AccountId, ChangedMessages, MailChanged, ProviderKey};
use tokio::sync::Notify;

/// The most messages of one account asked about by name. Past it the pages shown are read again,
/// which costs about the same: the bound the engine keeps for one write, kept here for several.
const NAMED_AT_MOST: usize = 2_000;

/// How long a change waits for the ones behind it. A sync, a body fetch and a batch of queued
/// edits each report one write at a time, and one frame's worth of waiting makes them one update.
const GATHER: Duration = Duration::from_millis(15);

/// What changed since the feed last caught up.
#[derive(Debug, Default)]
pub(super) struct News {
    /// The messages, by account; `None` once they are no longer named.
    mail: BTreeMap<AccountId, Option<BTreeSet<ProviderKey>>>,
    /// Something a row or the pane is drawn from changed that is no message: a photo, a label's
    /// name, the folder list.
    pub(super) redraw: bool,
}

impl News {
    fn note(&mut self, account: &AccountId, keys: Option<impl IntoIterator<Item = ProviderKey>>) {
        let held = self
            .mail
            .entry(account.clone())
            .or_insert_with(|| Some(BTreeSet::new()));
        match (held.as_mut(), keys) {
            (Some(named), Some(keys)) => {
                named.extend(keys);
                if named.len() > NAMED_AT_MOST {
                    *held = None;
                }
            }
            _ => *held = None,
        }
    }

    /// Adds what `later` holds to this.
    pub(super) fn absorb(&mut self, later: Self) {
        self.redraw |= later.redraw;
        for (account, keys) in later.mail {
            self.note(&account, keys);
        }
    }

    /// The accounts with changed messages.
    pub(super) fn accounts(&self) -> impl Iterator<Item = &AccountId> {
        self.mail.keys()
    }

    /// The changed messages of `account`, or `None` when it has more than are named.
    pub(super) fn of(&self, account: &AccountId) -> Option<Vec<ProviderKey>> {
        match self.mail.get(account) {
            Some(named) => named.as_ref().map(|keys| keys.iter().cloned().collect()),
            None => Some(Vec::new()),
        }
    }
}

/// Where the watcher leaves what it is told, and what wakes the feed.
///
/// The watcher runs on the thread that wrote, inside the write, so it does no more than this.
#[derive(Debug, Default)]
pub(super) struct Inbox {
    news: Mutex<News>,
    told: AtomicU64,
    woken: Notify,
}

impl Inbox {
    /// Takes in one report of the watcher.
    pub(super) fn mail_changed(&self, change: &MailChanged) {
        self.told.fetch_add(1, Ordering::SeqCst);
        let keys = match &change.messages {
            ChangedMessages::Keys(keys) => Some(keys.iter().cloned()),
            ChangedMessages::All => None,
        };
        self.lock().note(&change.account, keys);
        self.woken.notify_one();
    }

    /// Asks for everything on screen to be drawn again ([`News::redraw`]).
    pub(super) fn redraw(&self) {
        self.lock().redraw = true;
        self.woken.notify_one();
    }

    /// How many changes of the stored mail were reported so far.
    pub(super) fn told(&self) -> u64 {
        self.told.load(Ordering::SeqCst)
    }

    /// Everything reported since the last take.
    pub(super) fn take(&self) -> News {
        std::mem::take(&mut *self.lock())
    }

    /// Waits until something was reported and the changes right behind it are in too.
    pub(super) async fn next(&self) {
        self.woken.notified().await;
        tokio::time::sleep(GATHER).await;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, News> {
        self.news.lock().expect("feed news mutex poisoned")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> AccountId {
        AccountId::try_from("a").unwrap()
    }

    fn keys(from: usize, to: usize) -> ChangedMessages {
        let key = |n: usize| ProviderKey::new(format!("m{n}")).unwrap();
        ChangedMessages::Keys((from..to).map(key).collect())
    }

    fn told(inbox: &Inbox, messages: ChangedMessages) {
        let account = account();
        inbox.mail_changed(&MailChanged { account, messages });
    }

    #[test]
    fn changes_gather_until_taken_and_are_named_once() {
        let inbox = Inbox::default();
        told(&inbox, keys(0, 2));
        told(&inbox, keys(1, 3));
        assert_eq!(inbox.take().of(&account()).unwrap().len(), 3);
        assert_eq!(inbox.take().accounts().count(), 0, "taken once");
        assert_eq!(inbox.told(), 2);
    }

    #[test]
    fn too_many_to_name_stays_unnamed_whatever_follows() {
        let inbox = Inbox::default();
        told(&inbox, keys(0, NAMED_AT_MOST));
        told(&inbox, keys(NAMED_AT_MOST, NAMED_AT_MOST + 1));
        told(&inbox, keys(0, 1));
        let mut news = inbox.take();
        assert_eq!(news.of(&account()), None);

        told(&inbox, ChangedMessages::All);
        told(&inbox, keys(0, 1));
        news = News::default();
        news.absorb(inbox.take());
        assert_eq!(news.of(&account()), None);
    }
}
