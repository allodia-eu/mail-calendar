//! The mailbox list's rows in the order the person chose (`docs/list-view.md`).
//!
//! A chosen order is the engine's [`MailOrder`]: the store cuts the window in it and the list is
//! drawn in it, so a row never moves between the read and the screen. Newest on top is the order
//! of every other list too.
//!
//! **Rows the order leaves equal run by account and then by key, both descending**, because the
//! engine reads its pages so and a page cannot be put in another order without the next one. A
//! conversation stands where the message that places it does ([`placing`]).

use std::cmp::Ordering;

use engine_api::{MailListRow, MailOrder, MailSortKey, Ranked, SortDirection};
use mailcal_rules::list_view::{ListSort, ListSortDirection, ListSortKey};

use crate::view::AccountMessage;

/// The engine's order for `sort`.
#[must_use]
pub fn mail_order(sort: ListSort) -> MailOrder {
    MailOrder {
        key: match sort.key {
            ListSortKey::Date => MailSortKey::Date,
            ListSortKey::From => MailSortKey::Sender,
            ListSortKey::Subject => MailSortKey::Subject,
            ListSortKey::Size => MailSortKey::Size,
            ListSortKey::Importance => MailSortKey::Importance,
            ListSortKey::Flag => MailSortKey::Flagged,
        },
        direction: match sort.direction {
            ListSortDirection::Ascending => SortDirection::Ascending,
            ListSortDirection::Descending => SortDirection::Descending,
        },
    }
}

/// Two messages newest first, `Less` first, undated last.
#[must_use]
pub fn newest_first(a: &MailListRow, b: &MailListRow) -> Ordering {
    MailOrder::newest_first().compare(ranked(a), ranked(b))
}

/// Two messages in `sort`'s order, `Less` first.
pub(crate) fn compare(sort: ListSort, a: &AccountMessage, b: &AccountMessage) -> Ordering {
    mail_order(sort).compare(ranked(&a.row), ranked(&b.row))
}

/// The member that places a conversation, whatever the sort: its latest in-scope one, which is
/// the message its row shows, so a list sorted by sender runs by the names on its rows. `None`
/// when no member is in scope.
pub(crate) fn placing<'a>(members: &[&'a AccountMessage]) -> Option<&'a AccountMessage> {
    members
        .iter()
        .copied()
        .filter(|item| item.in_scope)
        .min_by(|a, b| newest_first(&a.row, &b.row))
}

fn ranked(row: &MailListRow) -> Ranked<'_, str> {
    Ranked {
        row: &row.mail,
        account: &row.account,
        scope: "",
    }
}
