//! How the person reading the list has sorted and narrowed it (`docs/list-view.md`): the session
//! state, the intents that change it, and the store read it asks for.
//!
//! Both are session state. A list keeps its sort while the app runs; a filter belongs to the list
//! it was set on and is forgotten as soon as another list shows. A message opened under a filter
//! stays listed until the filter goes, so reading an unread message does not take it from under
//! the reader.

use std::collections::{HashMap, HashSet};

use engine_api::{
    AccountId, MailFilter, MailListRow, MailListScope, MailboxId, Provider, ProviderKey,
};
use mailcal_viewmodel::{
    EmptyReason, ListFilter, ListSort, ListView, MailboxListSnapshot, list_view_menu, mail_order,
};

use crate::{App, reference::MessageRef, scope::Scope};

/// Every list's sort, and the one filter.
#[derive(Debug, Default)]
pub(crate) struct ListViewState {
    /// Each list's sort this session; a list absent here is newest on top.
    sorts: Vec<(Scope, ListSort)>,
    /// The filter, with the list it was set on.
    filter: Option<Narrowed>,
    /// Moves on every change, so a rebuild begun under an older view is not published.
    generation: u64,
}

/// A filter in force on one list.
#[derive(Debug)]
struct Narrowed {
    scope: Scope,
    filter: ListFilter,
    /// The messages opened under it, by `(account, key)`: listed whether they still meet it.
    kept: HashSet<(String, String)>,
}

impl ListViewState {
    /// How the list of `scope` is sorted and narrowed. The Outbox is neither.
    pub(crate) fn view(&self, scope: &Scope) -> ListView {
        if matches!(scope, Scope::Outbox) {
            return ListView::default();
        }
        ListView {
            filter: self
                .filter
                .as_ref()
                .filter(|narrowed| &narrowed.scope == scope)
                .map(|narrowed| narrowed.filter),
            sort: self
                .sorts
                .iter()
                .find(|(sorted, _)| sorted == scope)
                .map_or_else(ListSort::default, |(_, sort)| *sort),
        }
    }

    fn set_sort(&mut self, scope: &Scope, sort: ListSort) {
        self.generation += 1;
        self.sorts.retain(|(sorted, _)| sorted != scope);
        if sort != ListSort::default() {
            self.sorts.push((scope.clone(), sort));
        }
    }

    fn set_filter(&mut self, scope: &Scope, filter: Option<ListFilter>) {
        self.generation += 1;
        self.filter = filter.map(|filter| Narrowed {
            scope: scope.clone(),
            filter,
            kept: HashSet::new(),
        });
    }

    /// Forgets a filter set on any list but `scope`: the list it narrowed is no longer showing.
    pub(crate) fn forget_elsewhere(&mut self, scope: &Scope) {
        if self
            .filter
            .as_ref()
            .is_some_and(|narrowed| &narrowed.scope != scope)
        {
            self.set_filter(scope, None);
        }
    }

    /// Which change the view is at; see `generation`.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    fn keep(&mut self, scope: &Scope, message: &MessageRef) {
        if let Some(narrowed) = self
            .filter
            .as_mut()
            .filter(|narrowed| &narrowed.scope == scope)
        {
            narrowed.kept.insert((
                message.account.as_str().to_owned(),
                message.key.as_str().to_owned(),
            ));
        }
    }

    /// The messages opened under the filter on `scope`.
    fn kept(&self, scope: &Scope) -> HashSet<(String, String)> {
        self.filter
            .as_ref()
            .filter(|narrowed| &narrowed.scope == scope)
            .map_or_else(HashSet::new, |narrowed| narrowed.kept.clone())
    }
}

impl<P: Provider> App<P> {
    /// How the list on screen is sorted and narrowed.
    pub(crate) fn list_view(&self) -> ListView {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .view(&scope)
    }

    /// Sorts the list on screen, for as long as the app runs.
    pub(crate) async fn set_list_sort(&self, sort: ListSort) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .set_sort(&scope, sort);
        // The cached rows were read in the old order; a splice into them would be wrong too.
        self.invalidate_list_cache();
        self.reset_window();
        self.rebuild_snapshot().await;
    }

    /// Narrows the list on screen to `filter`, or shows all of it again (`None`).
    pub(crate) async fn set_list_filter(&self, filter: Option<ListFilter>) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .set_filter(&scope, filter);
        self.invalidate_list_cache();
        self.reset_window();
        self.rebuild_snapshot().await;
    }

    /// Forgets the filter: a search shows another list (`docs/list-view.md`, rule 5).
    pub(crate) fn forget_list_filter(&self) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .set_filter(&scope, None);
        self.invalidate_list_cache();
    }

    /// Which change the view is at: a rebuild begun under an older one is not published.
    pub(crate) fn list_view_generation(&self) -> u64 {
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .generation()
    }

    /// Keeps `message` in the list on screen while its filter is in force: it is being read.
    pub(crate) fn keep_listed(&self, message: &MessageRef) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        self.list_views
            .lock()
            .expect("list-view mutex poisoned")
            .keep(&scope, message);
    }

    /// The first `window` rows of the list on screen as `view` orders and narrows it, read from
    /// `mailboxes` (`None`: the whole `accounts`), with every message opened under the filter.
    pub(crate) async fn read_listed(
        &self,
        accounts: &[AccountId],
        mailboxes: Option<&[(AccountId, MailboxId)]>,
        view: ListView,
        window: usize,
    ) -> Result<Vec<MailListRow>, engine_api::ApiError> {
        let scope = list_scope(accounts, mailboxes);
        let addresses = self.to_me_addresses(accounts, view.filter).await;
        let filter = view.filter.map(|filter| engine_filter(filter, &addresses));
        let mut rows = self
            .engine
            .mail_list_ordered(scope, filter, mail_order(view.sort), window)
            .await?;
        if view.filter.is_some() {
            self.add_kept(accounts, mailboxes, &mut rows).await;
        }
        Ok(rows)
    }

    /// How many messages of the list meet `filter`.
    pub(crate) async fn count_listed(
        &self,
        accounts: &[AccountId],
        mailboxes: Option<&[(AccountId, MailboxId)]>,
        filter: ListFilter,
    ) -> Option<usize> {
        let addresses = self.to_me_addresses(accounts, Some(filter)).await;
        self.engine
            .mail_count(
                list_scope(accounts, mailboxes),
                Some(engine_filter(filter, &addresses)),
            )
            .await
            .ok()
    }

    /// The addresses "to me" means for `accounts`: each one's own, its aliases and the linked
    /// accounts' ([`account_address_set`](Self::account_address_set)). Read only for that filter.
    async fn to_me_addresses(
        &self,
        accounts: &[AccountId],
        filter: Option<ListFilter>,
    ) -> Vec<String> {
        let mut addresses = Vec::new();
        if filter == Some(ListFilter::ToMe) {
            for account in accounts {
                addresses.extend(self.account_address_set(account).await);
            }
        }
        addresses
    }

    /// Adds the messages opened under the filter that the filtered read left out, while they are
    /// still filed in `mailboxes` (`None`: anywhere in `accounts`).
    async fn add_kept(
        &self,
        accounts: &[AccountId],
        mailboxes: Option<&[(AccountId, MailboxId)]>,
        rows: &mut Vec<MailListRow>,
    ) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        let mut kept = self
            .list_views
            .lock()
            .expect("list-view mutex poisoned")
            .kept(&scope);
        kept.retain(|(account, key)| {
            !rows
                .iter()
                .any(|row| row.account.as_str() == account && row.mail.key.as_str() == key)
        });
        let mut by_account: HashMap<String, Vec<ProviderKey>> = HashMap::new();
        for (account, key) in kept {
            if let Ok(key) = ProviderKey::new(key) {
                by_account.entry(account).or_default().push(key);
            }
        }
        for account in accounts {
            let Some(keys) = by_account.get(account.as_str()) else {
                continue;
            };
            let found = self
                .engine
                .mail_by_keys(account, keys)
                .await
                .unwrap_or_default();
            rows.extend(found.into_iter().filter(|row| {
                mailboxes.is_none_or(|pairs| {
                    pairs.iter().any(|(owner, mailbox)| {
                        owner == &row.account && row.mailboxes.contains(mailbox)
                    })
                })
            }));
        }
    }
}

/// Says on `snapshot` how its list is sorted and narrowed, with the menu that changes it.
pub(crate) fn describe(snapshot: &mut MailboxListSnapshot, view: ListView) {
    snapshot.list_view = view;
    snapshot.list_menu = Some(list_view_menu(&view));
}

/// An empty list under a filter says the filter emptied it, whatever else
/// [`explain_list`](App::explain_list) found: clearing the filter is the remedy on screen, and
/// older mail on the server is no answer to it.
pub(crate) fn explain_filtered(snapshot: &mut MailboxListSnapshot) {
    if let (Some(filter), Some(_)) = (snapshot.list_view.filter, snapshot.empty_reason) {
        snapshot.empty_reason = Some(EmptyReason::Filtered(filter));
        snapshot.more_on_server = None;
    }
}

fn list_scope<'a>(
    accounts: &'a [AccountId],
    mailboxes: Option<&'a [(AccountId, MailboxId)]>,
) -> MailListScope<'a> {
    mailboxes.map_or(MailListScope::Accounts(accounts), MailListScope::FiledIn)
}

fn engine_filter(filter: ListFilter, addresses: &[String]) -> MailFilter<'_> {
    match filter {
        ListFilter::Unread => MailFilter::Unread,
        ListFilter::Flagged => MailFilter::Flagged,
        ListFilter::HasFiles => MailFilter::HasAttachment,
        ListFilter::ToMe => MailFilter::AddressedTo(addresses),
    }
}

#[cfg(test)]
#[path = "list_view_tests.rs"]
mod tests;
