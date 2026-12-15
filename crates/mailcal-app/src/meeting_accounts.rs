//! Accounts used for video meetings alone, a Zoom account (`docs/conferencing.md` rule 17): what
//! the host connects and disconnects, and what Settings → Videoconferencing lists.

use std::sync::Arc;

use engine_api::{AccountId, MeetingService, Provider};
use mailcal_viewmodel::calendar::ServiceAccount;

use crate::{App, Surface, accounts::MeetingAccount};

impl<P: Provider> App<P> {
    /// Offers `meetings` through the account `id`, named by `address`, on every writable
    /// calendar, in the place of the account's earlier connection. A boot connects each stored
    /// one; a sign-in connects the new one.
    pub async fn connect_meeting_account(
        &self,
        id: AccountId,
        address: String,
        meetings: Arc<dyn MeetingService>,
    ) {
        self.accounts.connect_meeting_only(MeetingAccount {
            id,
            address,
            meetings,
        });
        self.meeting_accounts_changed().await;
    }

    /// Stops offering the meetings of the account `id`; whether it was connected. An event's
    /// meeting made through it stays at the service (rule 15).
    pub async fn disconnect_meeting_account(&self, id: &AccountId) -> bool {
        let was = self.accounts.disconnect_meeting_only(id);
        if was {
            self.meeting_accounts_changed().await;
        }
        was
    }

    /// What makes the meetings of the account `id`: its own connection's, or a meeting-only
    /// account's.
    pub(crate) async fn meeting_maker(&self, id: &AccountId) -> Option<Arc<dyn MeetingService>> {
        if let Some(account) = self
            .accounts
            .meeting_only()
            .into_iter()
            .find(|account| account.id == *id)
        {
            return Some(account.meetings);
        }
        self.account_handle(id)
            .await
            .and_then(|account| account.meetings.clone())
    }

    /// The meeting-only accounts, as Settings → Videoconferencing lists them.
    pub fn service_accounts(&self) -> Vec<ServiceAccount> {
        self.accounts
            .meeting_only()
            .into_iter()
            .map(|account| ServiceAccount {
                account: account.id.as_str().to_owned(),
                address: account.address,
                service: mailcal_account::MeetingChoice::Account {
                    service: account.meetings.service(),
                    account: account.id,
                }
                .name(),
            })
            .collect()
    }

    async fn meeting_accounts_changed(&self) {
        self.refresh_calendar_accounts().await;
        self.observer.surface_changed(Surface::Settings);
    }
}
