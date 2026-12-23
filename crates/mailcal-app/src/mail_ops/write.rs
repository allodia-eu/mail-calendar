//! Making a change to a message, and what became of it.
//!
//! Every write ends one of three ways ([`WriteEnd`]), and the list follows it: a change that is
//! made or still waits stays shown, one that was refused is undone, and one whose answer was lost
//! stays shown until a sync says what the server holds. It is never repeated: a change made twice
//! could undo what another device did since.

use engine_api::{
    AccountId, ApiError, MailEdit, MailEditSent, PendingOpId, Provider, ProviderKey, SyncError,
};

use super::{MailWrite, WriteRefresh};
use crate::{App, helpers::generated_idempotency, reference::MessageRef};

/// What became of a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteEnd {
    /// The server made it.
    Made,
    /// It waits in the outbox, and a drain pass sends it.
    Waits,
    /// It may have been made, and it is not repeated. The next sync shows what the server holds.
    Unconfirmed,
    /// It was not made, and nothing is left waiting.
    Refused,
}

impl WriteEnd {
    /// What a failed write came to: asked of the engine's own answers, in this order, because a
    /// change that may have been made carries a class that otherwise means a refusal.
    pub(crate) fn of(err: &ApiError) -> Self {
        if err.may_have_applied() {
            return Self::Unconfirmed;
        }
        let parked = matches!(
            err,
            ApiError::Sync(SyncError::Provider(provider)) if provider.is_retryable()
        );
        if parked || err.is_queued() {
            Self::Waits
        } else {
            Self::Refused
        }
    }

    /// The end of two edits that are one change to the person: the one they need to hear of.
    pub(super) fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Refused, _) | (_, Self::Refused) => Self::Refused,
            (Self::Unconfirmed, _) | (_, Self::Unconfirmed) => Self::Unconfirmed,
            (Self::Waits, _) | (_, Self::Waits) => Self::Waits,
            (Self::Made, Self::Made) => Self::Made,
        }
    }
}

impl<P: Provider> App<P> {
    /// Removes `message` from the list **optimistically**: hides the row now (so the list
    /// updates the instant the user archives/deletes), applies `write` (a Trash/Archive move, a
    /// permanent delete, or a report) through the outbox, then re-syncs. The hide persists
    /// across that re-sync (even when the server hasn't reflected the expunge yet) and
    /// self-prunes once the store agrees the message is gone (see `cached_messages`).
    pub(super) async fn remove_optimistically(
        &self,
        message: MessageRef,
        write: MailWrite,
        refresh: WriteRefresh,
    ) -> WriteEnd {
        self.hide_rows(&message.account, std::slice::from_ref(&message.key))
            .await;
        // Republish immediately so the row leaves the list before the network round-trip.
        self.rebuild_snapshot().await;
        let end = match &write {
            MailWrite::Edit(edit) => self.edit_only(&message.account, edit).await,
            MailWrite::Report(report) => self.report_only(&message.account, report).await,
        };
        self.settle_removal(&message.account, &message.key, end);
        if refresh == WriteRefresh::Immediate {
            self.refresh_after_write(&message.account).await;
        }
        end
    }

    /// Lets the row a removal hid follow what became of the write. The caller rebuilds.
    pub(super) fn settle_removal(&self, account: &AccountId, key: &ProviderKey, end: WriteEnd) {
        match end {
            WriteEnd::Made | WriteEnd::Waits => {}
            WriteEnd::Unconfirmed => self.doubt_row(account, key),
            WriteEnd::Refused => {
                log::warn!(
                    "remove: write didn't apply for key {} on account {}; restoring the row",
                    key.as_str(),
                    account.as_str(),
                );
                self.restore_row(account, key);
            }
        }
    }

    /// Applies a [`MailEdit`] to `account` through the durable outbox, then re-syncs. Used by
    /// the in-place edits (mark-read/flag/labels) that keep the message in view.
    pub(super) async fn apply_edit(
        &self,
        account: &AccountId,
        edit: MailEdit,
        refresh: WriteRefresh,
    ) -> WriteEnd {
        let end = self.edit_only(account, &edit).await;
        if refresh == WriteRefresh::Immediate {
            self.refresh_after_write(account).await;
        }
        end
    }

    /// Queues `edit` for `account` and sends it, **without** the re-sync. A keyword, label or
    /// category change is redrawn the moment it is queued, before the server answers, because the
    /// store shows it from then on, and until a sync settles one whose answer was lost.
    pub(super) async fn edit_only(&self, account: &AccountId, edit: &MailEdit) -> WriteEnd {
        let Some(op) = self.queue_edit(account, edit).await else {
            return WriteEnd::Refused;
        };
        // Keywords, label mailboxes and categories are what the store shows from the moment they
        // are queued: a label put on a message is drawn before the server answers.
        let shown = matches!(
            edit,
            MailEdit::SetKeywords { .. }
                | MailEdit::SetMailboxes { .. }
                | MailEdit::SetCategories { .. }
        );
        if shown {
            self.redraw_list(account).await;
        }
        let end = self.send_edit(account, op, edit).await;
        if shown && end == WriteEnd::Refused {
            // The store has taken the change back.
            self.redraw_list(account).await;
        }
        end
    }

    /// Queues `edit` in `account`'s outbox, which shows a keyword change in the store. Needs no
    /// connection. `None` when it could not be queued.
    pub(super) async fn queue_edit(
        &self,
        account: &AccountId,
        edit: &MailEdit,
    ) -> Option<PendingOpId> {
        match self
            .engine
            .queue_mail_edit(account, &generated_idempotency(), edit)
            .await
        {
            Ok(op) => Some(op),
            Err(err) => {
                log::warn!("edit: mail edit could not be queued: {err}");
                None
            }
        }
    }

    /// Sends queued edit `op` on `account`'s provider.
    ///
    /// An account with no provider (offline, not yet reconnected) leaves the op queued: the drain
    /// on reconnect sends it, and a keyword change stays shown meanwhile.
    pub(super) async fn send_edit(
        &self,
        account: &AccountId,
        op: PendingOpId,
        edit: &MailEdit,
    ) -> WriteEnd {
        // Clone the account handle, then send with the read guard released: the IMAP
        // round-trip must not hold the lock.
        let Some(acct) = self.account_handle(account).await else {
            return WriteEnd::Waits;
        };
        let Some(provider) = acct.providers.first() else {
            return WriteEnd::Waits;
        };
        match self
            .engine
            .send_mail_edit(provider, account, op, edit)
            .await
        {
            Ok(MailEditSent::Applied(_)) => {
                // The write went through, so the grant carries the mail-write scope; clear any
                // standing "reconnect to manage mail" prompt for this account.
                self.clear_mail_reauth_required(account);
                WriteEnd::Made
            }
            Ok(MailEditSent::Queued { .. }) => WriteEnd::Waits,
            Err(err) => self.end_of_failure(account, "message change", &err),
        }
    }

    /// What a failed write to `account` came to, logged. The error is a class and a protocol
    /// detail, never message content or addresses. An access-denied refusal (a Graph `403` when
    /// the grant lacks the mail-write scope) raises the account's mail re-consent prompt.
    pub(super) fn end_of_failure(
        &self,
        account: &AccountId,
        what: &str,
        err: &ApiError,
    ) -> WriteEnd {
        let end = WriteEnd::of(err);
        match end {
            WriteEnd::Made | WriteEnd::Waits => {
                log::info!("mail: a {what} waits until the server answers: {err}");
            }
            WriteEnd::Unconfirmed => log::warn!(
                "mail: a {what} may have been made, but the server did not confirm it; it is not \
                 repeated, and the next sync shows what the server holds: {err}"
            ),
            WriteEnd::Refused => {
                log::warn!("mail: a {what} was refused: {err}");
                self.note_mail_write_error(account, err);
            }
        }
        end
    }

    /// Rebuilds the list from the store, past the row cache: what a write the store applied to
    /// `account` itself needs, since no sync reported it.
    pub(crate) async fn redraw_list(&self, account: &AccountId) {
        self.invalidate_list_cache(account);
        self.rebuild_snapshot().await;
    }
}
