//! An account's calendars on the pane as soon as the engine has stored their list, rather than
//! once every calendar's events have downloaded (`docs/calendar-pane.md`).

use std::sync::Mutex;

use engine_api::{AccountId, Calendar, Provider, SyncCommit, SyncObserver};
use futures::channel::oneshot;

use crate::{App, accounts::Account, calendar_cache::CachedCalendar};

/// Says once, on its receiver, that a calendar pass has stored the account's calendar list.
pub(crate) struct ListStored(Mutex<Option<oneshot::Sender<()>>>);

impl ListStored {
    /// The observer, and the receiver it answers. Dropping the observer without the word ends the
    /// receiver's wait with an error: a list that failed is drawn by nothing.
    pub(crate) fn new() -> (Self, oneshot::Receiver<()>) {
        let (stored, listed) = oneshot::channel();
        (Self(Mutex::new(Some(stored))), listed)
    }
}

impl SyncObserver for ListStored {
    fn committed(&self, _commit: &SyncCommit<'_>) {}

    fn calendar_list_synced(&self, _account: &AccountId, _calendars: &[Calendar]) {
        if let Some(stored) = self.0.lock().expect("list word poisoned").take() {
            let _ = stored.send(());
        }
    }
}

/// The cache's rows for `account`'s calendars `listed`, the server's default first, so the first
/// writable row `mark_default` falls back to is the calendar `calendar_for_new_events` picks.
/// What the account allows is filled in afterwards, by `apply_accounts`.
pub(crate) fn cached_calendars<P: Provider>(
    account: &Account<P>,
    mut listed: Vec<Calendar>,
) -> Vec<CachedCalendar> {
    listed.sort_by_key(|calendar| !calendar.is_default);
    listed
        .into_iter()
        .map(|calendar| CachedCalendar {
            account: account.id.as_str().to_owned(),
            account_address: account.identity.email.clone(),
            id: calendar.id.key().as_str().to_owned(),
            name: calendar.name,
            server_color: calendar.color,
            may_write: calendar.access.may_write,
            can_write: false,
            can_invite: false,
            can_check_availability: false,
            can_list_rooms: false,
            writes_meetings: false,
            server_meetings: calendar.native_conferences,
            account_meetings: Vec::new(),
        })
        .collect()
}

impl<P: Provider> App<P> {
    /// Puts the calendars the store now lists for `id` on the pane, in its account's place, and
    /// signals only when that changed the rows.
    ///
    /// Neither the occurrences nor the window move: a week the account's events have not reached
    /// is still one nobody has looked at (`docs/calendar.md`), never an empty one, and the
    /// rebuild that ends the pass settles both.
    pub(crate) async fn redraw_listed_calendars(&self, id: &AccountId) {
        let listed = self.engine.calendars(id).await.unwrap_or_default();
        let accounts = self.accounts.read().await;
        let Some(account) = accounts.iter().find(|account| account.id == *id) else {
            return;
        };
        let mut fresh = cached_calendars(account, listed);
        self.apply_accounts(&mut fresh, &accounts);
        let changed = {
            let mut cache = self.calendar_cache.lock().expect("calendar cache poisoned");
            let mut rows = Vec::with_capacity(cache.calendars.len() + fresh.len());
            for account in accounts.iter() {
                if account.id == *id {
                    rows.append(&mut fresh);
                } else {
                    rows.extend(
                        cache
                            .calendars
                            .iter()
                            .filter(|row| row.account == account.id.as_str())
                            .cloned(),
                    );
                }
            }
            let changed = rows != cache.calendars;
            cache.calendars = rows;
            changed
        };
        drop(accounts);
        if changed {
            self.calendar.resignal();
        }
    }
}
