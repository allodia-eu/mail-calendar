//! The counts that follow a list's rows.
//!
//! The store counts a folder by walking all of it, so nothing waits for that: a list that reached
//! the screen leaves what it needs counted here, and the count is taken by whoever runs
//! [`App::run_list_counts`], which draws the list again where the answer changes what it says.
//! Only the latest list is owed a count, so a folder the person has left is not walked.

use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

use engine_api::{AccountId, Mailbox, MailboxId, Provider};

use super::{
    Asked,
    total::{TotalOf, UncountedTotal},
};
use crate::{
    App,
    folder_counts::{FilteredList, FolderCount, holds_more},
};

/// What a list left uncounted when it was built, to be counted once it is shown.
#[derive(Debug, Default)]
pub(crate) struct Uncounted {
    /// The folder whose "older mail" notice needs a count, and whether the list carries it now.
    pub(super) notice: Option<(AccountId, Mailbox, bool)>,
    pub(super) total: Option<UncountedTotal>,
}

impl Uncounted {
    /// The folders to walk, each once: the one of the notice is the total's too.
    fn folders(&self) -> Vec<(&AccountId, &MailboxId)> {
        let mut folders: Vec<_> = self
            .notice
            .iter()
            .map(|(account, mailbox, _)| (account, &mailbox.id))
            .collect();
        if let Some(TotalOf::Folders(mailboxes)) = self.total.as_ref().map(|total| &total.of) {
            for (account, mailbox) in mailboxes {
                if !folders.contains(&(account, mailbox)) {
                    folders.push((account, mailbox));
                }
            }
        }
        folders
    }

    fn filtered(&self) -> Option<&FilteredList> {
        match &self.total.as_ref()?.of {
            TotalOf::Filtered(list) => Some(list),
            TotalOf::Folders(_) => None,
        }
    }
}

/// What starts [`App::run_list_counts`] off the caller's task.
#[derive(Clone)]
struct Runner(Arc<dyn Fn() + Send + Sync>);

impl core::fmt::Debug for Runner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Runner")
    }
}

/// The count the latest list is owed, and who takes it.
#[derive(Debug, Default)]
pub(crate) struct CountQueue(Mutex<Queue>);

#[derive(Debug, Default)]
struct Queue {
    owed: Option<(Asked, Uncounted)>,
    /// Whether someone is taking counts already, and will come to `owed` next.
    counting: bool,
    runner: Option<Runner>,
}

/// Who takes the count that was just left.
enum Taker {
    /// Nobody: there is none, or whoever is counting comes to it.
    Nobody,
    /// The caller, on a host that installed no runner.
    Caller,
    Runner(Runner),
}

impl CountQueue {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().expect("count-queue mutex poisoned")
    }

    /// Leaves the latest list's count, or that it needs none, in place of any earlier list's.
    /// `beside` is whether whoever counts has something to do after it.
    fn leave(&self, owed: Option<(Asked, Uncounted)>, beside: bool) -> Taker {
        let mut queue = self.queue();
        queue.owed = owed;
        if (queue.owed.is_none() && !beside) || queue.counting {
            return Taker::Nobody;
        }
        queue.counting = true;
        queue.runner.clone().map_or(Taker::Caller, Taker::Runner)
    }

    /// The next count to take. `None` ends the counting, decided under the same lock as
    /// [`leave`](Self::leave), so no count is left with nobody to take it.
    fn next(&self) -> Option<(Asked, Uncounted)> {
        let mut queue = self.queue();
        let owed = queue.owed.take();
        queue.counting = owed.is_some();
        owed
    }
}

impl<P: Provider> App<P> {
    /// Has `runner` start [`run_list_counts`](Self::run_list_counts) off its caller's task
    /// whenever a list is owed a count. Install it before the first list is built: without one, a
    /// rebuild takes the count itself and returns only then.
    pub fn set_list_count_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.folder_counts.queue.queue().runner = Some(Runner(Arc::new(runner)));
    }

    /// Counts what the list on screen left uncounted, and draws it again where that changes what
    /// it says, until no list is owed a count.
    pub async fn run_list_counts(&self) {
        let mut unresolved = Vec::new();
        while let Some((asked, uncounted)) = self.folder_counts.queue.next() {
            // The list drawn here is owed no count of its own: what changed under this one is
            // followed by a rebuild, which is.
            if self.count(&asked, &uncounted).await
                && let Some(published) = self.publish_list(&asked).await
            {
                unresolved = published.unresolved;
            }
        }
        self.resolve_sender_photos(unresolved).await;
        // Here, off the task of whoever drew the list, which may have a change to send. Boxed: it
        // is seldom asked for, and inline it would grow every rebuild's future.
        if self.list_feed.owes_check() {
            Box::pin(self.check_list()).await;
        }
    }

    /// Has what the list just shown for `asked` left uncounted counted, unless every count it
    /// needs still stands.
    pub(super) async fn count_after_rows(&self, asked: &Asked, uncounted: Uncounted) {
        let owed = self.needs_count(&uncounted) || self.says_otherwise(&uncounted);
        match self.folder_counts.queue.leave(
            owed.then(|| (asked.clone(), uncounted)),
            self.list_feed.owes_check(),
        ) {
            Taker::Nobody => {}
            Taker::Caller => self.run_list_counts().await,
            Taker::Runner(Runner(start)) => start(),
        }
    }

    /// The folders the count still to be taken would walk.
    #[cfg(test)]
    pub(crate) fn owed_walks(&self) -> Vec<(AccountId, MailboxId)> {
        let queue = self.folder_counts.queue.queue();
        let folders = queue.owed.iter().flat_map(|(_, owed)| owed.folders());
        folders
            .map(|(account, id)| (account.clone(), id.clone()))
            .collect()
    }

    fn needs_count(&self, uncounted: &Uncounted) -> bool {
        uncounted
            .folders()
            .into_iter()
            .any(|(account, id)| !self.folder_counts.folder(account, id).is_current())
            || uncounted
                .filtered()
                .is_some_and(|list| !self.folder_counts.filtered(list).is_current())
    }

    /// Whether the list `uncounted` was left by would say something else, built now.
    fn says_otherwise(&self, uncounted: &Uncounted) -> bool {
        let notice_moved = uncounted
            .notice
            .as_ref()
            .is_some_and(|(account, mailbox, shown)| {
                holds_more(mailbox, self.folder_counts.folder(account, &mailbox.id)) != *shown
            });
        notice_moved
            || uncounted
                .total
                .as_ref()
                .is_some_and(|total| total.moved(self.last_count(&total.of)))
    }

    /// Takes the counts `uncounted` names that no kept one still answers, walking each folder
    /// once, and stops where `asked` is no longer the list to show. Returns whether that list
    /// would now say something else.
    async fn count(&self, asked: &Asked, uncounted: &Uncounted) -> bool {
        let start = Instant::now();
        let mut walked = 0usize;
        for (account, id) in uncounted.folders() {
            if !self.still_asked(asked) {
                return false;
            }
            walked += usize::from(self.count_folder(account, id).await);
        }
        if let Some(list) = uncounted.filtered() {
            if !self.still_asked(asked) {
                return false;
            }
            walked += usize::from(self.count_filtered(list).await);
        }
        if walked > 0 {
            log::debug!(
                "counted {walked} shown folder(s) in {}ms",
                start.elapsed().as_millis()
            );
        }
        self.says_otherwise(uncounted)
    }

    /// Counts one folder, unless its kept count still stands, beside what the server says it
    /// holds. A failed read keeps nothing: the list goes on saying what it said, and its next
    /// rebuild asks again.
    async fn count_folder(&self, account: &AccountId, id: &MailboxId) -> bool {
        if self.folder_counts.folder(account, id).is_current() {
            return false;
        }
        let seen = self.folder_counts.look_at_folder(account, id);
        let counted = async {
            let folders = self.engine.mailboxes(account).await?;
            let Some(listed) = folders.iter().find(|mailbox| mailbox.id == *id) else {
                return Ok(None);
            };
            let held = self.engine.mailbox_counts_of(account, id).await?;
            Ok::<_, engine_api::ApiError>(Some(FolderCount::of(listed, held)))
        };
        match counted.await {
            Ok(Some(count)) => {
                self.folder_counts.keep_folder(account, id, seen, count);
                true
            }
            // Gone from the folder list since the rows were read.
            Ok(None) => false,
            Err(err) => {
                log::warn!("a shown folder could not be counted: {err}");
                false
            }
        }
    }

    async fn count_filtered(&self, list: &FilteredList) -> bool {
        if self.folder_counts.filtered(list).is_current() {
            return false;
        }
        let seen = self.folder_counts.look_at_filtered(list);
        let counted = self
            .count_listed(&list.accounts, list.mailboxes.as_deref(), list.filter)
            .await;
        if let Some(counted) = counted {
            self.folder_counts.keep_filtered(list, seen, counted);
        }
        counted.is_some()
    }
}
