//! Whether an account offers rules, asked when something first needs to know (`docs/mail-rules.md`,
//! rule 24): a reading view opening one of its messages, or a row menu built for it. The ask runs
//! on its own, never in the page's serial queue, so a slow ManageSieve server delays no read,
//! write or rule made from a message. The answer is kept in memory until the account's uses or
//! credentials change or it goes.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use engine_api::{AccountId, Provider};
use mailcal_rules::mail_rules::RulesOffer;

use super::{RulesState, Runner};
use crate::{App, Surface};

/// How long an account that could not be reached is left alone before it is asked again.
pub(super) const OFFER_BACKOFF: Duration = Duration::from_mins(5);

impl RulesState {
    /// The answer kept for `account`, when it is a settled one: a server that was not reached
    /// says nothing and is asked again next time.
    fn settled(&self, account: &str) -> Option<RulesOffer> {
        self.offers
            .iter()
            .find(|(id, _)| id.as_str() == account)
            .map(|(_, offer)| *offer)
            .filter(|offer| matches!(offer, RulesOffer::Offered | RulesOffer::NotOffered))
    }

    /// Drops what is known of `account`'s offer, and the answer an ask on its way would bring.
    /// `answer` also drops the kept answer: the page's own recheck replaces it when it is open.
    pub(super) fn forget_offer(&mut self, account: &AccountId, answer: bool) {
        self.unreached.remove(account);
        if answer {
            self.offers.remove(account);
        }
        self.asking.remove(account);
        self.to_ask.retain(|(id, _)| id != account);
    }
}

impl<P: Provider> App<P> {
    /// Whether `account` offers mail rules, as the page's picker says it: the one answer behind
    /// Create rule in a row menu and in the reading view. Read from memory. An account not asked
    /// yet is asked, on its own task, and answers `false` until the answer arrives, which raises
    /// [`Surface::Reading`].
    #[must_use]
    pub fn rules_offered(&self, account: &str) -> bool {
        let id = {
            let state = self.rules_state();
            if let Some(offer) = state.settled(account) {
                return offer == RulesOffer::Offered;
            }
            if state.asking.keys().any(|id| id.as_str() == account) {
                return false;
            }
            let backoff = state.offer_backoff.unwrap_or(OFFER_BACKOFF);
            let waiting = state
                .unreached
                .iter()
                .any(|(id, at)| id.as_str() == account && at.elapsed() < backoff);
            if waiting {
                return false;
            }
            self.accounts
                .senders()
                .into_iter()
                .map(|(id, _)| id)
                .find(|id| id.as_str() == account)
        };
        let Some(id) = id else {
            return false;
        };
        let runner = {
            let mut state = self.rules_state();
            if state.asking.contains_key(&id) {
                return false;
            }
            state.ask_token += 1;
            let token = state.ask_token;
            state.asking.insert(id.clone(), token);
            state.to_ask.push((id, token));
            state.offer_runner.clone()
        };
        if let Some(Runner(run)) = runner {
            run();
        }
        false
    }

    /// Asks, once each, the accounts whose mail the list in view shows (a folder, an account, or
    /// every account on the unified list), so the answer is there before the first row menu. Run
    /// when a folder or account is opened and when the list is pulled, never by a sync or a
    /// connect.
    pub(crate) fn ask_offers_in_view(&self) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        let shown: Vec<AccountId> = match scope.account() {
            Some(account) => vec![account.clone()],
            None if scope == crate::Scope::Outbox => Vec::new(),
            None => self
                .accounts
                .senders()
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
        };
        for account in shown {
            let _ = self.rules_offered(account.as_str());
        }
    }

    /// Gives the core what starts [`App::run_offer_asks`] off the caller's thread.
    pub fn set_rules_offer_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.rules_state().offer_runner = Some(Runner(Arc::new(runner)));
    }

    /// Asks the accounts [`App::rules_offered`] queued, all at once, and keeps each settled
    /// answer that is still wanted: one asked about before its account's uses changed is dropped.
    pub async fn run_offer_asks(&self) {
        let asks = std::mem::take(&mut self.rules_state().to_ask);
        let asked = asks.into_iter().map(|(id, token)| async move {
            let offer = self.offer_of(&id).await;
            let kept = {
                let mut state = self.rules_state();
                let wanted = state.asking.get(&id) == Some(&token);
                if wanted {
                    state.asking.remove(&id);
                }
                let settled = matches!(offer, RulesOffer::Offered | RulesOffer::NotOffered);
                let kept = wanted && settled && self.uses_mail(&id);
                if wanted && !settled {
                    state.unreached.insert(id.clone(), Instant::now());
                }
                if kept {
                    state.unreached.remove(&id);
                    state.offers.insert(id, offer);
                }
                kept
            };
            if kept {
                self.reading.resignal();
                self.observer.surface_changed(Surface::Rules);
            }
        });
        futures::future::join_all(asked).await;
    }
}
