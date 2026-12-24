//! The sign-ins a person declined to have stored, for the notice that says so and its Retry
//! (`docs/credential-record.md`, `docs/notices.md`).

use std::{collections::HashMap, sync::Arc};

use crate::{
    ConnectivitySnapshot, MailcalApp, NoticeKind, allodia::ACCOUNT_ID, notices::UnsavedSignIn,
};

impl MailcalApp {
    /// Each account a person declined to have stored as it is now, that is still in use.
    /// `addresses` names the mail accounts. One the server refuses is left out: its own notice asks
    /// for a new sign-in, which is stored in its place.
    pub(crate) fn unsaved_sign_ins(
        &self,
        connectivity: &ConnectivitySnapshot,
        addresses: &HashMap<String, String>,
    ) -> Vec<UnsavedSignIn> {
        let unsaved = self.credential_store.documents().unsaved();
        unsaved
            .into_iter()
            .filter_map(|(account, what)| {
                let listed = addresses.get(&account).cloned();
                let is_listed = listed.is_some();
                let kind = match listed {
                    Some(_) if connectivity.signin_expired_accounts.contains(&account) => {
                        return None;
                    }
                    Some(address) if what.sign_in => NoticeKind::SignInNotSaved { address },
                    Some(address) => NoticeKind::AccountChangesNotSaved { address },
                    None if account == ACCOUNT_ID => NoticeKind::AllodiaSignInNotSaved {
                        address: self.allodia_address_in_use(connectivity)?,
                    },
                    None => NoticeKind::ZoomSignInNotSaved {
                        address: self.zoom_address_in_use(&account)?,
                    },
                };
                Some(UnsavedSignIn {
                    account,
                    kind,
                    listed: is_listed,
                    offering: what.offering,
                })
            })
            .collect()
    }

    fn allodia_address_in_use(&self, connectivity: &ConnectivitySnapshot) -> Option<String> {
        if connectivity.allodia_sign_in_ended.is_some() {
            return None;
        }
        let signed_in = self.allodia.lock().expect("allodia account lock");
        signed_in.as_ref().map(|stored| stored.email.clone())
    }

    fn zoom_address_in_use(&self, account: &str) -> Option<String> {
        let ended = self.account_work.zoom.ended();
        let grants = self.registry.accounts().zoom();
        grants
            .get(account)
            .filter(|_| ended.iter().all(|(ended, _)| ended != account))
            .map(|grant| grant.config.email.clone())
    }

    /// The Retry of the notice `id`, which [`Self::unsaved_sign_ins`] raised: offers the store that
    /// sign-in again, off the host's thread, and says on the notice when it is still not stored.
    /// Pressed while it is being offered, it does nothing.
    pub(crate) fn retry_sign_in_save(&self, id: String) {
        let unsaved = self.credential_store.documents().unsaved();
        let Some(account) = unsaved
            .into_keys()
            .find(|account| UnsavedSignIn::raises(account, &id))
        else {
            return;
        };
        // Weak: a question nobody answers keeps no core.
        let app = self.rediscovery.app().map(|app| Arc::downgrade(&app));
        self.credential_store.offer_now(&account, move || {
            if let Some(app) = app.as_ref().and_then(std::sync::Weak::upgrade) {
                app.settle_retry_of(&id);
            }
        });
    }

    /// Signals the notices whenever a sign-in a person declined comes, goes or is offered again.
    pub(crate) fn watch_unsaved_sign_ins(&self) {
        let mut changes = self.credential_store.documents().unsaved_changes();
        let app = Arc::downgrade(&self.app);
        self.runtime.spawn(async move {
            while changes.changed().await.is_ok() {
                let Some(app) = app.upgrade() else { return };
                app.signal_notices();
            }
        });
    }
}

#[cfg(test)]
#[path = "app_unsaved_sign_ins_tests.rs"]
mod tests;
