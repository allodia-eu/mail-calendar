//! A mail list, and the folder pane beside it, as a first window and the changes after it.
//!
//! The mailbox-list snapshot is built again after every change. This is the other way to the same
//! rows: the engine says which messages a write changed ([`Engine::watch_mail`]), the feed asks
//! about those alone, and a host is told what to do to the rows it has. `docs/list-feed.md` holds
//! the contract with a host.
//!
//! It runs only where the environment asks for it ([`ListFeedMode`]). It works on the task of
//! whoever waits for it, so it needs no thread of its own; the watcher only leaves word
//! ([`Inbox`]).
//!
//! [`Engine::watch_mail`]: engine_api::Engine::watch_mail

use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use engine_api::{Engine, Provider};
use inbox::Inbox;
use mailcal_rules::AccountFolderRow;

use crate::App;

mod check;
mod held;
mod inbox;
mod mode;
mod out;
mod pane;
mod read;

pub use mode::ListFeedMode;
pub use out::{FeedUpdate, ListName, ListUpdate, Seen};
pub use pane::FolderPane;

/// How long after a failed read the next one is, when nothing changes before that.
const READ_AGAIN: Duration = Duration::from_secs(2);

/// The feed of one app.
pub(crate) struct ListFeed {
    mode: ListFeedMode,
    inbox: Arc<Inbox>,
    /// Held across a catch-up, so that two never interleave.
    following: tokio::sync::Mutex<Following>,
    out: Mutex<out::Out>,
    checked: Mutex<check::Checked>,
    /// The list on screen that is still to be compared.
    unchecked: Mutex<Option<check::Unchecked>>,
    /// How many of the next reads fail.
    #[cfg(test)]
    failing: std::sync::atomic::AtomicUsize,
}

/// What the feed follows the store with.
#[derive(Default)]
struct Following {
    list: Option<held::Held>,
    /// Each account's folders as last read.
    folders: Vec<AccountFolderRow>,
    /// What was reported and is not worked in yet.
    news: inbox::News,
}

impl ListFeed {
    /// The feed the environment asks for, watching `engine` from before anything is read.
    pub(crate) fn chosen(engine: &Engine) -> Self {
        Self::watching(engine, ListFeedMode::chosen())
    }

    pub(crate) fn watching(engine: &Engine, mode: ListFeedMode) -> Self {
        let inbox = Arc::new(Inbox::default());
        if mode != ListFeedMode::Off {
            let told = Arc::clone(&inbox);
            engine.watch_mail(move |change| told.mail_changed(change));
        }
        Self {
            mode,
            inbox,
            following: tokio::sync::Mutex::default(),
            out: Mutex::default(),
            checked: Mutex::default(),
            unchecked: Mutex::default(),
            #[cfg(test)]
            failing: std::sync::atomic::AtomicUsize::default(),
        }
    }

    /// Something the list or the pane is drawn from changed that the watcher does not report.
    pub(crate) fn redraw(&self) {
        if self.mode != ListFeedMode::Off {
            self.inbox.redraw();
        }
    }

    /// Whether the list on screen is compared with the feed's.
    pub(crate) fn shadows(&self) -> bool {
        self.mode == ListFeedMode::Shadow
    }

    /// How many changes of the stored mail the watcher reported so far.
    pub(crate) fn told(&self) -> u64 {
        self.inbox.told()
    }

    #[cfg(test)]
    pub(crate) fn fail_reads(&self, count: usize) {
        self.failing
            .store(count, std::sync::atomic::Ordering::SeqCst);
    }

    /// Fails while [`fail_reads`](Self::fail_reads) has failures left.
    #[cfg(test)]
    fn fail_if_told(&self) -> Result<(), engine_api::ApiError> {
        use std::sync::atomic::Ordering::SeqCst;
        let left = self
            .failing
            .try_update(SeqCst, SeqCst, |left| left.checked_sub(1));
        match left {
            Ok(_) => Err(engine_api::ApiError::Busy),
            Err(_) => Ok(()),
        }
    }

    fn unchecked(&self) -> MutexGuard<'_, Option<check::Unchecked>> {
        self.unchecked.lock().expect("unchecked mutex poisoned")
    }

    /// Whether a list is still to be compared.
    pub(crate) fn owes_check(&self) -> bool {
        self.unchecked().is_some()
    }

    fn out(&self) -> MutexGuard<'_, out::Out> {
        self.out.lock().expect("feed output mutex poisoned")
    }
}

impl<P: Provider> App<P> {
    /// Whether [`list_feed_next`](Self::list_feed_next) answers in this core.
    pub fn offers_list_feed(&self) -> bool {
        self.list_feed.mode == ListFeedMode::Drawn
    }

    /// Waits until the list on screen or the folder pane is not what a host that has `seen`
    /// holds, and returns what it lacks. `None` at once when no host is to draw from the feed.
    ///
    /// One host calls this, again and again, on a task of its own: never on a thread that draws
    /// (`docs/waiting.md`). It may stop waiting at any moment and lose nothing. Opening a list
    /// and asking for more rows are the intents they always were
    /// ([`Intent::SelectFolder`](crate::Intent::SelectFolder),
    /// [`Intent::ShowMore`](crate::Intent::ShowMore)); their answer comes from here.
    pub async fn list_feed_next(&self, seen: Seen) -> Option<FeedUpdate> {
        if !self.offers_list_feed() {
            return None;
        }
        loop {
            let read = self.catch_up().await;
            let update = self.list_feed.out().take(seen);
            if update.is_some() {
                return update;
            }
            let next = self.list_feed.inbox.next();
            if read {
                next.await;
            } else {
                let _ = tokio::time::timeout(READ_AGAIN, next).await;
            }
        }
    }

    /// Whether a host draws the list on screen from the feed, which then owns what is done to a
    /// selection in it.
    pub(crate) fn draws_from_feed(&self) -> bool {
        self.offers_list_feed() && self.feeds(&self.asked())
    }
}

#[cfg(test)]
mod answer_tests;
#[cfg(test)]
pub(crate) mod host_fake;
#[cfg(test)]
mod removal_tests;
#[cfg(test)]
mod shadow_tests;
#[cfg(test)]
mod tests;
