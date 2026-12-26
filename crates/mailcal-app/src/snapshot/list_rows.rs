//! The mailbox list's rows: the cached store read a snapshot projects, and how it is keyed,
//! filled and dropped. Split from the parent module for the 500-line limit.

use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use engine_api::{AccountId, MailListRow, Provider};
use mailcal_rules::ListView;

use super::InView;
use crate::{App, CachedRows};

/// The rows one load answered with.
pub(crate) struct LoadedRows {
    pub(crate) rows: Arc<Vec<Arc<MailListRow>>>,
    /// Whether the store may hold more than these ([`CachedRows::cut`]).
    pub(crate) cut: bool,
}

impl<P: Provider> App<P> {
    /// The windowed rows for projection: the [`load_rows`](Self::load_rows) set with any
    /// **optimistically removed** rows filtered out. A hide the store shows has landed is pruned
    /// here ([`prune_hidden_rows`](Self::prune_hidden_rows)), so the set self-prunes and a
    /// message that legitimately returns is shown again. The hot path (nothing hidden) returns
    /// the shared cache untouched.
    pub(crate) async fn cached_rows(
        &self,
        accounts: &[AccountId],
        in_view: &InView,
        window: usize,
    ) -> LoadedRows {
        let LoadedRows { rows: base, cut } = self.load_rows(accounts, in_view, window).await;
        if self.pending_hidden_keys().is_empty() {
            return LoadedRows { rows: base, cut };
        }
        let hidden = self.prune_hidden_rows(accounts, &base);
        let rows = Arc::new(
            base.iter()
                .filter(|row| {
                    !hidden.contains(&(
                        row.account.as_str().to_owned(),
                        row.mail.key.as_str().to_owned(),
                    ))
                })
                .cloned()
                .collect(),
        );
        LoadedRows { rows, cut }
    }

    /// The newest `window` rows of the view, from the in-memory cache; one ordered store read on
    /// first use, reused for every later navigation of the same view.
    ///
    /// A folder view and the unified inboxes read the newest `window` rows **filed in the
    /// mailboxes in view**, so a quiet folder lists its mail however busy the rest of its account
    /// is; an account's all-mail reads the newest `window` rows of the account.
    ///
    /// A cached load is reused when it was read for exactly these accounts and mailboxes at a
    /// **deeper or equal** window (a wider window is a superset: the extra newest rows are
    /// harmless, the view truncates). A deeper [`Intent::ShowMore`] than the cache holds reads
    /// only the rows under the cached ones where the list is read in pages
    /// ([`CachedRows::end`]), and reloads otherwise; another folder or set of accounts reloads.
    /// [`drop_list_rows`](Self::drop_list_rows) drops it after a sync so it never
    /// serves stale rows.
    async fn load_rows(
        &self,
        accounts: &[AccountId],
        in_view: &InView,
        window: usize,
    ) -> LoadedRows {
        let mailboxes = in_view.mailboxes();
        let view = self.list_view();
        // The cache generation is taken before the cache is looked at, so that rows continued
        // from it are published only while nothing has changed since they were read.
        let generation = self.row_cache_generation.load(Ordering::SeqCst);
        let held = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_ref()
            .filter(|cached| cached.lists(accounts, mailboxes.as_deref(), view))
            .cloned();
        if let Some(cached) = &held
            && cached.window >= window
        {
            return LoadedRows {
                rows: Arc::clone(&cached.rows),
                cut: cached.cut,
            };
        }
        // Miss: read from the store without holding the lock across the await. This is one
        // indexed read of the projected rows not held yet; no payload is opened to draw a list
        // row. Each row is wrapped in its own `Arc` so a rebuild pairs it with its view flags by
        // bumping the `Arc` rather than deep-copying it.
        let held = held.filter(|cached| cached.end.is_some());
        let load_start = Instant::now();
        let read = match (&held, mailboxes.as_deref()) {
            (Some(above), Some(pairs)) => {
                let limit = window.saturating_sub(above.rows.len());
                self.engine
                    .mailbox_page(pairs, above.end.as_ref(), limit)
                    .await
            }
            // Newest on top and unfiltered, this is the newest-first read of the folder or
            // account.
            _ => {
                self.read_listed(accounts, mailboxes.as_deref(), view, window)
                    .await
            }
        };
        let page: Vec<Arc<MailListRow>> =
            read.unwrap_or_default().into_iter().map(Arc::new).collect();
        log::debug!(
            "list rows: read {} row(s) for window {window} in {}ms (cache miss)",
            page.len(),
            load_start.elapsed().as_millis(),
        );
        let (rows, members, completed) = match held {
            Some(above) => above.followed_by(page),
            None => (page, Vec::new(), 0),
        };
        let rows = Arc::new(rows);
        // If the store returned fewer rows than the window asked for, this IS everything the
        // accounts hold; cache it as satisfying an *unbounded* window, so scrolling deeper
        // reuses it instead of re-reading the same full set every step.
        let cut = rows.len() >= window;
        let effective_window = if cut { window } else { usize::MAX };
        let paged = cut && mailboxes.is_some() && view == ListView::default();
        let end = rows.last().filter(|_| paged).map(|row| row.place());
        // Only publish this load if no sync invalidated the cache while it was in flight;
        // otherwise a slow pre-sync read could land *after* the invalidation and resurrect stale
        // rows. On a mismatch, return the freshly-read rows for this one snapshot without caching
        // them; the sync that bumped the generation rebuilds from its own fresh read.
        if self.row_cache_generation.load(Ordering::SeqCst) == generation {
            *self.row_cache.lock().expect("row-cache mutex poisoned") = Some(CachedRows {
                accounts: accounts.to_vec(),
                mailboxes,
                window: effective_window,
                view,
                rows: Arc::clone(&rows),
                members: Arc::new(members),
                completed,
                cut,
                end,
            });
            // The store read landed, so the list is held in memory again and the live path may
            // splice into it once more.
            self.row_cache_dropped.store(false, Ordering::SeqCst);
        }
        LoadedRows { rows, cut }
    }

    /// Drops everything kept of the list after `account`'s mail changed in the store in a way no
    /// sync commit reports: the user's own edit, a prune.
    pub(crate) fn invalidate_list_cache(&self, account: &AccountId) {
        self.folder_counts.mail_changed(account, None);
        self.drop_list_rows();
    }

    /// Drops the cached rows so the next snapshot reads them again, and leaves the folder counts:
    /// for a list sorted or narrowed differently, for previews warmed, and after a sync, whose
    /// commits have each said which folder changed
    /// ([`note_mail_commit`](Self::note_mail_commit)). The read it forces is one indexed query
    /// for the window on screen, which is why it is not per account.
    pub(crate) fn drop_list_rows(&self) {
        self.row_cache_generation.fetch_add(1, Ordering::SeqCst);
        *self.row_cache.lock().expect("row-cache mutex poisoned") = None;
        // Mark it, don't just drop it: the live path must be able to tell "we dropped this" from
        // "we never loaded it"; see `App::row_cache_dropped`.
        self.row_cache_dropped.store(true, Ordering::SeqCst);
        self.drop_label_books();
    }

    /// Whether the shown list's rows are currently held in memory.
    #[cfg(test)]
    pub(crate) fn list_cache_is_loaded(&self) -> bool {
        self.row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .is_some()
    }

    /// The conversation members the cached load already holds, and for how many rows of `base`,
    /// from the top, they were read ([`CachedRows::completed`]); none when `base` is not the
    /// cached rows. A [`ShowMore`](crate::Intent::ShowMore) step then reads the store only for
    /// the conversations of the rows it added.
    pub(crate) fn completed_members(
        &self,
        base: &Arc<Vec<Arc<MailListRow>>>,
    ) -> (Arc<Vec<Arc<MailListRow>>>, usize) {
        let cache = self.row_cache.lock().expect("row-cache mutex poisoned");
        cache
            .as_ref()
            .filter(|cached| cached.completed > 0 && Arc::ptr_eq(&cached.rows, base))
            .map_or_else(Default::default, |cached| {
                (Arc::clone(&cached.members), cached.completed)
            })
    }

    /// Keeps the conversation members a threaded rebuild completed, beside the cached rows.
    ///
    /// The live path re-projects a list from the cache alone and cannot read the store, so a
    /// member filed outside the folder (the owner's Sent reply) has to be there for a conversation
    /// to stay one row instead of collapsing to its folder's message. The members are kept apart
    /// from the rows, which stay the view's own. Dropped when a sync invalidated the cache, or
    /// another view or a different depth replaced it, while the members were being read.
    ///
    /// `completed_for` is the very rows the members were read for, when that was the whole
    /// cached load: the cache is then marked completed, and [`completed_members`] hands the
    /// members back to the next read of it.
    ///
    /// [`completed_members`]: Self::completed_members
    pub(crate) fn keep_thread_members(
        &self,
        accounts: &[AccountId],
        in_view: &InView,
        generation: u64,
        window: usize,
        members: Vec<Arc<MailListRow>>,
        completed_for: Option<&Arc<Vec<Arc<MailListRow>>>>,
    ) {
        let mailboxes = in_view.mailboxes();
        let mut cache = self.row_cache.lock().expect("row-cache mutex poisoned");
        let Some(cached) = cache.as_mut() else {
            return;
        };
        // A cache read at least as deep as the caller's answers it (`serves`), and its rows hold
        // every thread the caller's window touched; only a shallower one was read for less.
        if self.row_cache_generation.load(Ordering::SeqCst) != generation
            || cached.accounts != accounts
            || !cached.reads(mailboxes.as_deref())
            || cached.window < window
        {
            return;
        }
        let known: HashSet<(&str, &str)> = cached
            .rows
            .iter()
            .chain(cached.members.iter())
            .map(|row| (row.account.as_str(), row.mail.key.as_str()))
            .collect();
        let fresh: Vec<Arc<MailListRow>> = members
            .into_iter()
            .filter(|row| !known.contains(&(row.account.as_str(), row.mail.key.as_str())))
            .collect();
        if completed_for.is_some_and(|rows| Arc::ptr_eq(rows, &cached.rows)) {
            cached.completed = cached.rows.len();
        }
        if fresh.is_empty() {
            return;
        }
        let mut all = cached.members.as_ref().clone();
        all.extend(fresh);
        cached.members = Arc::new(all);
    }
}
