//! Mail send + mutation operations, each routed to the **owning** account: plain-text compose
//! and mark-read/flag/delete/archive, plus the shared send + account helpers. Sends flow
//! through the durable outbox and surface a `Sending` → `Sent`/`Failed` hint. A mutation
//! carries a [`MessageRef`] (the account and provider key bound together) so it always acts
//! within the right account ([`App::find_message_in`]); a bare key (unique only within an
//! account) is never enough. The rich compose/reply/forward sends live in
//! [`crate::mail_compose`] (a sibling `impl App` block), which reuses the send/account helpers
//! here. Split out of `lib.rs` to keep it under the 500-line limit.

use std::time::Duration;

use engine_api::{
    AccountId, Draft, EmailAddress, MailEdit, MailboxRole, Message, MessageIdHeader, MessageReport,
    Provider, ReportVerdict,
};

use crate::{
    App, BulkAction,
    helpers::generated_message_id,
    reference::{MessageRef, RowRef, ThreadRef},
};

mod archive;
mod bulk;
mod drained;
mod folder_tree;
mod message_labels;
mod moves;
mod report;
pub(crate) mod result;
mod row_menu;
mod send;
mod write;

pub(crate) use drained::queued_removals;
use mailcal_rules::move_target;
use result::{ActionOutcome, MailActionError};
pub(crate) use send::SendOutcome;
pub(crate) use write::WriteEnd;

/// What an optimistic removal actually asks the provider to do.
///
/// A report is **not** a move wearing a different name, which is why this is an enum rather
/// than a `MailEdit` variant: a move tells one mailbox where a message lives, a report tells
/// the *provider* something about the message, and on Graph it leaves the account entirely.
/// Both hide the row the same way, so they share the optimistic path and differ only here.
#[derive(Debug, Clone)]
pub(super) enum MailWrite {
    /// A mailbox edit: a move to Trash/Archive/Junk, or a permanent delete.
    Edit(MailEdit),
    /// A report to the provider, which files the message itself.
    Report(MessageReport),
}

/// Whether a mail write drives its own account-wide re-sync, or leaves it to the caller.
///
/// The interactive path always re-syncs at once: one user action is one refresh, and the list
/// has to settle the moment they swipe. The agent adapter (`mail_ops::result`) cannot afford
/// that; fifty scripted archives would be fifty account-wide syncs, an agent-shaped denial of
/// service against the user's own server: so it defers and runs a single coalesced refresh
/// instead. Both modes take the same code path to the provider, only the follow-up differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteRefresh {
    /// Re-sync as soon as the edit lands.
    Immediate,
    /// Leave the re-sync to the caller.
    Deferred,
}

/// How long a terminal send status (`Sent`/`Failed`) lingers before the core auto-clears it
/// back to [`SendStatus::Idle`](crate::SendStatus::Idle). Matches the brief, "sending… → sent"
/// hint the clients used to time themselves; now the core owns it so every client just renders
/// `send_status()`.
pub(crate) const AUTO_CLEAR_DELAY: Duration = Duration::from_millis(2500);

impl<P: Provider> App<P> {
    /// Sends a plain-text message from the active account (the selected one, else the first)
    /// through the durable outbox, then re-syncs so the filed Sent copy appears.
    pub(super) async fn submit_mail(&self, to: String, subject: String, body: String) {
        let Some(account) = self.compose_account() else {
            return;
        };
        let Some(identity) = self.sender_identity(&account).await else {
            return;
        };
        let Some(draft) = plain_draft(&identity, vec![EmailAddress::new(to)], subject, body) else {
            return;
        };
        self.send_draft(&account, &draft, None).await;
    }

    /// Marks `message` read (`read = true`) or unread, on its owning account.
    pub(super) async fn mark_read(&self, message: MessageRef, read: bool) {
        let edit = MailEdit::mark_seen(message.key, read);
        self.apply_edit(&message.account, edit, WriteRefresh::Immediate)
            .await;
    }

    /// Flags or unflags `message`, on its owning account.
    pub(super) async fn set_flagged(&self, message: MessageRef, flagged: bool) {
        let edit = MailEdit::set_flagged(message.key, flagged);
        self.apply_edit(&message.account, edit, WriteRefresh::Immediate)
            .await;
    }

    /// Permanently deletes `message`, on its owning account (irreversible). Hides the row
    /// optimistically, like a Trash move.
    ///
    /// Only a message in Trash, or on an account with no Trash, is deleted for good: anything
    /// else is refused, so no route here can lose mail that was never thrown away
    /// (`docs/command-bar.md`, rule 6).
    pub(super) async fn permanently_delete(&self, message: MessageRef) {
        let mailboxes = self
            .engine
            .mailboxes(&message.account)
            .await
            .unwrap_or_default();
        if mailboxes.is_empty() {
            log::warn!(
                "purge: account {}'s folders are not known yet; refusing",
                message.account.as_str()
            );
            return;
        }
        if let Some(trash) = move_target(&mailboxes, &MailboxRole::Trash) {
            let stored = self
                .engine
                .mail_by_keys(&message.account, std::slice::from_ref(&message.key))
                .await
                .unwrap_or_default();
            let thrown = stored
                .iter()
                .any(|row| row.mailboxes.iter().any(|id| id.key() == trash.id.key()));
            if !thrown {
                log::warn!(
                    "purge: key {} on account {} is not in Trash; refusing",
                    message.key.as_str(),
                    message.account.as_str(),
                );
                return;
            }
        }
        let write = MailWrite::Edit(MailEdit::delete(message.key.clone()));
        self.remove_optimistically(message, write, WriteRefresh::Immediate)
            .await;
    }

    /// Deletes `message` by moving it to **its account's** Trash folder (recoverable),
    /// resolved by role. A no-op if a Trash folder can't be resolved.
    pub(super) async fn delete(&self, message: MessageRef) {
        let _ = self
            .move_to_role(message, MailboxRole::Trash, WriteRefresh::Immediate)
            .await;
    }

    /// Archives `message` by moving it to **its account's** Archive folder, resolved by
    /// role. A no-op if an Archive folder can't be resolved.
    pub(super) async fn archive(&self, message: MessageRef) {
        let _ = self
            .move_to_role(message, MailboxRole::Archive, WriteRefresh::Immediate)
            .await;
    }

    /// Marks `message` as spam: **reports** it to its account's provider as junk, which files
    /// it under Junk and tells the provider to treat it as a spam sample. A provider that
    /// cannot be told files it under Junk anyway. A no-op if no Junk folder can be resolved.
    pub(super) async fn mark_as_spam(&self, message: MessageRef) {
        let _ = self
            .report(message, ReportVerdict::Junk, WriteRefresh::Immediate)
            .await;
    }

    /// Marks `message` as not spam: reports it as not-junk, which files it back in the Inbox
    /// and tells the provider it had this one wrong. A no-op if no Inbox can be resolved.
    pub(super) async fn mark_as_not_spam(&self, message: MessageRef) {
        let _ = self
            .report(message, ReportVerdict::NotJunk, WriteRefresh::Immediate)
            .await;
    }

    /// Moves `message` to the mailbox with `role` on its owning account (the mechanism behind
    /// delete-to-Trash and archive), resolved by [`move_target`]: the RFC 6154 SPECIAL-USE role,
    /// **falling back to a conventional folder name** when the server doesn't advertise the role
    /// (many IMAP servers tag Trash but not Archive, which would otherwise make archive a
    /// silent no-op). A no-op (logged) only when neither resolves.
    ///
    /// Returns [`MailActionError::NoTargetFolder`] when no destination resolves and
    /// [`MailActionError::Rejected`] when the move was refused: the two failures the interactive
    /// path collapses into one silent no-op and the agent adapter must tell apart.
    pub(super) async fn move_to_role(
        &self,
        message: MessageRef,
        role: MailboxRole,
        refresh: WriteRefresh,
    ) -> Result<ActionOutcome, MailActionError> {
        let mailboxes = self
            .engine
            .mailboxes(&message.account)
            .await
            .unwrap_or_default();
        let Some(destination) = move_target(&mailboxes, &role) else {
            log::warn!(
                "move-to-role: account {} has no {role:?} folder (no SPECIAL-USE role and no \
                 conventional name); skipping",
                message.account.as_str(),
            );
            return Err(MailActionError::NoTargetFolder);
        };
        let edits = self
            .move_edits(
                &message.account,
                &mailboxes,
                std::slice::from_ref(&message.key),
                &destination.id,
            )
            .await;
        let write = MailWrite::Edit(edits.into_iter().next().expect("one edit for one key"));
        self.remove_optimistically(message, write, refresh)
            .await
            .reported()
    }

    /// Archives the whole conversation `thread`: moves **every** message on it to the Archive
    /// folder **except** those filed in the Sent folder and its drafts: a Sent copy is never
    /// moved out of Sent, so reopening the thread from Archive still shows both the received
    /// messages and the owner's Sent replies (the view-model gathers them across folders), and a
    /// draft stays where its composer looks for it (`docs/row-actions.md`). Messages already in
    /// Archive are left alone. One optimistic batch (the whole received side leaves the list at
    /// once) + one refresh. A no-op when the account has no Archive folder or nothing qualifies.
    ///
    /// One conversation is a selection of one, so this runs the batch path in `mail_ops::bulk`
    /// rather than a second copy of the same rules. Which messages move is the view-model's
    /// [`conversation_moves`](mailcal_rules::conversation_moves), where the folder is
    /// [`move_target`]'s.
    pub(super) async fn archive_thread(&self, thread: ThreadRef) {
        self.act_on_selection(vec![RowRef::Thread(thread)], BulkAction::Archive)
            .await;
    }

    /// Finds the synced [`Message`] named by `message` **within its account**, or `None`.
    /// Scoping to the reference's account is the routing fix: provider keys are only unique
    /// within an account, so two accounts can mint the same key; scanning every account
    /// would let an action hit the wrong one. Resolved by key straight from the store, so it
    /// finds a message even when a windowed list has scrolled it out of the in-memory cache.
    pub(crate) async fn find_message_in(&self, message: &MessageRef) -> Option<Message> {
        self.engine
            .messages_by_keys(&message.account, std::slice::from_ref(&message.key))
            .await
            .unwrap_or_default()
            .into_iter()
            .next()
    }

    /// The send-from identity for `account`, **failing the send** when it names no configured
    /// account. Used by the rich send paths, where the account may be an explicit `from` the
    /// user picked in the composer's From dropdown: if that account was removed while the
    /// composer was open, the send must surface as failed rather than silently go out as a
    /// different sender than the one chosen.
    ///
    /// Carries the account's **name** as well as its address, so what goes out is
    /// `Name <address>` (`crate::sender_names`).
    pub(crate) async fn identity_or_fail(&self, account: &AccountId) -> Option<EmailAddress> {
        let identity = self.sender_identity(account).await;
        if identity.is_none() {
            log::warn!(
                "send: account {} is not configured; failing the send rather than substituting \
                 another sender",
                account.as_str(),
            );
            self.fail_send().await;
        }
        identity
    }

    /// The send-from identity for `account`, if it is configured.
    pub(crate) async fn account_identity(&self, account: &AccountId) -> Option<EmailAddress> {
        self.accounts
            .read()
            .await
            .iter()
            .find(|a| &a.id == account)
            .map(|a| a.identity.clone())
    }
}

/// Builds a plain-text draft from `identity` to `to`. Shared by the plain composer intent and
/// the agent adapter's direct send, so both mint their `Message-ID` the same way.
fn plain_draft(
    identity: &EmailAddress,
    to: Vec<EmailAddress>,
    subject: String,
    body: String,
) -> Option<Draft> {
    let message_id = MessageIdHeader::new(generated_message_id()).ok()?;
    Some(Draft::new(message_id, identity.clone(), to, subject, body))
}

#[cfg(test)]
#[path = "mail_ops/moves_tests.rs"]
mod moves_tests;
#[cfg(test)]
#[path = "mail_ops/write_tests.rs"]
mod write_tests;
