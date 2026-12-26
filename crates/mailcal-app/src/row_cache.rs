//! The mailbox list's row cache: one load, reused by every read it answers.
//!
//! Split from `lib.rs`, which is the runtime's state and lifecycle: this is a small value type
//! two of its readers share (`live_mailbox`, `snapshot`).

use std::{collections::HashSet, sync::Arc};

use engine_api::{AccountId, MailListRow, MailPlace, MailboxId};
use mailcal_rules::ListView;

type Rows = Vec<Arc<MailListRow>>;

/// One cached mailbox-list load: the accounts it spans, the mailboxes it was read for, the window
/// depth it was read at, and the shared, individually-`Arc`-ed rows, as `App::row_cache` holds
/// them.
#[derive(Clone)]
pub(crate) struct CachedRows {
    pub(crate) accounts: Vec<AccountId>,
    /// The `(account, mailbox)` pairs the rows were read from; `None` when the whole accounts
    /// were read (an account's all-mail).
    pub(crate) mailboxes: Option<Vec<(AccountId, MailboxId)>>,
    pub(crate) window: usize,
    /// How the rows were sorted and narrowed when read (`list_view`).
    pub(crate) view: ListView,
    /// The folder's own rows, newest first, never more than `window` of them.
    pub(crate) rows: Arc<Vec<Arc<MailListRow>>>,
    /// The other messages of the conversations `rows` touch (the owner's Sent replies, filed
    /// elsewhere), kept so the live path, which cannot read the store, still draws a conversation
    /// whole. Never counted as the view's rows.
    pub(crate) members: Arc<Vec<Arc<MailListRow>>>,
    /// How many of `rows`, from the top, have every other message of their conversation in
    /// `members` or in `rows`, read from the store's thread index. A later read of the same load
    /// (a [`ShowMore`](crate::Intent::ShowMore) step) asks the store only about the rows under
    /// these. Zero after anything that changes `rows` without reading the store (the live
    /// splice), since a new row's conversation has not been completed.
    pub(crate) completed: usize,
    /// Whether the store may hold rows beyond these: the read filled its window, or a splice
    /// pushed a row out of it. A removal spliced in leaves it as it is, since the rows are then
    /// one short of the window without the store having run out.
    pub(crate) cut: bool,
    /// Where the next page of the list starts: the place of the last row, while `rows` are what
    /// the store answered. `None` when the list is not read in pages (sorted or filtered, or an
    /// account's all-mail), when the store holds no more, and after a live splice: a message
    /// spliced in at the end may have others between it and the row above it.
    pub(crate) end: Option<MailPlace>,
}

impl CachedRows {
    /// Whether this load is of the list these name, at any depth.
    ///
    /// The accounts, the mailboxes and the sort and filter must match exactly: a load of one
    /// folder is not another folder's, nor the unified list, nor an account's all-mail, nor the
    /// same folder ordered otherwise.
    pub(crate) fn lists(
        &self,
        accounts: &[AccountId],
        mailboxes: Option<&[(AccountId, MailboxId)]>,
        view: ListView,
    ) -> bool {
        self.accounts == accounts && self.reads(mailboxes) && self.view == view
    }

    /// These rows with the next `page` of the list under them, the conversation members still
    /// held beside them, and how many rows' conversations those complete. A member that `page`
    /// lists is a row from then on, so its conversation holds it once.
    pub(crate) fn followed_by(self, page: Rows) -> (Rows, Rows, usize) {
        let listed: HashSet<(&str, &str)> = page.iter().map(|row| identity(row)).collect();
        let members = self
            .members
            .iter()
            .filter(|member| !listed.contains(&identity(member)))
            .cloned()
            .collect();
        let rows = self.rows.iter().cloned().chain(page).collect();
        (rows, members, self.completed)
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
            view: ListView::default(),
            rows: Arc::new(Vec::new()),
            members: Arc::new(Vec::new()),
            completed: 0,
            cut: false,
            end: None,
        }
    }
}

/// A message's identity across accounts: a provider key is unique within one account only.
fn identity(row: &MailListRow) -> (&str, &str) {
    (row.account.as_str(), row.mail.key.as_str())
}
