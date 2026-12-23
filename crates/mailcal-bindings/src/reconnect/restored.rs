//! Bringing an account back once its refused grant was renewed after all
//! (`docs/provider-oauth.md` rule 12).
//!
//! The renewal comes from the token source, which tries a refused token again by itself, so
//! nothing else is under way that would connect the account.

use std::sync::Arc;

use engine_api::AccountId;

use crate::MailcalApp;

impl MailcalApp {
    /// Has every account whose grant is renewed after a refusal brought back, from here on. Off
    /// the runtime, whose thread must not drop the last handle on the app.
    pub(crate) fn restore_renewed_grants(self: &Arc<Self>) {
        let app = Arc::downgrade(self);
        self.registry.on_grant_restored(Box::new(move |id| {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Some(app) = app.upgrade() {
                    app.restore(&id);
                }
            });
        }));
    }

    /// Withdraws what was asked about `id`, then syncs it, with the shared stores it opens, on
    /// the connections it has, or dials it when it has none. A dial still under way is left to
    /// use the renewed grant; one that gave its verdict already is followed by another.
    fn restore(&self, id: &str) {
        let Ok(account) = AccountId::try_from(id) else {
            return;
        };
        let asked = self.app.note_grant_renewed(&account);
        let gave_up = asked
            || self
                .disconnected
                .lock()
                .expect("disconnected mutex poisoned")
                .contains(id);
        let dialling = crate::retry::being_dialled(&self.redialling, id);
        if (dialling && !gave_up) || !self.registry.contains(id) {
            return;
        }
        let accounts = std::iter::once(account).chain(
            self.registry
                .shared_children(id)
                .into_iter()
                .map(|child| child.id),
        );
        let mut waiting = Vec::new();
        for account in accounts {
            let app = Arc::clone(&self.app);
            let asked = account.clone();
            if self
                .runtime
                .block_on(|| async move { app.is_dialled(&asked).await })
            {
                let app = Arc::clone(&self.app);
                self.runtime
                    .spawn(async move { app.refresh_repaired_account(&account).await });
            } else {
                waiting.push(account.as_str().to_owned());
            }
        }
        self.disconnected
            .lock()
            .expect("disconnected mutex poisoned")
            .extend(waiting.iter().cloned());
        self.retry_only(&waiting);
    }
}
