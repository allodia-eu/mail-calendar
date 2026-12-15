//! The mail rules and the out-of-office reply of [`ReconnectingImapProvider`], over ManageSieve: a
//! read made once more on a fresh binding after a dead connection, a write made once. Offered
//! where the delegate bound last offered them, which is where ManageSieve answered the account's
//! connect and the folder is the account's own.

use std::sync::Arc;

use async_trait::async_trait;
use engine_api::{
    AccountId, MailRule, MailRules, Provider, ProviderError, ProviderResult, RuleSet,
    RuleVocabulary, RulesReceipt, Vacation, VacationPrecondition, VacationReceipt,
    VacationResponse, VacationVocabulary, WriteGuard,
};

use super::ReconnectingImapProvider;
use crate::shared_client::lost_its_connection;

/// Which of the account's settings a delegate offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Offers {
    pub(super) rules: bool,
    pub(super) vacation: bool,
    pub(super) labels: bool,
}

impl Offers {
    pub(super) fn of(provider: &dyn Provider) -> Self {
        Self {
            rules: provider.mail_rules().is_some(),
            vacation: provider.vacation().is_some(),
            labels: provider.mail_labels().is_some(),
        }
    }
}

impl ReconnectingImapProvider {
    /// What the live delegate offers, or what the last one did while none is bound.
    pub(super) fn offers(&self) -> Offers {
        let live = self
            .cached
            .lock()
            .expect("imap delegate mutex poisoned")
            .as_ref()
            .map(|provider| Offers::of(provider.as_ref()));
        let mut last = self.last_offers.lock().expect("imap offers mutex poisoned");
        if let Some(live) = live {
            *last = live;
        }
        *last
    }

    /// Runs `call` once on the live delegate: a write that may have been applied before the
    /// connection died. A lost connection still drops the session for the next call.
    pub(super) async fn once<T, F, Fut>(&self, call: F) -> ProviderResult<T>
    where
        F: FnOnce(Arc<dyn Provider>) -> Fut + Send,
        Fut: Future<Output = ProviderResult<T>> + Send,
    {
        let provider = self.delegate().await?;
        call(provider).await.inspect_err(|err| {
            if lost_its_connection(err) {
                self.invalidate();
            }
        })
    }

    /// The delegate's guard of `kind`; a guarded write where it offers none, which is the
    /// cautious answer.
    fn last_guard(&self, guard: impl Fn(&dyn Provider) -> Option<WriteGuard>) -> WriteGuard {
        self.cached
            .lock()
            .expect("imap delegate mutex poisoned")
            .as_ref()
            .and_then(|provider| guard(provider.as_ref()))
            .unwrap_or(WriteGuard::Enforced)
    }
}

/// `provider`'s rules, or a failure when the binding no longer offers them.
fn rules_of(provider: &dyn Provider) -> ProviderResult<&dyn MailRules> {
    provider
        .mail_rules()
        .ok_or_else(|| ProviderError::invalid_state("the account no longer offers mail rules"))
}

/// `provider`'s reply, or a failure when the binding no longer offers one.
fn vacation_of(provider: &dyn Provider) -> ProviderResult<&dyn Vacation> {
    provider.vacation().ok_or_else(|| {
        ProviderError::invalid_state("the account no longer offers an out-of-office reply")
    })
}

#[async_trait]
impl MailRules for ReconnectingImapProvider {
    async fn rule_vocabulary(&self, account: &AccountId) -> ProviderResult<RuleVocabulary> {
        let account = account.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            async move { rules_of(provider.as_ref())?.rule_vocabulary(&account).await }
        })
        .await
    }

    fn rules_write_guard(&self) -> WriteGuard {
        self.last_guard(|provider| provider.mail_rules().map(MailRules::rules_write_guard))
    }

    async fn read_rules(&self, account: &AccountId) -> ProviderResult<RuleSet> {
        let account = account.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            async move { rules_of(provider.as_ref())?.read_rules(&account).await }
        })
        .await
    }

    async fn replace_rules(
        &self,
        account: &AccountId,
        base: &RuleSet,
        rules: &[MailRule],
    ) -> ProviderResult<RulesReceipt> {
        self.once(|provider| async move {
            rules_of(provider.as_ref())?
                .replace_rules(account, base, rules)
                .await
        })
        .await
    }
}

#[async_trait]
impl Vacation for ReconnectingImapProvider {
    async fn vocabulary(&self, account: &AccountId) -> ProviderResult<VacationVocabulary> {
        let account = account.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            async move { vacation_of(provider.as_ref())?.vocabulary(&account).await }
        })
        .await
    }

    fn vacation_write_guard(&self) -> WriteGuard {
        self.last_guard(|provider| provider.vacation().map(Vacation::vacation_write_guard))
    }

    async fn read_vacation(&self, account: &AccountId) -> ProviderResult<VacationResponse> {
        let account = account.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            async move {
                vacation_of(provider.as_ref())?
                    .read_vacation(&account)
                    .await
            }
        })
        .await
    }

    async fn set_vacation(
        &self,
        account: &AccountId,
        precondition: VacationPrecondition<'_>,
        new: &VacationResponse,
    ) -> ProviderResult<VacationReceipt> {
        self.once(|provider| async move {
            vacation_of(provider.as_ref())?
                .set_vacation(account, precondition, new)
                .await
        })
        .await
    }
}

#[cfg(test)]
#[path = "reconnect_settings_tests.rs"]
mod tests;
