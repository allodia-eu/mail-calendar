//! Mailbox-list snapshot building: project the accounts in view into the
//! [`MailboxListSnapshot`] the host renders and signal [`Surface::MailboxList`]. Split out of
//! `lib.rs` to keep it under the 500-line limit; an `impl App` block reusing the runtime's
//! fields. Search has its own projection in [`snapshot_search`](crate::snapshot_search).
//!
//! **The unified inbox and one account's folder are the same projection.** They differ only in
//! which accounts the rows come from and which of those rows count as *in view*: a predicate
//! ([`InView`]) rather than a second code path. Two projections meant two answers to "what is a
//! conversation here", and the second one quietly dropped each conversation's out-of-view members,
//! which is how a thread row collapsed to a flat row and lost its expansion.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use engine_api::{AccountId, Keyword, MailListRow, MailboxRole, Provider, SystemKeyword};
use mailcal_viewmodel::{
    AccountMessage, AccountRow, MailboxListSnapshot, ViewMode, search_scope_menu, view,
};

use crate::{App, Scope};

mod in_view;
mod list_rows;

pub(crate) use in_view::InView;

impl<P: Provider> App<P> {
    /// Reads the accounts in view and projects them into the mailbox-list snapshot; ranked
    /// search when a query is active, else the unified all-inboxes (no account selected) or one
    /// account's folder view; then signals [`Surface::MailboxList`].
    pub(super) async fn rebuild_snapshot(&self) {
        // The search is captured here rather than deeper in: this rebuild answers it as it
        // stands now and spends the next store reads doing so. Query and generation travel
        // together into `rebuild_snapshot_for`, which re-checks the generation before
        // publishing; see [`set_search`](Self::set_search) for what that defends against.
        let search = self.search_state();
        self.rebuild_snapshot_for(search.query.as_deref(), search.generation)
            .await;
    }

    /// [`rebuild_snapshot`](Self::rebuild_snapshot) for one captured search: the list is built,
    /// then published **only** if no newer search has landed while it was being built.
    ///
    /// The query and its generation are parameters rather than reads at the top because
    /// together they are what an in-flight rebuild carries, and handing a test the pair an
    /// *older* one carried reproduces the race exactly, without having to win a scheduling
    /// coin-toss for it.
    pub(crate) async fn rebuild_snapshot_for(&self, query: Option<&str>, generation: u64) {
        // One read of one lock: the account and the folder are one value, so a snapshot can
        // never pair a folder key with an account that was not showing it.
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        let mode = *self.view_mode.lock().expect("view-mode mutex poisoned");
        // A filter belongs to the list it was set on; this one is what shows now.
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .forget_elsewhere(&scope);
        self.rebuild_snapshot_in(&scope, mode, query, generation)
            .await;
    }

    /// [`rebuild_snapshot_for`](Self::rebuild_snapshot_for) for the selection it read: the list
    /// is published **only** if the list is still showing `scope` in `mode` when it is done.
    ///
    /// Rebuilds run concurrently, a sync's next to the one a click started, and finish in any
    /// order. One begun for the folder being left can finish after the folder just opened, and
    /// publishing it would put the user back where they came from. The selection is a parameter
    /// for the reason the search is: handing a test the one an older rebuild read reproduces
    /// that race exactly.
    pub(crate) async fn rebuild_snapshot_in(
        &self,
        scope: &Scope,
        mode: ViewMode,
        query: Option<&str>,
        generation: u64,
    ) {
        crate::reading_trace::switch_rebuild_started();
        let start = Instant::now();
        let account_rows = self.account_rows().await;
        let rows_read = start.elapsed();
        let scope = scope.clone();
        let view_generation = self.list_view_generation();
        let limit = self.visible_limit();
        let window = self.load_window();

        let mut snapshot = if matches!(scope, Scope::Outbox) {
            // The Outbox is not a place on a server, so there is no mail query to run: the
            // pane fields and the queued list are the whole snapshot. Running one anyway
            // would answer a click on the Outbox with the unified inbox, since that scope
            // names no account and no folder either.
            self.outbox_snapshot(&account_rows, mode).await
        } else if let Some(query) = query {
            self.search_snapshot(scope.account(), scope.folder(), query, mode, &account_rows)
                .await
        } else {
            self.mailbox_snapshot(
                scope.account(),
                scope.folder(),
                mode,
                &account_rows,
                limit,
                window,
            )
            .await
        };
        let listed = start.elapsed();
        let rows = snapshot.rows.len();
        let total = snapshot.total;
        snapshot.places = self.all_account_places(&account_rows).await;
        snapshot.search_scopes =
            search_scope_menu(self.search_state().scope, scope.account().is_some());
        self.restamp_expansion(&mut snapshot);
        // Fills in the photos already known, and reports the senders nobody has looked up
        // yet. A map read per row: the fetch that answers the rest happens after the
        // snapshot is published, so a face arriving never delays the list appearing.
        let unresolved = self.attach_photos(&mut snapshot);
        if self.search_state().generation != generation {
            // The row COUNT, never the query: a search term is the user's own words and a
            // length is all a reader needs to tell a dropped list from a published one.
            log::info!(
                "rebuild_snapshot: {rows} row(s) superseded by a newer search after {}ms, \
                 dropped",
                start.elapsed().as_millis(),
            );
            return;
        }
        if *self.scope.lock().expect("scope mutex poisoned") != scope
            || *self.view_mode.lock().expect("view-mode mutex poisoned") != mode
            || self.list_view_generation() != view_generation
        {
            log::info!(
                "rebuild_snapshot: {rows} row(s) superseded by a newer selection after {}ms, \
                 dropped",
                start.elapsed().as_millis(),
            );
            return;
        }
        crate::reading_trace::switch_published();
        self.mailbox_list.publish(snapshot);
        // Where the time went, for the next "opening a folder is slow" report: the account rows,
        // the list itself (rows, folders, the "more on the server" check), then the places and
        // the photos. The list's own reads log their share at `debug` in `list_rows`.
        log::debug!(
            "rebuild_snapshot phases, cumulative: account rows {}ms, list {}ms, all {}ms",
            rows_read.as_millis(),
            listed.as_millis(),
            start.elapsed().as_millis(),
        );
        log::info!(
            "rebuild_snapshot: {rows} row(s) of {total} in {}ms",
            start.elapsed().as_millis(),
        );
        self.resolve_sender_photos(unresolved).await;
    }

    /// The mailbox list for the current selection.
    ///
    /// `selected` names one account's folder view; `None` is the unified "all inboxes", where
    /// every account contributes and each one's INBOX is what counts as in view. Either way the
    /// rows are one ordered read of the mailboxes in view (the whole accounts for an all-mail
    /// view). The flat list shows the in-view ones; the threaded list shows the conversations
    /// that touch them, each carrying its other messages (the owner's Sent replies) from the
    /// rest of the mailbox.
    async fn mailbox_snapshot(
        &self,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        mode: ViewMode,
        account_rows: &[AccountRow],
        limit: usize,
        window: usize,
    ) -> MailboxListSnapshot {
        let (accounts, in_view) = self.view_scope(selected, folder).await;
        let items = self
            .list_items(&accounts, &in_view, account_rows, mode, window)
            .await;
        let folders = match selected {
            Some(account) => self.engine.mailboxes(account).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let account_folders = self.all_account_folders(account_rows).await;
        let list_view = self.list_view();
        let mut snapshot = view::build_sorted(
            &items,
            &folders,
            account_rows,
            account_folders,
            (selected.map(AccountId::as_str), folder),
            mode,
            list_view.sort,
            limit,
        );
        snapshot.total = match list_view.filter {
            // A filtered folder's own count: the folder's, or its window's, would offer rows the
            // filter keeps out.
            Some(filter) if mode == ViewMode::Flat => {
                let counted = self
                    .count_listed(&accounts, in_view.mailboxes().as_deref(), filter)
                    .await;
                snapshot.total.max(counted.unwrap_or_default())
            }
            _ => {
                self.uncapped_total(snapshot.total, selected, folder, &accounts, mode, &in_view)
                    .await
            }
        };
        self.attach_message_labels(&mut snapshot, &items, account_rows)
            .await;
        crate::list_view::describe(&mut snapshot, list_view);
        // Set after the build rather than threaded through it: the Outbox belongs to the
        // pane, not to the list `view::build` shapes, and that call already carries eight
        // arguments of list.
        snapshot.outbox = self.all_queued_sends(account_rows).await;
        let explain_start = Instant::now();
        self.explain_list(&mut snapshot, selected, folder, &accounts, &folders)
            .await;
        crate::list_view::explain_filtered(&mut snapshot);
        // Reads the device's folder counts (one grouped scan of the whole account), so it is
        // timed apart from the rows: it costs the account's size, not the folder's.
        log::debug!("explain_list: {}ms", explain_start.elapsed().as_millis());
        snapshot
    }

    /// The count a flat list reports as `total`. The build counts the rows it was handed, and a
    /// folder larger than the load window hands it a full window, so that count would read the
    /// window instead of the folder until the first `ShowMore`. When the window is full the
    /// store's own count of the folder (of each account's inbox, in the unified view) replaces
    /// it, one count per mailbox and no rows. A threaded list counts conversations, which the
    /// store has no count of, so it keeps the build's.
    async fn uncapped_total(
        &self,
        built: usize,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        accounts: &[AccountId],
        mode: ViewMode,
        in_view: &InView,
    ) -> usize {
        // Fullness is the store read's own: the cached load filled its window. Not the rows the
        // list shows, which optimistic hides thin out.
        let full = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_ref()
            .filter(|cached| cached.reads(in_view.mailboxes().as_deref()))
            .is_some_and(|cached| cached.window != usize::MAX);
        if mode != ViewMode::Flat || !full {
            self.remember_full_total(in_view, None);
            return built;
        }
        let mut mailboxes = Vec::new();
        match (selected, folder) {
            (Some(account), Some(key)) => mailboxes.push((account.clone(), key.to_owned())),
            (None, _) => {
                for account in accounts {
                    if let Some(inbox) = self.inbox_key(account).await {
                        mailboxes.push((account.clone(), inbox));
                    }
                }
            }
            // The account's whole mailbox has no single folder to count.
            (Some(_), None) => return built,
        }
        let mut counted = 0usize;
        for (account, key) in mailboxes {
            let Ok(mailbox) = engine_api::MailboxId::try_from(key.as_str()) else {
                return built;
            };
            let Ok(counts) = self.engine.mailbox_counts_of(&account, &mailbox).await else {
                return built;
            };
            counted = counted.saturating_add(counts.total);
        }
        let counted = built.max(counted);
        self.remember_full_total(in_view, Some(counted));
        counted
    }

    /// Keeps `total` with the cached load it was counted for, for the live path to report.
    fn remember_full_total(&self, in_view: &InView, total: Option<usize>) {
        if let Some(cached) = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_mut()
            .filter(|cached| cached.reads(in_view.mailboxes().as_deref()))
        {
            cached.full_total = total;
        }
    }

    /// The Outbox view: the pane, and the queued sends. No mail is read.
    ///
    /// The pane fields are filled as any other view fills them, because the pane is on
    /// screen in all of them (`docs/folder-pane.md`, rule 1): a defaulted `unified_unread`
    /// would take the All Inboxes badge away for as long as the Outbox is open, and a
    /// defaulted `mode` would tell a client the user had switched to a flat list.
    async fn outbox_snapshot(
        &self,
        account_rows: &[AccountRow],
        mode: ViewMode,
    ) -> MailboxListSnapshot {
        let account_folders = self.all_account_folders(account_rows).await;
        MailboxListSnapshot {
            accounts: account_rows.to_vec(),
            unified_unread: mailcal_viewmodel::unified_unread(&account_folders),
            account_folders,
            mode,
            showing_outbox: true,
            outbox: self.all_queued_sends(account_rows).await,
            ..Default::default()
        }
    }

    /// The accounts the shown list draws from, and which of their rows are in view.
    async fn view_scope(
        &self,
        selected: Option<&AccountId>,
        folder: Option<&str>,
    ) -> (Vec<AccountId>, InView) {
        let Some(account) = selected else {
            // The unified view: every account, each one's INBOX in view. An account with no
            // inbox key contributes rows but nothing in view, so nothing of it is shown.
            let mut inboxes = HashMap::new();
            let accounts = self.account_ids();
            for id in &accounts {
                if let Some(inbox) = self.inbox_key(id).await {
                    inboxes.insert(id.as_str().to_owned(), inbox);
                }
            }
            return (accounts, InView::inboxes(inboxes));
        };
        (vec![account.clone()], InView::folder(account, folder))
    }

    /// The projected items for the current view: the windowed rows, each tagged with whether it
    /// is in view and whether the owner sent it; **plus**, in the threaded view, every *other*
    /// member of the conversations the window touches, pulled from the store's thread index
    /// regardless of age.
    ///
    /// That completion is the point of the design: the date window decides which conversations
    /// appear, but an expanded thread still shows its whole history (a years-old reply included)
    /// even when older members fall outside the window. The flat view needs no completion; it
    /// lists messages, not conversations.
    async fn list_items(
        &self,
        accounts: &[AccountId],
        in_view: &InView,
        account_rows: &[AccountRow],
        mode: ViewMode,
        window: usize,
    ) -> Vec<AccountMessage> {
        let base = self.cached_rows(accounts, in_view, window).await;
        let mut items: Vec<AccountMessage> = base
            .iter()
            .map(|row| account_message(in_view, account_rows, row))
            .collect();
        if mode != ViewMode::Threaded {
            return items;
        }
        // A step that only grows the window, inside the load the cache already holds, asks
        // for the conversations of the very same rows: the store was asked once, for all of
        // them, and the cache kept the answer.
        // Under a filter a conversation's other members are shown but never place it: they are
        // not what the filter kept (`docs/list-view.md`).
        let filtered = self.list_view().filter.is_some();
        let member_message = |member: &Arc<MailListRow>| AccountMessage {
            in_scope: !filtered && in_view.holds(member),
            ..account_message(in_view, account_rows, member)
        };
        if let Some(members) = self.completed_members(&base) {
            items.extend(members.iter().map(member_message));
            return items;
        }
        // Complete each windowed conversation with the members that fall outside the window
        // (older replies, the owner's Sent copies filed elsewhere); in **one** indexed read for
        // all the shown threads, never one read per thread.
        // Keyed on `(account, key)`: a provider key is unique within an account, not across the
        // several a unified list spans.
        let present: HashSet<(&str, &str)> = base
            .iter()
            .map(|row| (row.account.as_str(), row.mail.key.as_str()))
            .collect();
        let hidden = self.pending_hidden_keys();
        let threads: HashSet<&str> = base
            .iter()
            .filter_map(|row| {
                row.mail
                    .thread_id
                    .as_ref()
                    .map(engine_api::ThreadId::as_str)
            })
            .collect();
        let completion_start = Instant::now();
        let generation = self.row_cache_generation.load(Ordering::SeqCst);
        let extra = self
            .engine
            .mail_on_threads(accounts, threads.iter().copied())
            .await
            .unwrap_or_default();
        log::debug!(
            "thread completion: {} thread(s) -> {} member(s) in {}ms",
            threads.len(),
            extra.len(),
            completion_start.elapsed().as_millis(),
        );
        let mut members = Vec::new();
        for member in extra {
            let key = (member.account.as_str(), member.mail.key.as_str());
            if present.contains(&key) || hidden.contains(&(key.0.to_owned(), key.1.to_owned())) {
                continue;
            }
            let member = Arc::new(member);
            items.push(member_message(&member));
            members.push(member);
        }
        self.keep_thread_members(accounts, in_view, generation, window, members, Some(&base));
        items
    }

    /// The provider key of `account`'s INBOX (resolved by role), or `None`.
    pub(crate) async fn inbox_key(&self, account: &AccountId) -> Option<String> {
        if let Some(key) = self
            .inbox_keys
            .lock()
            .expect("inbox-key mutex poisoned")
            .get(account.as_str())
            .cloned()
        {
            return Some(key);
        }
        let key = self
            .engine
            .mailboxes(account)
            .await
            .unwrap_or_default()
            .into_iter()
            .find(|mailbox| mailbox.role == Some(MailboxRole::Inbox))
            .map(|mailbox| mailbox.id.key().as_str().to_owned());
        if let Some(key) = &key {
            self.inbox_keys
                .lock()
                .expect("inbox-key mutex poisoned")
                .insert(account.as_str().to_owned(), key.clone());
        }
        key
    }
}

/// The owner address of the account `id`, from the switcher rows (its login identity), for
/// deciding which messages the account sent.
pub(crate) fn owner_email<'a>(account_rows: &'a [AccountRow], id: &str) -> Option<&'a str> {
    account_rows
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.email.as_str())
}

/// Pairs a projected row with the two flags only the app can decide: whether it is in the shown
/// view, and whether the account owner sent it. Shares the row by bumping its `Arc`.
pub(crate) fn account_message(
    in_view: &InView,
    account_rows: &[AccountRow],
    row: &Arc<MailListRow>,
) -> AccountMessage {
    let owner = owner_email(account_rows, row.account.as_str());
    AccountMessage {
        in_scope: in_view.holds(row),
        outgoing: is_sent(row, owner),
        row: Arc::clone(row),
    }
}

/// Whether `row` is the account owner's own mail: its `From` address is the owner's
/// (case-insensitive). Excludes it from new-mail notifications
/// ([`background_sync`](crate::background_sync)).
pub(crate) fn is_outgoing(row: &MailListRow, owner: Option<&str>) -> bool {
    owner.is_some_and(|owner| {
        row.mail
            .from_addr
            .as_deref()
            .is_some_and(|from| from.eq_ignore_ascii_case(owner))
    })
}

/// Whether the account owner sent `row`: their own mail, and not a draft, which carries their
/// address but has not gone anywhere. Drives the conversation's "Sent" badge.
pub(crate) fn is_sent(row: &MailListRow, owner: Option<&str>) -> bool {
    is_outgoing(row, owner)
        && !row
            .keywords
            .contains(&Keyword::system(SystemKeyword::Draft))
}

#[cfg(test)]
#[path = "snapshot_sent_tests.rs"]
mod sent_tests;
