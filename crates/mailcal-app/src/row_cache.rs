//! The mailbox list's row cache: one load, reused by every read it answers.
//!
//! Split from `lib.rs`, which is the runtime's state and lifecycle: this is a small value type
//! two of its readers share (`live_mailbox`, `snapshot`).

use std::sync::Arc;

use engine_api::{AccountId, MailListRow, MailboxId};

/// One cached mailbox-list load: the accounts it spans, the mailboxes it was read for, the window
/// depth it was read at, and the shared, individually-`Arc`-ed rows, as `App::row_cache` holds
/// them.
pub(crate) struct CachedRows {
    pub(crate) accounts: Vec<AccountId>,
    /// The `(account, mailbox)` pairs the rows were read from; `None` when the whole accounts
    /// were read (an account's all-mail).
    pub(crate) mailboxes: Option<Vec<(AccountId, MailboxId)>>,
    pub(crate) window: usize,
    /// The folder's own rows, newest first, never more than `window` of them.
    pub(crate) rows: Arc<Vec<Arc<MailListRow>>>,
    /// The other messages of the conversations `rows` touch (the owner's Sent replies, filed
    /// elsewhere), kept so the live path, which cannot read the store, still draws a conversation
    /// whole. Never counted as the view's rows.
    pub(crate) members: Arc<Vec<Arc<MailListRow>>>,
    /// Whether `members` is every other message of every conversation `rows` touch, read from
    /// the store's thread index for exactly these rows. A later read of the same load (a
    /// [`ShowMore`](crate::Intent::ShowMore) step) then reuses it instead of asking the store
    /// about every conversation again. Cleared by anything that changes `rows` without reading
    /// the store (the live splice), since a new row's conversation has not been completed.
    pub(crate) completed: bool,
    /// The store's count of the folder (or the inboxes) at the last full rebuild of a flat list,
    /// when this load filled its window; `None` when the load held everything or no rebuild has
    /// counted yet. The live splice cannot read the store, and the rows it keeps are one window,
    /// so a live publish reports at least this until the next rebuild recounts.
    pub(crate) full_total: Option<usize>,
}

impl CachedRows {
    /// Whether this load answers a read of `accounts` and `mailboxes` at `window`.
    ///
    /// The accounts and the mailboxes must match exactly: a load of one folder is not another
    /// folder's, nor the unified list, nor an account's all-mail; while a **deeper or equal**
    /// window is a superset the view simply truncates.
    pub(crate) fn serves(
        &self,
        accounts: &[AccountId],
        mailboxes: Option<&[(AccountId, MailboxId)]>,
        window: usize,
    ) -> bool {
        self.window >= window && self.accounts == accounts && self.reads(mailboxes)
    }

    /// Whether this load was read for exactly these mailboxes, whatever its accounts and depth.
    pub(crate) fn reads(&self, mailboxes: Option<&[(AccountId, MailboxId)]>) -> bool {
        self.mailboxes.as_deref() == mailboxes
    }

    /// Whether the shown list draws from `account` at all: a commit for one it does not span
    /// changes nothing on screen.
    pub(crate) fn spans(&self, account: &AccountId) -> bool {
        self.accounts.contains(account)
    }

    /// An empty load for `accounts` and `mailboxes` at `window`; what a first sync splices its
    /// rows into.
    pub(crate) fn empty(
        accounts: Vec<AccountId>,
        mailboxes: Option<Vec<(AccountId, MailboxId)>>,
        window: usize,
    ) -> Self {
        Self {
            accounts,
            mailboxes,
            window,
            rows: Arc::new(Vec::new()),
            members: Arc::new(Vec::new()),
            completed: false,
            full_total: None,
        }
    }
}
