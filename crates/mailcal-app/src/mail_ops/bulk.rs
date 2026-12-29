//! One action applied to every row the user has selected, as a single batch.
//!
//! The single-row handlers in [`super`] each re-sync the account they touched, which is right for
//! one swipe and wrong for fifty rows at once: fifty archives would be fifty account-wide syncs
//! against the user's own server. So a selection takes this path instead; one optimistic hide for
//! the whole batch, the writes, then **one** re-sync per account it reached.
//!
//! Conversations are expanded here rather than in a client. A threaded row's members come from
//! the store's thread index, which holds messages the windowed list never listed, and which of
//! them an action reaches is the rules' table (`docs/row-actions.md`), the one the row menu
//! labels its items from.

use std::collections::HashSet;

use engine_api::{
    AccountId, MailEdit, MailListRow, MailboxId, MailboxRole, PendingOpId, Provider, ProviderKey,
};
use mailcal_rules::{
    ConversationMessage, Member, MessageKind, RowAction, conversation_moves, conversation_reach,
    move_target,
};
use mailcal_viewmodel::conversation_message;

use crate::{
    App, BulkAction,
    reference::{FolderRef, RowRef, ThreadRef},
    snapshot::{is_sent, owner_email},
};

impl<P: Provider> App<P> {
    /// Applies `action` to every row in `rows`, account by account.
    ///
    /// Rows may span accounts, since the unified list selects across them, and a write only ever
    /// routes within the account its row named. An account whose part of the batch cannot be
    /// applied (no Archive folder, say) is logged and skipped; the other accounts still act.
    pub(crate) async fn act_on_selection(&self, rows: Vec<RowRef>, action: BulkAction) {
        for (account, rows) in by_account(rows) {
            match action {
                BulkAction::MarkRead => {
                    self.bulk_keyword(&account, &rows, RowAction::MarkRead, |key| {
                        MailEdit::mark_seen(key, true)
                    })
                    .await;
                }
                BulkAction::MarkUnread => {
                    self.bulk_keyword(&account, &rows, RowAction::MarkUnread, |key| {
                        MailEdit::mark_seen(key, false)
                    })
                    .await;
                }
                BulkAction::Flag => {
                    self.bulk_keyword(&account, &rows, RowAction::Flag, |key| {
                        MailEdit::set_flagged(key, true)
                    })
                    .await;
                }
                BulkAction::Unflag => {
                    self.bulk_keyword(&account, &rows, RowAction::Unflag, |key| {
                        MailEdit::set_flagged(key, false)
                    })
                    .await;
                }
                BulkAction::Archive if self.draws_from_feed() => {
                    self.archive_from_feed(&account, &rows).await;
                }
                BulkAction::Archive => {
                    self.bulk_move(&account, &rows, Destination::Role(MailboxRole::Archive))
                        .await;
                }
                BulkAction::Delete => {
                    self.bulk_move(&account, &rows, Destination::Role(MailboxRole::Trash))
                        .await;
                }
                BulkAction::PermanentlyDelete => {
                    self.bulk_move(&account, &rows, Destination::Nowhere).await;
                }
            }
        }
    }

    /// Moves `rows` into `folder`: a selection, or one row, dropped on a folder in the pane or
    /// sent there from a row menu. Only rows of the folder's own account move; mail never
    /// crosses accounts, and a client that let such a move through has nothing to ask of the
    /// others. A folder whose row does not take mail takes none from here either.
    pub(crate) async fn move_to_folder(&self, rows: Vec<RowRef>, folder: &FolderRef) {
        let rows: Vec<RowRef> = rows
            .into_iter()
            .filter(|row| row.account() == &folder.account)
            .collect();
        if rows.is_empty() {
            return;
        }
        let offered = self.account_folders(&folder.account).await.folders;
        if !offered
            .iter()
            .any(|row| row.key == folder.key && row.accepts_messages)
        {
            return;
        }
        self.bulk_move(
            &folder.account,
            &rows,
            Destination::Folder(folder.key.clone()),
        )
        .await;
    }

    /// Every message on `thread`, straight from the store's thread index, so a conversation shown
    /// in a windowed list still resolves the messages the window cut off.
    ///
    /// A message the server never threaded projects under its own provider key as the thread id
    /// (the view-model's grouping convention), so the store holds no thread for it and the index
    /// read finds nothing; that lone message is resolved by key instead.
    pub(super) async fn thread_members(&self, thread: &ThreadRef) -> Vec<MailListRow> {
        let accounts = std::slice::from_ref(&thread.account);
        let members = self
            .engine
            .mail_on_threads(accounts, [thread.thread_id.as_str()])
            .await
            .unwrap_or_default();
        if !members.is_empty() {
            return members;
        }
        let Ok(key) = ProviderKey::new(thread.thread_id.clone()) else {
            return Vec::new();
        };
        self.engine
            .mail_by_keys(&thread.account, std::slice::from_ref(&key))
            .await
            .unwrap_or_default()
    }

    /// The address `account` sends as, which is what tells its owner's messages apart.
    async fn owner(&self, account: &AccountId) -> Option<String> {
        owner_email(&self.account_rows().await, account.as_str()).map(str::to_owned)
    }

    /// The in-place edits (read/unread, flag/unflag): a message row's own message, and the
    /// members of a conversation that `action` reaches (received mail for read, the newest
    /// received message for a flag, every flagged one for unflag), then one re-sync.
    ///
    /// Every edit is queued first, which shows it in the store, then the list is redrawn once,
    /// then the edits are sent: the rows change before any round trip, and a hundred rows cost
    /// one redraw rather than a hundred. The re-sync's snapshot shows any the server refused.
    async fn bulk_keyword(
        &self,
        account: &AccountId,
        rows: &[RowRef],
        action: RowAction,
        build: impl Fn(ProviderKey) -> MailEdit,
    ) {
        let owner = self.owner(account).await;
        let mut keys = Vec::new();
        for row in rows {
            match row {
                RowRef::Message(message) => keys.push(message.key.clone()),
                RowRef::Thread(thread) => {
                    let mut members = self.thread_members(thread).await;
                    // Newest first, ties on the key, as the list orders a conversation.
                    members.sort_by(|a, b| {
                        b.mail
                            .date_utc
                            .cmp(&a.mail.date_utc)
                            .then_with(|| a.mail.key.as_str().cmp(b.mail.key.as_str()))
                    });
                    let facts: Vec<Member> = members
                        .iter()
                        .map(|member| Member {
                            kind: MessageKind::of(
                                &member.keywords,
                                is_sent(member, owner.as_deref()),
                            ),
                            unread: member.mail.flags.is_unread(),
                            flagged: member.mail.flags.flagged(),
                        })
                        .collect();
                    keys.extend(
                        conversation_reach(action, &facts)
                            .into_iter()
                            .map(|at| members[at].mail.key.clone()),
                    );
                }
            }
        }
        let edits: Vec<MailEdit> = deduplicated(keys).into_iter().map(build).collect();
        self.queue_show_send(account, edits).await;
    }

    /// Queues every edit, redraws the list once, sends them, then re-syncs `account` once.
    pub(super) async fn queue_show_send(&self, account: &AccountId, edits: Vec<MailEdit>) {
        if let Some(queued) = self.queue_show(account, edits).await {
            self.send_queued(account, &queued).await;
        }
    }

    /// The first half of [`queue_show_send`](Self::queue_show_send): queues every edit, which
    /// shows it in the store, and redraws the list once. `None` when there is nothing to queue.
    pub(super) async fn queue_show(
        &self,
        account: &AccountId,
        edits: Vec<MailEdit>,
    ) -> Option<Vec<(PendingOpId, MailEdit)>> {
        if edits.is_empty() {
            return None;
        }
        let mut queued = Vec::new();
        for edit in edits {
            if let Some(op) = self.queue_edit(account, &edit).await {
                queued.push((op, edit));
            }
        }
        self.redraw_list(account).await;
        Some(queued)
    }

    /// The second half: sends what [`queue_show`](Self::queue_show) queued, then re-syncs
    /// `account` once.
    pub(super) async fn send_queued(
        &self,
        account: &AccountId,
        queued: &[(PendingOpId, MailEdit)],
    ) {
        for (op, edit) in queued {
            self.send_edit(account, *op, edit).await;
        }
        self.refresh_after_write(account).await;
    }

    /// The removals (archive, trash, permanent delete): one hide for the whole batch so the rows
    /// leave the list before any network round-trip, then the writes, then one re-sync.
    ///
    /// A row the provider refuses has its hide undone individually, so one rejection does not
    /// put the rest of the batch back on screen.
    async fn bulk_move(&self, account: &AccountId, rows: &[RowRef], destination: Destination) {
        let mailboxes = self.engine.mailboxes(account).await.unwrap_or_default();
        let destination = match &destination {
            Destination::Role(role) => {
                let Some(mailbox) = move_target(&mailboxes, role) else {
                    log::warn!(
                        "selection: account {} has no {role:?} folder (no SPECIAL-USE role and no \
                         conventional name); skipping",
                        account.as_str(),
                    );
                    return;
                };
                Some(mailbox.id.clone())
            }
            Destination::Folder(key) => {
                // A folder still being made has no server key yet, and the pane offers no
                // drop onto one; anything else is a folder that has gone since it was drawn.
                let Some(mailbox) = mailboxes.iter().find(|m| m.id.as_str() == key) else {
                    return;
                };
                Some(mailbox.id.clone())
            }
            Destination::Nowhere => None,
        };
        let places = self.places_of(account, &mailboxes).await;
        let mut keys = Vec::new();
        for row in rows {
            match row {
                // A message the user selected by itself moves wherever they sent it, even out of
                // Sent: they named that one message. What stays put is decided only for the
                // members a *conversation* row stands for, which they did not name one by one.
                RowRef::Message(message) => keys.push(message.key.clone()),
                RowRef::Thread(thread) => {
                    let members: Vec<ConversationMessage> = self
                        .thread_members(thread)
                        .await
                        .iter()
                        .map(conversation_message)
                        .collect();
                    keys.extend(conversation_moves(&members, &places, destination.as_ref()));
                }
            }
        }
        let mut keys = deduplicated(keys);
        match &destination {
            // Named or not, a message already where the move leaves it has nowhere to go: a
            // conversation's members are judged by `conversation_moves` above, a message row by
            // the same rule over the store's record here.
            Some(destination) => {
                let already = self
                    .filed_where(account, &keys, |filed| {
                        places.settled_in(filed.iter().map(|id| id.key().as_str()), destination)
                    })
                    .await;
                keys.retain(|key| !already.contains(key.as_str()));
            }
            // A purge takes only what is in Trash already, or anything on an account with no
            // Trash, so no route to it can lose mail that was never thrown away
            // (`docs/command-bar.md`, rule 6).
            None => match &places.trash {
                Some(trash) => {
                    let thrown = self
                        .filed_where(account, &keys, |filed| filed.contains(trash))
                        .await;
                    keys.retain(|key| thrown.contains(key.as_str()));
                }
                // No folders known yet says nothing about a Trash being absent.
                None if mailboxes.is_empty() => keys.clear(),
                None => {}
            },
        }
        if keys.is_empty() {
            return;
        }
        self.hide_rows(account, &keys).await;
        self.rebuild_snapshot().await;
        let edits: Vec<MailEdit> = match &destination {
            Some(destination) => {
                self.move_edits(account, &mailboxes, &keys, destination)
                    .await
            }
            None => keys.iter().cloned().map(MailEdit::delete).collect(),
        };
        for (key, edit) in keys.iter().zip(&edits) {
            let end = self.edit_only(account, edit).await;
            self.settle_removal(account, key, end);
        }
        self.refresh_after_write(account).await;
    }
}

impl<P: Provider> App<P> {
    /// Which of `keys` are filed as `test` asks, by the store's own record of each message.
    async fn filed_where(
        &self,
        account: &AccountId,
        keys: &[ProviderKey],
        test: impl Fn(&[MailboxId]) -> bool,
    ) -> HashSet<String> {
        self.engine
            .mail_by_keys(account, keys)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|row| test(&row.mailboxes))
            .map(|row| row.mail.key.as_str().to_owned())
            .collect()
    }
}

/// Where a batch of messages goes.
enum Destination {
    /// The account's folder with this role (Archive, Trash).
    Role(MailboxRole),
    /// The folder with this key, one the user dropped the rows on.
    Folder(String),
    /// Nowhere: the permanent delete.
    Nowhere,
}

/// Groups `rows` by owning account, keeping the order the accounts first appear in, so a batch
/// applies in the order the list showed it.
pub(super) fn by_account(rows: Vec<RowRef>) -> Vec<(AccountId, Vec<RowRef>)> {
    let mut grouped: Vec<(AccountId, Vec<RowRef>)> = Vec::new();
    for row in rows {
        match grouped
            .iter_mut()
            .find(|(account, _)| account == row.account())
        {
            Some((_, rows)) => rows.push(row),
            None => grouped.push((row.account().clone(), vec![row])),
        }
    }
    grouped
}

/// The keys in first-seen order, without repeats: two selected rows can name the same message
/// (a conversation and one of its own messages), and writing to it twice would move it and then
/// fail to find it.
pub(super) fn deduplicated(keys: Vec<ProviderKey>) -> Vec<ProviderKey> {
    let mut seen = HashSet::new();
    keys.into_iter()
        .filter(|key| seen.insert(key.as_str().to_owned()))
        .collect()
}
