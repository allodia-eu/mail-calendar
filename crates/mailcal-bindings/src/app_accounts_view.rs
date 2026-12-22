//! Settings → Accounts: the snapshot every client draws it from, and what removing an account does
//! to the links other accounts hold to it.

use crate::{
    AccountsSnapshot, LinkSlot, MailSyncTechnology, MailcalApp, MailcalError, accounts_view,
};

impl MailcalApp {
    /// Asks `id`'s calendar server, once per registration and off this thread, which addresses it
    /// schedules as, and signals Settings when it named some, so the next snapshot suggests
    /// links from them.
    fn ask_calendar_users(&self, id: &str) {
        if !self.registry.begin_calendar_ask(id) {
            return;
        }
        let Ok(account) = engine_api::AccountId::try_from(id) else {
            return;
        };
        let (app, registry, id) = (
            std::sync::Arc::clone(&self.app),
            std::sync::Arc::clone(&self.registry),
            id.to_owned(),
        );
        self.runtime.spawn(async move {
            let answer = app
                .calendar_user_addresses(&account)
                .await
                .map(|addresses| addresses.addresses().to_vec());
            let named = answer
                .as_ref()
                .is_some_and(|addresses| !addresses.is_empty());
            registry.calendar_answered(&id, answer);
            if named {
                app.accounts_changed();
            }
        });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Every account on this device, mail or not, in the order the host stored them: what each
    /// is used for, in what state, and which accounts it relies on. Pulled after a
    /// [`Surface::Settings`](crate::Surface::Settings) signal, which adding, removing and signing
    /// an account in again all raise, and after a
    /// [`Surface::Notices`](crate::Surface::Notices) one, which a provider refusing a calendar
    /// raises.
    ///
    /// An empty list means the last account is gone, and the client returns to first-run setup.
    pub fn accounts_snapshot(&self) -> AccountsSnapshot {
        let order = self.app.account_ids();
        let mut facts = self.registry.facts();
        let position = |id: &str| {
            order
                .iter()
                .position(|listed| listed.as_str() == id)
                .unwrap_or(usize::MAX)
        };
        facts.sort_by(|a, b| position(&a.id).cmp(&position(&b.id)).then(a.id.cmp(&b.id)));
        // Kept fresh for each account's page, which is read from memory.
        self.read_mail_rows_ahead();
        for account in &mut facts {
            if account
                .chosen
                .contains(mailcal_account::Capability::Calendar)
            {
                account.calendar_addresses = self.registry.calendar_addresses(&account.id);
                self.ask_calendar_users(&account.id);
            }
        }
        let mut accounts =
            accounts_view::entries(&facts, &self.refused_uses(), &self.app.every_use_problem());
        for (entry, account) in accounts.iter_mut().zip(&facts) {
            entry.mail_sync = MailSyncTechnology::of(
                account.kind,
                account.chosen.contains(mailcal_account::Capability::Mail),
                mailcal_account::gmail_mail_route(&account.address),
            );
        }
        let meeting_accounts = accounts_view::meeting_accounts(&accounts);
        AccountsSnapshot {
            accounts,
            meeting_accounts,
        }
    }

    /// Links `account_id` in `slot` to `target`, one of the entry's `link_candidates`, or clears
    /// that link when `target` is `None`, and stores every account it changed. Naming a mail
    /// account from a calendar links that mail account to the calendar too.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for an unknown account or a target the slot may not name,
    /// and [`MailcalError::Connect`] when the host's store refused a write; the link then holds,
    /// and saving it is tried again by itself.
    pub fn set_account_link(
        &self,
        account_id: String,
        slot: LinkSlot,
        target: Option<String>,
    ) -> Result<(), MailcalError> {
        let changed = self
            .registry
            .set_link(&account_id, slot, target.as_deref())?;
        self.app.accounts_changed();
        for id in changed {
            self.store_account(&id)?;
        }
        Ok(())
    }
}

impl MailcalApp {
    /// Stops every link between `account` and `from`, which takes a use from it, and stores each
    /// account that changed.
    pub(crate) fn stop_linking(&self, account: &str, from: &str) -> Result<(), MailcalError> {
        let changed = self.registry.unlink(account, from);
        self.app.accounts_changed();
        for id in changed {
            self.store_account(&id)?;
        }
        Ok(())
    }

    /// Clears every link the other accounts hold to `removed`, and stores each account it
    /// changed.
    ///
    /// A store that refuses is logged, and is offered the account again by itself. Until it takes
    /// it, the link it kept names an account that no longer exists, which reads as no link.
    pub(crate) fn clear_links_to(&self, removed: &str) {
        for id in self.registry.clear_links_to(removed) {
            if let Err(err) = self.store_account(&id) {
                log::warn!(
                    "credentials: [{}] a link to a removed account could not be cleared from \
                     this account's stored config ({err})",
                    mailcal_account::account_log_handle(&id),
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "app_accounts_view_tests.rs"]
mod tests;
