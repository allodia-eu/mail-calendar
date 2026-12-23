//! The rules a row is asked about, over the mailbox list as the store's rows project it, and
//! their facts read off a stored message.
//!
//! Every answer is `mailcal-rules`': this only hands it the snapshot's rows
//! ([`MailboxListSnapshot::listed`]) or a stored message's facts.

use engine_api::MailListRow;
use mailcal_rules::{
    AccountOffers, CommandBar, ConversationMessage, MenuMessage, MenuRow, RowMenu, ThreadRow,
    command_bar_offering, command_bar_over, is_draft, row_menu_over, row_menu_with_rules,
    stop_after_removing_from,
};

use crate::view::MailboxListSnapshot;

/// The menu for `rows` against `snapshot`: [`row_menu_over`] the snapshot's rows.
#[must_use]
pub fn row_menu(snapshot: &MailboxListSnapshot, rows: &[MenuRow], desktop: bool) -> RowMenu {
    row_menu_over(snapshot.listed(), rows, desktop)
}

/// The menu for `rows` against `snapshot`, [`row_menu_with_rules`] over its rows.
#[must_use]
pub fn row_menu_with_rules_of(
    snapshot: &MailboxListSnapshot,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> RowMenu {
    row_menu_with_rules(snapshot.listed(), rows, desktop, offers)
}

/// The bar over `rows`, the selection, against `snapshot`: [`command_bar_over`] its rows.
#[must_use]
pub fn command_bar(snapshot: &MailboxListSnapshot, rows: &[MenuRow], desktop: bool) -> CommandBar {
    command_bar_over(snapshot.listed(), rows, desktop)
}

/// [`command_bar_offering`] over `snapshot`'s rows.
#[must_use]
pub fn command_bar_offering_of(
    snapshot: &MailboxListSnapshot,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> CommandBar {
    command_bar_offering(snapshot.listed(), rows, desktop, offers)
}

/// The message the reading pane opens once `account`'s `key` has left `snapshot`'s list:
/// [`stop_after_removing_from`] its rows.
#[must_use]
pub fn stop_after_removing(
    snapshot: &MailboxListSnapshot,
    account: &str,
    key: &str,
    expanded: impl Fn(&ThreadRow) -> bool,
) -> Option<MenuMessage> {
    stop_after_removing_from(snapshot.listed(), account, key, expanded)
}

/// What deciding a conversation's move needs of a stored message.
#[must_use]
pub fn conversation_message(row: &MailListRow) -> ConversationMessage {
    ConversationMessage {
        key: row.mail.key.clone(),
        mailboxes: row.mailboxes.clone(),
        draft: is_draft(&row.keywords),
    }
}

#[cfg(test)]
#[path = "row_menu_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "row_menu_labels_tests.rs"]
mod label_tests;

#[cfg(test)]
#[path = "row_menu_delete_tests.rs"]
mod delete_tests;

#[cfg(test)]
#[path = "command_bar_tests.rs"]
mod command_bar_tests;

#[cfg(test)]
#[path = "reading_stop_tests.rs"]
mod reading_stop_tests;

#[cfg(test)]
#[path = "listed_facts_tests.rs"]
mod facts_tests;
