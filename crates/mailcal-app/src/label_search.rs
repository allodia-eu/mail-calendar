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
        let target = Scope::Account(account);
        let before = std::mem::replace(
            &mut *self.scope.lock().expect("scope mutex poisoned"),
            target.clone(),
        );
        {
            let mut state = self.search.lock().expect("search mutex poisoned");
            // The place before the first of a run of label searches is the one to go back to.
            let origin = state
                .label_origin
                .take()
                .map_or(before, |(origin, _)| origin);
            state.label_origin = Some((origin, target));
        }
        self.set_search_scope(SearchScope::CurrentMailbox);
        self.search(Some(query.to_string())).await;
    }

    /// Sets the scope a person chose (an account, a folder, the Outbox). A place chosen ends the
    /// label search's claim to put the list back where it began.
    pub(crate) fn choose_scope(&self, scope: Scope) {
        self.search
            .lock()
            .expect("search mutex poisoned")
            .label_origin = None;
        *self.scope.lock().expect("scope mutex poisoned") = scope;
    }

    /// Leaving a search that a label press began puts the list back where it was, unless the
    /// person has chosen another place since (`docs/search.md`, rule 5).
    pub(crate) fn restore_scope_after_label_search(&self) {
        let Some((origin, set)) = self
            .search
            .lock()
            .expect("search mutex poisoned")
            .label_origin
            .take()
        else {
            return;
        };
        let mut scope = self.scope.lock().expect("scope mutex poisoned");
        if *scope == set {
            *scope = origin;
        }
    }
}

#[cfg(test)]
#[path = "label_search_tests.rs"]
mod tests;
