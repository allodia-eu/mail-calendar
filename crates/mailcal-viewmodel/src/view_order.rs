//! The mailbox list's rows in the order the person chose (`docs/list-view.md`).
//!
//! A chosen order is the engine's [`MailOrder`]: the store cuts the window in it and the list is
//! drawn in it, so a row never moves between the read and the screen. Newest on top keeps the
//! list's own order (`view_rows`), which every other list shares.

use std::cmp::{Ordering, Reverse};

use engine_api::{MailOrder, MailSortKey, Ranked, SortDirection};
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

/// Two messages in `sort`'s order, `Less` first. Total: ties end on `(account, key)`.
pub(crate) fn compare(sort: ListSort, a: &AccountMessage, b: &AccountMessage) -> Ordering {
    if sort == ListSort::default() {
        return Reverse(a.row.mail.date_utc)
            .cmp(&Reverse(b.row.mail.date_utc))
            .then_with(|| (a.account(), a.key()).cmp(&(b.account(), b.key())));
    }
    mail_order(sort).compare(ranked(a), ranked(b))
}

/// The member that places a conversation, whatever the sort: its latest in-scope one, which is
/// the message its row shows, so a list sorted by sender runs by the names on its rows. `None`
/// when no member is in scope.
pub(crate) fn placing<'a>(members: &[&'a AccountMessage]) -> Option<&'a AccountMessage> {
    members
        .iter()
        .copied()
        .filter(|item| item.in_scope)
        .min_by(|a, b| compare(ListSort::default(), a, b))
}

/// Two conversations by the members that place them ([`placing`]), in `sort`'s order. By date,
/// equal dates are `Equal`: the caller breaks them on the conversation's own key.
pub(crate) fn compare_placed(sort: ListSort, a: &AccountMessage, b: &AccountMessage) -> Ordering {
    if sort.key != ListSortKey::Date {
        return compare(sort, a, b);
    }
    let dates = match sort.direction {
        ListSortDirection::Descending => {
            Reverse(a.row.mail.date_utc).cmp(&Reverse(b.row.mail.date_utc))
        }
        // Undated last in either direction.
        ListSortDirection::Ascending => match (a.row.mail.date_utc, b.row.mail.date_utc) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
    };
    // Equal dates are left to the caller, which breaks them on the conversation's own key.
    dates
}

fn ranked(item: &AccountMessage) -> Ranked<'_, str> {
    Ranked {
        row: &item.row.mail,
        account: &item.row.account,
        scope: "",
    }
}
