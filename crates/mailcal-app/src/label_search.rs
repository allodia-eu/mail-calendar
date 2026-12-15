//! Finding the mail that carries a label (`docs/search.md`, rule 15): the label pressed on a row
//! or in the header, searched within its own account.

use engine_api::{AccountId, LabelId, MailQuery, Provider};

use crate::{App, SearchScope, scope::Scope};

impl<P: Provider> App<P> {
    /// Searches `label` within `account`: the account's whole mailbox without its Trash, the
    /// search scope's default, whichever folder or account was open.
    ///
    /// The query is the engine's own `label:` operator over the label's id (`label:keyword:x`),
    /// written by the engine so its quoting has one owner. A label has an id in its account only,
    /// so no other account is searched.
    pub(crate) async fn search_label(&self, account: AccountId, label: LabelId) {
        let query = MailQuery {
            label: vec![label.to_string()],
            ..MailQuery::default()
        };
        *self.scope.lock().expect("scope mutex poisoned") = Scope::Account(account);
        self.set_search_scope(SearchScope::CurrentMailbox);
        self.search(Some(query.to_string())).await;
    }
}

#[cfg(test)]
#[path = "label_search_tests.rs"]
mod tests;
