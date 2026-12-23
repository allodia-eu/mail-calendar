//! The menu a mailbox-list row opens (`docs/row-actions.md`), answered from the published
//! snapshot.
//!
//! A read, not an [`Intent`](crate::Intent): opening a menu changes nothing, so it is a direct
//! call a client makes when the menu opens, and the dispatch → snapshot loop never sees it. The
//! decisions are the view-model's ([`mailcal_viewmodel::row_menu`]); this layer supplies the two
//! things only the app knows, which folders each account's moves land in and which kind of
//! device this is.

use engine_api::{AccountId, Mailbox, Provider};
use mailcal_rules::{
    AccountOffers, AccountPlaces, CommandBar, MenuMessage, MenuRow, RowMenu, account_places,
};
use mailcal_viewmodel::AccountRow;

use crate::{
    App,
    form_factor::FormFactor,
    reference::{MessageRef, RowRef, ThreadRef},
};

impl<P: Provider> App<P> {
    /// The menu over `rows`: one row's own, or the batch over several
    /// (`docs/list-selection.md`, rule 12). Rows the list no longer shows are left out.
    #[must_use]
    pub fn row_menu(&self, rows: &[RowRef]) -> RowMenu {
        let rows: Vec<MenuRow> = rows.iter().map(menu_row).collect();
        let desktop = FormFactor::current() == FormFactor::Desktop;
        // Whether an account offers rules is the rules page's own answer, and whether it offers
        // labels is what the last snapshot found of its label list.
        let offers_rules = |account: &str| self.rules_offered(account);
        let offers_labels = |account: &str| self.offered_labels(account);
        let offers = AccountOffers {
            rules: &offers_rules,
            labels: &offers_labels,
        };
        // Read in place: a client asks as the menu opens, on its UI thread, and a copy of the
        // whole list to answer about one row is a cost paid on every right-click.
        self.mailbox_list.read(|snapshot| {
            mailcal_viewmodel::row_menu_with_rules_of(snapshot, &rows, desktop, offers)
        })
    }

    /// The mail command bar over `rows`, the selection (`docs/command-bar.md`): read off the
    /// same menu a right-click over them opens, so the two never disagree.
    #[must_use]
    pub fn command_bar(&self, rows: &[RowRef]) -> CommandBar {
        let rows: Vec<MenuRow> = rows.iter().map(menu_row).collect();
        let desktop = FormFactor::current() == FormFactor::Desktop;
        let offers_labels = |account: &str| self.offered_labels(account);
        let offers = AccountOffers {
            rules: &|_| false,
            labels: &offers_labels,
        };
        self.mailbox_list.read(|snapshot| {
            mailcal_viewmodel::command_bar_offering_of(snapshot, &rows, desktop, offers)
        })
    }

    /// The message the reading pane opens once `removed` leaves the list: the next one down, else
    /// the one above, opened as clicking its row opens it, so a draft resumes in a composer
    /// (`docs/reading-actions.md`, "Where the pane goes next"). `expanded` names the conversations
    /// the list shows expanded. Asked before the archive or delete is dispatched, while `removed`
    /// is still listed.
    #[must_use]
    pub fn stop_after_removing(
        &self,
        removed: &MessageRef,
        expanded: &[ThreadRef],
    ) -> Option<MenuMessage> {
        self.mailbox_list.read(|snapshot| {
            mailcal_viewmodel::stop_after_removing(
                snapshot,
                removed.account.as_str(),
                removed.key.as_str(),
                |thread| {
                    expanded.iter().any(|open| {
                        open.account.as_str() == thread.account
                            && open.thread_id == thread.thread_id
                    })
                },
            )
        })
    }

    /// Every account's [`AccountPlaces`], for the snapshot the menu is answered from.
    pub(crate) async fn all_account_places(
        &self,
        account_rows: &[AccountRow],
    ) -> Vec<AccountPlaces> {
        let mut places = Vec::with_capacity(account_rows.len());
        for row in account_rows {
            let Ok(account) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            let mailboxes = self.engine.mailboxes(&account).await.unwrap_or_default();
            places.push(self.places_of(&account, &mailboxes).await);
        }
        places
    }

    /// Where `account`'s moves land among `mailboxes`: what the menu and the writes both ask.
    pub(super) async fn places_of(
        &self,
        account: &AccountId,
        mailboxes: &[Mailbox],
    ) -> AccountPlaces {
        account_places(account, mailboxes, self.folders_are_labels(account).await)
    }
}

fn menu_row(row: &RowRef) -> MenuRow {
    match row {
        RowRef::Message(message) => MenuRow::Message {
            account: message.account.as_str().to_owned(),
            key: message.key.as_str().to_owned(),
        },
        RowRef::Thread(thread) => MenuRow::Thread {
            account: thread.account.as_str().to_owned(),
            thread_id: thread.thread_id.clone(),
        },
    }
}

#[cfg(test)]
#[path = "row_menu_tests.rs"]
mod tests;
