//! What the app does about an account's grant beside the dials and the syncs
//! (`docs/provider-oauth.md` rule 12).
//!
//! The token source tries a refused refresh token again by itself, with nothing else under way
//! that would say what comes of it: an account that never connected is synced and dialled by
//! nobody. So the refusal that is one too many asks the person from here, and a renewal connects
//! the account. One whose server refuses what the grant brings is dialled again from here too,
//! since only that server can say whether it still does.

use std::{sync::Arc, time::Duration};

use engine_api::AccountId;
use mailcal_account::SignInRefusals;

use crate::{MailcalApp, account_registry::grants::GrantNews};

/// How long after a server refused a freshly issued token the account is dialled again: past the
/// pause in which no other token is issued, and in which another refusal would not count.
const DIAL_LATER: Duration =
    Duration::from_secs(SignInRefusals::TOKENS_APART.unsigned_abs().as_secs() + 1);

impl MailcalApp {
    /// Acts on what becomes of a grant from here on. Off the runtime, whose thread must not drop
    /// the last handle on the app.
    pub(crate) fn act_on_grant_news(self: &Arc<Self>) {
        let app = Arc::downgrade(self);
        self.registry.on_grant_news(Box::new(move |id, news| {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Some(app) = app.upgrade() {
                    match news {
                        GrantNews::Over => app.ask_to_sign_in(&id),
                        GrantNews::Renewed => app.restore(&id),
                    }
                }
            });
        }));
    }

    /// `id` and the shared stores its sign-in opens.
    fn signed_in_by(&self, id: &str) -> Vec<AccountId> {
        AccountId::try_from(id)
            .into_iter()
            .filter(|_| self.registry.contains(id))
            .chain(
                self.registry
                    .shared_children(id)
                    .into_iter()
                    .map(|child| child.id),
            )
            .collect()
    }

    /// Asks the person to sign in to `id` again, and takes it and its shared stores out of the
    /// queue: a Refresh would present what was just refused.
    fn ask_to_sign_in(&self, id: &str) {
        for account in self.signed_in_by(id) {
            // Renewed between the refusal and here: that is the later news.
            if !self.app.asks_to_sign_in(&account) {
                continue;
            }
            self.app.note_signin_expired(&account);
            self.disconnected
                .lock()
                .expect("disconnected mutex poisoned")
                .remove(account.as_str());
        }
    }

    /// Withdraws what was asked about `id`, then syncs it, with the shared stores it opens, on
    /// the connections it has, or dials it when it has none. One being dialled is left to that
    /// dial, which either used the renewed grant or is followed by another
    /// ([`Self::follow_up_on_grants`]).
    pub(super) fn restore(&self, id: &str) {
        let accounts = self.signed_in_by(id);
        let Some(account) = accounts.first() else {
            return;
        };
        self.app.note_grant_renewed(account);
        let dialled = crate::retry::while_dialled(&self.redialling, id, || {
            self.registry.renewed_mid_dial().insert(id.to_owned());
        });
        if dialled {
            return;
        }
        let mut waiting = Vec::new();
        for account in accounts {
            if self.is_connected(&account) {
                let app = Arc::clone(&self.app);
                self.runtime
                    .spawn(async move { app.refresh_repaired_account(&account).await });
            } else {
                self.queue(account.as_str());
                waiting.push(account.as_str().to_owned());
            }
        }
        self.retry_only(&waiting);
    }

    /// What is left to do about the grants of the accounts in `dialled`, whose dial has ended:
    /// one renewed meanwhile, and that the dial did not connect, is dialled again at once, since
    /// the dial may have been told of the refusal before it; one in `refused_by_server` later.
    pub(crate) fn follow_up_on_grants(
        self: &Arc<Self>,
        dialled: &[String],
        refused_by_server: Vec<String>,
    ) {
        let renewed: Vec<String> = {
            let mut renewed = self.registry.renewed_mid_dial();
            dialled
                .iter()
                .filter(|id| renewed.remove(id.as_str()))
                .cloned()
                .collect()
        };
        for id in renewed {
            self.dial_unless_connected(&id);
        }
        for id in refused_by_server {
            // One wait for an account, however many dials ended in a refusal meanwhile.
            if !self.registry.dialled_later().insert(id.clone()) {
                continue;
            }
            let app = Arc::downgrade(self);
            self.runtime.spawn(async move {
                tokio::time::sleep(DIAL_LATER).await;
                std::thread::spawn(move || {
                    if let Some(app) = app.upgrade() {
                        app.dial_refused_again(&id);
                    }
                });
            });
        }
    }

    /// Dials `id` again, whose server refused what its grant brought, asked about or not: it can
    /// take the next one.
    pub(crate) fn dial_refused_again(&self, id: &str) {
        self.registry.dialled_later().remove(id);
        let refused = AccountId::try_from(id).is_ok_and(|id| self.app.refused_by_its_server(&id));
        if refused && !crate::retry::while_dialled(&self.redialling, id, || {}) {
            self.dial_unless_connected(id);
        }
    }

    fn dial_unless_connected(&self, id: &str) {
        let waits = AccountId::try_from(id).is_ok_and(|account| !self.is_connected(&account));
        if waits && self.registry.contains(id) {
            self.queue(id);
            self.retry_only(&[id.to_owned()]);
        }
    }

    fn queue(&self, id: &str) {
        self.disconnected
            .lock()
            .expect("disconnected mutex poisoned")
            .insert(id.to_owned());
    }

    fn is_connected(&self, account: &AccountId) -> bool {
        let app = Arc::clone(&self.app);
        let account = account.clone();
        self.runtime
            .block_on(|| async move { app.is_dialled(&account).await })
    }
}
