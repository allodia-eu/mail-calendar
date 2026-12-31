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

use engine_api::{AccountId, CanonicalEmail, MailListRow, MailboxRole, Provider};
use mailcal_rules::search_scope_menu;
use mailcal_viewmodel::{AccountMessage, AccountRow, MailboxListSnapshot, ViewMode, view};

use crate::{
    App, Scope,
    window::{Reach, further},
};

mod asked;
pub(crate) mod count;
mod explain;
mod in_view;
mod list_rows;
mod total;

pub(crate) use asked::Asked;
use count::Uncounted;
pub(crate) use in_view::InView;
use list_rows::LoadedRows;
pub(crate) use total::{TotalOf, total};

/// A list as it was built.
struct Drawn {
    snapshot: MailboxListSnapshot,
    /// Whether the store may hold more than was read ([`LoadedRows::cut`]).
    cut: bool,
    uncounted: Uncounted,
}

impl Drawn {
    /// A list that holds everything it is about.
    fn all(snapshot: MailboxListSnapshot) -> Self {
        Self {
            snapshot,
            cut: false,
            uncounted: Uncounted::default(),
        }
    }
}

/// What a list that reached the screen leaves to do.
struct Published {
    uncounted: Uncounted,
    /// The senders whose photos nobody has looked up yet.
    unresolved: Vec<CanonicalEmail>,
}

impl<P: Provider> App<P> {
    /// Reads the accounts in view and projects them into the mailbox-list snapshot; ranked
    /// search when a query is active, else the unified all-inboxes (no account selected) or one
    /// account's folder view; then signals [`Surface::MailboxList`].
    ///
    /// Returns once the rows are on screen. What the list needs a folder counted for follows on
    /// its own ([`count`]): a caller that goes on to send a change or to download a folder does
    /// not wait for a count.
    pub(super) async fn rebuild_snapshot(&self) {
        let asked = self.asked();
        self.rebuild_snapshot_for(&asked).await;
    }

    /// [`rebuild_snapshot`](Self::rebuild_snapshot) for the list `asked` names: published
    /// **only** if it is still the one to show when it is done.
    ///
    /// `asked` is a parameter rather than a read at the top because it is what an in-flight
    /// rebuild carries: handing a test the one an *older* rebuild read reproduces a race exactly,
    /// without having to win a scheduling coin-toss for it.
    pub(crate) async fn rebuild_snapshot_for(&self, asked: &Asked) {
        // A filter belongs to the list it was set on; this one is what shows now.
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .forget_elsewhere(&asked.scope);
        self.list_feed.redraw();
        let Some(published) = self.publish_list(asked).await else {
            return;
        };
        self.count_after_rows(asked, published.uncounted).await;
        self.resolve_sender_photos(published.unresolved).await;
    }

    /// Builds the list once and publishes it, unless it was superseded meanwhile (`None`).
    async fn publish_list(&self, asked: &Asked) -> Option<Published> {
        crate::reading_trace::switch_rebuild_started();
        let start = Instant::now();
        let told = self.list_feed.told();
        let account_rows = self.account_rows().await;
        let rows_read = start.elapsed();
        let (scope, mode) = (&asked.scope, asked.mode);
        let view_generation = self.list_view_generation();
        let reach = self.begin_build();

        let mut drawn = if matches!(scope, Scope::Outbox) {
            // The Outbox is not a place on a server, so there is no mail query to run: the
            // pane fields and the queued list are the whole snapshot. Running one anyway
            // would answer a click on the Outbox with the unified inbox, since that scope
            // names no account and no folder either.
            Drawn::all(self.outbox_snapshot(&account_rows, mode).await)
        } else if let Some(query) = &asked.query {
            Drawn::all(
                self.search_snapshot(scope.account(), scope.folder(), query, mode, &account_rows)
                    .await,
            )
        } else {
            self.mailbox_snapshot(asked, &account_rows, reach).await
        };
        let snapshot = &mut drawn.snapshot;
        let listed = start.elapsed();
        let rows = snapshot.rows.len();
        let total = snapshot.total;
        snapshot.places = self.all_account_places(&account_rows).await;
        snapshot.search_scopes =
            search_scope_menu(self.search_state().scope, scope.account().is_some());
        self.restamp_expansion(snapshot);
        // Fills in the photos already known, and reports the senders nobody has looked up
        // yet. A map read per row: the fetch that answers the rest happens after the
        // snapshot is published, so a face arriving never delays the list appearing.
        let unresolved = self.attach_photos(&mut snapshot.rows);
        // Asked again under the list's own lock, where an older build of the same list finds that
        // a newer one is on screen already.
        let current = self.still_asked(asked)
            && self.list_view_generation() == view_generation
            && self.mailbox_list.publish_if(drawn.snapshot, || {
                self.finish_build(asked.epoch, reach, rows, drawn.cut)
            });
        if !current {
            // The row COUNT, never the query: a search term is the user's own words and a
            // length is all a reader needs to tell a dropped list from a published one.
            log::info!(
                "rebuild_snapshot: {rows} row(s) superseded by a newer list after {}ms, dropped",
                start.elapsed().as_millis(),
            );
            return None;
        }
        crate::reading_trace::switch_published();
        // Where the time went, for the next "opening a folder is slow" report: the account rows,
        // the list itself (rows, folders, what it says about itself), then the places and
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
        self.leave_unchecked(asked, told);
        Some(Published {
            uncounted: drawn.uncounted,
            unresolved,
        })
    }

    /// The mailbox list `asked` names.
    ///
    /// The scope names one account's folder view, or the unified "all inboxes", where
    /// every account contributes and each one's INBOX is what counts as in view. Either way the
    /// rows are one ordered read of the mailboxes in view (the whole accounts for an all-mail
    /// view). The flat list shows the in-view ones; the threaded list shows the conversations
    /// that touch them, each carrying its other messages (the owner's Sent replies) from the
    /// rest of the mailbox.
    ///
    /// A few long conversations can fill the load and make few rows, or none that a further page
    /// asked for. The list then reads further, twice as far each time, until it shows the rows
    /// it has to, holds everything there is, or is no longer the list to show.
    async fn mailbox_snapshot(
        &self,
        asked: &Asked,
        account_rows: &[AccountRow],
        reach: Reach,
    ) -> Drawn {
        let mode = asked.mode;
        let (selected, folder) = (asked.scope.account(), asked.scope.folder());
        let (accounts, in_view) = self.view_scope(selected, folder).await;
        let folders = match selected {
            Some(account) => self.engine.mailboxes(account).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let account_folders = self.all_account_folders(account_rows).await;
        let list_view = self.list_view();
        let mut window = reach.messages;
        let (items, cut, mut snapshot) = loop {
            let (items, cut) = self
                .list_items(&accounts, &in_view, account_rows, mode, window)
                .await;
            let snapshot = view::build_sorted(
                &items,
                &folders,
                account_rows,
                account_folders.clone(),
                (selected.map(AccountId::as_str), folder),
                mode,
                list_view.sort,
                reach.limit,
            );
            if !cut || snapshot.rows.len() >= reach.rows {
                break (items, cut, snapshot);
            }
            window = further(window);
            if !self.still_asked(asked) || !self.deepen_load(asked.epoch, window) {
                break (items, cut, snapshot);
            }
        };
        let of = TotalOf::listed(&accounts, in_view.mailboxes(), list_view.filter, mode);
        let total = self.set_total(&mut snapshot, cut, of);
        self.attach_message_labels(&mut snapshot.rows, &items, account_rows)
            .await;
        crate::list_view::describe(&mut snapshot, list_view);
        // Set after the build: the Outbox belongs to the pane, not to the list `view::build`
        // shapes, and that call already carries eight arguments.
        snapshot.outbox = self.all_queued_sends(account_rows).await;
        let notice = self
            .explain_list(&mut snapshot, selected, folder, &accounts, &folders)
            .await;
        crate::list_view::explain_filtered(&mut snapshot);
        Drawn {
            snapshot,
            cut,
            uncounted: Uncounted { notice, total },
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
    pub(crate) async fn view_scope(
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
    ///
    /// The flag beside them is [`LoadedRows::cut`]: the store may hold more than was read.
    async fn list_items(
        &self,
        accounts: &[AccountId],
        in_view: &InView,
        account_rows: &[AccountRow],
        mode: ViewMode,
        window: usize,
    ) -> (Vec<AccountMessage>, bool) {
        let LoadedRows { rows: base, cut } = self.cached_rows(accounts, in_view, window).await;
        let mut items: Vec<AccountMessage> = base
            .iter()
            .map(|row| account_message(in_view, account_rows, row))
            .collect();
        if mode != ViewMode::Threaded {
            return (items, cut);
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
        // A step that added rows asks about the conversations of those rows alone.
        let (members, completed) = self.completed_members(&base);
        items.extend(members.iter().map(member_message));
        if completed == base.len() {
            return (items, cut);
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
        let (above, added) = base.split_at(completed);
        let known = threads_of(above);
        let threads: HashSet<&str> = threads_of(added).difference(&known).copied().collect();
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
        (items, cut)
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

/// The conversations `rows` belong to.
fn threads_of(rows: &[Arc<MailListRow>]) -> HashSet<&str> {
    rows.iter()
        .filter_map(|row| row.mail.thread_id.as_ref())
        .map(engine_api::ThreadId::as_str)
        .collect()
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
    is_outgoing(row, owner) && !mailcal_rules::is_draft(&row.keywords)
}

#[cfg(test)]
#[path = "snapshot_sent_tests.rs"]
mod sent_tests;
