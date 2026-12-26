//! Live mailbox-list updates from streamed sync commits.
//!
//! The async snapshot builder remains the authoritative path. This module handles the
//! synchronous [`SyncObserver`](engine_api::SyncObserver) callback by splicing the commit's
//! rows into the app's cached list and re-projecting the currently visible non-search view from
//! it, without re-reading the store.
//!
//! **The fast path may only publish a list it can build completely.** It re-projects the *whole*
//! visible list (every account of the unified inbox, not just the commit's) so a cache dropped
//! mid-pass (a reconcile pass tombstones rows it cannot name) would leave the list missing rows
//! until the authoritative rebuild restored them a second later. On screen that is the entire
//! list flashing to a shorter one and back. So a dropped cache is neither seeded from a delta nor
//! projected over: the update is skipped and the current snapshot stays up. See `App::row_cache`
//! and `tests_live_mailbox`.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::Ordering},
};

use engine_api::{AccountId, MailListRow, Message, Provider, ProviderKey, SyncCommit, ThreadId};
use mailcal_rules::{ListView, search_scope_menu};
use mailcal_viewmodel::{AccountMessage, AccountRow, attach_labels, view};

use crate::{
    App, CachedRows,
    snapshot::{InView, TotalOf, account_message, total},
};

impl<P: Provider> App<P> {
    /// Applies one streamed mail commit to the live cache and republishes the visible list.
    ///
    /// Enumerated upserts/removals are safe to splice immediately. Present-set tombstones
    /// only report a count, not keys, so those still fall back to the final authoritative
    /// rebuild after the sync pass.
    pub(crate) fn apply_live_mailbox_commit(&self, commit: &SyncCommit<'_>) -> bool {
        self.apply_live_mail_delta(
            commit.scope.account(),
            commit.upserted,
            commit.removed,
            commit.tombstoned,
        )
    }

    /// [`apply_live_mailbox_commit`](Self::apply_live_mailbox_commit) over the parts of a commit,
    /// so the rule can be driven from a test; `SyncCommit` is `#[non_exhaustive]`, so a test
    /// cannot build one.
    pub(crate) fn apply_live_mail_delta(
        &self,
        account: &AccountId,
        upserted: &[Message],
        removed: &[ProviderKey],
        tombstoned: usize,
    ) -> bool {
        if (upserted.is_empty() && removed.is_empty() && tombstoned == 0) || tombstoned > 0 {
            if tombstoned > 0 {
                self.drop_list_rows();
            }
            return false;
        }
        if !self.splice_live_rows(account, upserted, removed) {
            return false;
        }
        self.remove_confirmed_pending(account, removed);
        self.rebuild_live_mailbox_snapshot()
    }

    /// Splices one account's commit into the cached list, answering whether the cache could take
    /// it.
    ///
    /// A dropped cache is not an empty mailbox. Seeding one from this commit alone would make the
    /// whole list *look* like the delta; leave it dropped and let the store read that follows the
    /// pass reload it. A commit for an account the shown list does not span changes nothing on
    /// screen either, so it is likewise no reason to republish.
    fn splice_live_rows(
        &self,
        account: &AccountId,
        upserted: &[Message],
        removed: &[ProviderKey],
    ) -> bool {
        // A sorted or narrowed list is cut by the store in its own order, and a delta cannot say
        // where a row falls in it or whether it meets the filter: the pass's rebuild reads it.
        if self.list_view() != ListView::default() {
            return false;
        }
        let removed: HashSet<&str> = removed.iter().map(ProviderKey::as_str).collect();
        let view_accounts = self.live_view_accounts();
        let window = self.load_window();
        let in_view = self.live_in_view();
        let mailboxes = in_view.mailboxes();
        let mut cache = self.row_cache.lock().expect("row-cache mutex poisoned");
        if cache.is_none() {
            if self.row_cache_dropped.load(Ordering::SeqCst) {
                return false;
            }
            // Never loaded: this commit is all there is to show, and showing it as it streams is
            // exactly what this path exists for.
            *cache = Some(CachedRows::empty(view_accounts, mailboxes.clone(), window));
        }
        let Some(cached) = cache.as_mut() else {
            return false;
        };
        // A cache read for another folder is not this view's list: splicing into it would show
        // that folder's rows under this one's name. The store read that follows the pass
        // replaces it.
        if !cached.reads(mailboxes.as_deref()) || !cached.spans(account) {
            return false;
        }
        self.row_cache_generation.fetch_add(1, Ordering::SeqCst);
        let kept = |row: &&Arc<MailListRow>| {
            row.account.as_str() != account.as_str() || !removed.contains(row.mail.key.as_str())
        };
        let mut rows: Vec<Arc<MailListRow>> = cached.rows.iter().filter(kept).cloned().collect();
        let mut members: Vec<Arc<MailListRow>> =
            cached.members.iter().filter(kept).cloned().collect();
        // Projected here, through the engine's own projection, so a row spliced from a stream and
        // a row read back from the store are the same row.
        let (held, elsewhere): (Vec<MailListRow>, Vec<MailListRow>) = upserted
            .iter()
            .map(|message| MailListRow::project(account, message))
            .partition(|row| in_view.holds(row));
        for mut row in held {
            let (owner, key) = (row.account.clone(), row.mail.key.clone());
            let same = |other: &Arc<MailListRow>| other.account == owner && other.mail.key == key;
            let earlier = rows
                .iter()
                .position(same)
                .map(|at| rows[at].clone())
                .or_else(|| members.iter().find(|m| same(m)).cloned());
            members.retain(|m| !same(m));
            carry_over(&mut row, earlier.as_deref());
            match rows.iter().position(same) {
                Some(at) => rows[at] = Arc::new(row),
                None => rows.push(Arc::new(row)),
            }
        }
        // A message the view does not hold is not a row of it: a folder's list is the folder's
        // mail, so other mail arriving, or mail moving out, must not take a place in (or push a
        // row out of) the window. It stays only as a member of a conversation the list shows.
        // Their old places go first, so that a conversation whose only row here just moved out
        // is no conversation of the list any more and keeps no members.
        let mut moved = Vec::new();
        for mut row in elsewhere {
            let (owner, key) = (row.account.clone(), row.mail.key.clone());
            let same = |other: &Arc<MailListRow>| other.account == owner && other.mail.key == key;
            let earlier = rows
                .iter()
                .find(|r| same(r))
                .or_else(|| members.iter().find(|m| same(m)))
                .cloned();
            rows.retain(|r| !same(r));
            members.retain(|m| !same(m));
            carry_over(&mut row, earlier.as_deref());
            moved.push(row);
        }
        let threads: HashSet<ThreadId> = rows
            .iter()
            .filter_map(|row| row.mail.thread_id.clone())
            .collect();
        members.retain(|member| {
            member
                .mail
                .thread_id
                .as_ref()
                .is_some_and(|thread| threads.contains(thread))
        });
        for row in moved {
            if row
                .mail
                .thread_id
                .as_ref()
                .is_some_and(|thread| threads.contains(thread))
            {
                members.push(Arc::new(row));
            }
        }
        rows.sort_by(|a, b| {
            Reverse(a.mail.date_utc)
                .cmp(&Reverse(b.mail.date_utc))
                .then_with(|| {
                    (a.account.as_str(), a.mail.key.as_str())
                        .cmp(&(b.account.as_str(), b.mail.key.as_str()))
                })
        });
        if rows.len() > cached.window {
            rows.truncate(cached.window);
            cached.cut = true;
        }
        cached.rows = Arc::new(rows);
        cached.members = Arc::new(members);
        // A spliced row's conversation was not completed from the store.
        cached.completed = 0;
        cached.end = None;
        true
    }

    fn remove_confirmed_pending(&self, account: &AccountId, removed: &[ProviderKey]) {
        if removed.is_empty() {
            return;
        }
        let account = account.as_str();
        let removed: HashSet<&str> = removed.iter().map(ProviderKey::as_str).collect();
        self.pending_removals
            .lock()
            .expect("pending-removals mutex poisoned")
            .retain(|(acct, key), _| acct != account || !removed.contains(key.as_str()));
    }

    fn rebuild_live_mailbox_snapshot(&self) -> bool {
        if self.search_state().query.is_some() {
            return false;
        }
        // One read of one lock, so the account and the folder on screen are always the same
        // scope; never one half of a selection another task is still writing.
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        let mode = *self.view_mode.lock().expect("view-mode mutex poisoned");
        let limit = self.visible_limit();
        let account_rows = self.live_account_rows();
        let current = self.mailbox_list.get();
        let in_view = self.live_in_view();
        let Some(items) = self.live_items(&in_view, &account_rows) else {
            return false;
        };
        let Some(books) = self.kept_label_books_of(&account_rows) else {
            return false;
        };
        let mut snapshot = view::build(
            &items,
            &[],
            &account_rows,
            vec![],
            scope.account().map(AccountId::as_str),
            scope.folder(),
            mode,
            limit,
        );
        // The live path rebuilds the *rows* from the cached list and re-reads no folders, so it
        // carries the sidebar's data over wholesale. `unified_unread` is part of that data, not
        // part of the rebuild: it is derived from `account_folders`, which was just passed in
        // empty, so leaving it computed would blank the All Inboxes badge on every optimistic
        // update and restore it a beat later when the authoritative rebuild lands.
        // The cached rows are one window, so a full one cannot show how large the folder is: the
        // count taken last stands until the pass's rebuild has counted again.
        let cut = self
            .row_cache
            .lock()
            .expect("row-cache mutex poisoned")
            .as_ref()
            .is_some_and(|cached| cached.cut);
        let counted = TotalOf::listed(&[], in_view.mailboxes(), None, mode)
            .and_then(|of| self.last_count(&of));
        let shown = total(snapshot.total, snapshot.rows.len(), cut, counted);
        (snapshot.total, snapshot.total_is_exact) = (shown.rows, shown.exact);
        crate::list_view::describe(&mut snapshot, ListView::default());
        snapshot.folders.clone_from(&current.folders);
        snapshot
            .account_folders
            .clone_from(&current.account_folders);
        snapshot.unified_unread = current.unified_unread;
        // Folder-derived too: where each account's moves land, which the row menu reads.
        snapshot.places.clone_from(&current.places);
        // Nor does a commit change the Outbox or the folder's notes, which the rebuild reads.
        snapshot.outbox.clone_from(&current.outbox);
        snapshot.more_on_server.clone_from(&current.more_on_server);
        snapshot.folder_notice.clone_from(&current.folder_notice);
        // Stamped as the rebuild stamps them: a defaulted scope menu takes the menu out of the
        // search field, and a row without its labels drops them, until the rebuild lands.
        snapshot.search_scopes =
            search_scope_menu(self.search_state().scope, scope.account().is_some());
        attach_labels(&mut snapshot, &items, &books);
        // Read rather than carried over: it is a lock away, and the authoritative rebuild
        // stamps it the same way (`restamp_expansion`).
        snapshot.unified_expanded = self.unified_expanded();
        // The faces the authoritative rebuild would draw, from the same in-memory map: without
        // them a live commit puts every row back to its monogram until that rebuild lands.
        // Anything the map cannot answer is left to the rebuild, which queues it.
        let _ = self.attach_photos(&mut snapshot);
        if snapshot == current {
            return false;
        }
        self.mailbox_list.publish(snapshot);
        true
    }

    /// The accounts the shown list draws from, resolved without an `await`: the live path runs
    /// inside a synchronous observer callback and cannot read the store.
    fn live_view_accounts(&self) -> Vec<AccountId> {
        if let Some(account) = self.scope.lock().expect("scope mutex poisoned").account() {
            return vec![account.clone()];
        }
        self.live_account_rows()
            .iter()
            .filter_map(|row| AccountId::try_from(row.id.as_str()).ok())
            .collect()
    }

    /// Which rows are in view for the shown scope, resolved without an `await`.
    fn live_in_view(&self) -> InView {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        match scope.account() {
            Some(account) => InView::folder(account, scope.folder()),
            None => InView::inboxes(self.live_inbox_keys()),
        }
    }

    fn live_account_rows(&self) -> Vec<AccountRow> {
        self.accounts.try_read().map_or_else(
            |_| self.mailbox_list.get().accounts.clone(),
            |accounts| {
                accounts
                    .iter()
                    .filter(|account| account.uses_mail)
                    .map(|account| AccountRow {
                        id: account.id.as_str().to_owned(),
                        email: account.identity.email.clone(),
                        name: self.sender_name(account.id.as_str()).unwrap_or_default(),
                        expanded: self.account_expanded(account.id.as_str()),
                    })
                    .collect()
            },
        )
    }

    fn live_inbox_keys(&self) -> HashMap<String, String> {
        self.inbox_keys
            .lock()
            .expect("inbox-key mutex poisoned")
            .clone()
    }

    /// The cached rows projected for the shown view, or `None` when the list is not in memory.
    ///
    /// The threaded view is **not** completed here: completion is a store read, and the live path
    /// exists precisely to avoid one. A conversation whose out-of-window members are missing for
    /// a beat still renders; the authoritative rebuild that follows the pass restores them.
    fn live_items(
        &self,
        in_view: &InView,
        account_rows: &[AccountRow],
    ) -> Option<Vec<AccountMessage>> {
        let cache = self.row_cache.lock().expect("row-cache mutex poisoned");
        let cached = cache.as_ref()?;
        if !cached.reads(in_view.mailboxes().as_deref()) {
            return None;
        }
        let hidden = self.live_hidden_keys();
        // The members are never shown as flat rows: they are not held by the view, so the flat
        // projection leaves them out; they only complete a conversation of the threaded list.
        Some(
            cached
                .rows
                .iter()
                .chain(cached.members.iter())
                .filter(|row| {
                    !hidden.contains(&(
                        row.account.as_str().to_owned(),
                        row.mail.key.as_str().to_owned(),
                    ))
                })
                .map(|row| account_message(in_view, account_rows, row))
                .collect(),
        )
    }

    fn live_hidden_keys(&self) -> HashSet<(String, String)> {
        self.pending_hidden_keys()
    }
}

/// The two columns no provider supplies: the thread the engine derived, and the preview a provider
/// with no server snippet has none of. A message re-sent whole carries `None` for each, meaning
/// "nothing to say", and the store keeps what it holds rather than blanking them, so a row spliced
/// from the stream has to do the same or the list disagrees with the store it is standing in for.
/// Dropping the thread tears the open conversation into one row per message and puts it back a
/// moment later.
fn carry_over(row: &mut MailListRow, earlier: Option<&MailListRow>) {
    if let Some(earlier) = earlier {
        row.mail.thread_id = row
            .mail
            .thread_id
            .take()
            .or_else(|| earlier.mail.thread_id.clone());
        row.mail.preview = row
            .mail
            .preview
            .take()
            .or_else(|| earlier.mail.preview.clone());
    }
}
