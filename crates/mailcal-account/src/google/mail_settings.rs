//! The filters and the out-of-office reply of `ReconnectingGmailProvider`: a read made once more
//! on a new client after a dead connection, a write made once. Gmail keeps both on every account,
//! over the API, so the wrapper offers them as the provider it forwards to does.

use async_trait::async_trait;
use engine_core::{
    ids::AccountId,
    rules::{MailRule, RuleSet, RuleVocabulary, RulesReceipt},
    vacation::{VacationReceipt, VacationResponse, VacationVocabulary},
};
use engine_provider::{MailRules, ProviderResult, Vacation, VacationPrecondition, WriteGuard};

use super::ReconnectingGmailProvider;

impl ReconnectingGmailProvider {
    /// What the API delegate built last says of `guard`; a guarded write where none is built yet,
    /// which is the cautious answer.
    fn last_guard(
        &self,
        guard: impl Fn(&provider_google::GmailProvider) -> WriteGuard,
    ) -> WriteGuard {
        self.cached
            .lock()
            .expect("gmail delegate mutex poisoned")
            .as_ref()
            .map_or(WriteGuard::Enforced, |built| guard(&built.provider))
    }
}

#[async_trait]
impl MailRules for ReconnectingGmailProvider {
    async fn rule_vocabulary(&self, account: &AccountId) -> ProviderResult<RuleVocabulary> {
        self.retrying(false, |provider| async move {
            provider.rule_vocabulary(account).await
        })
        .await
    }

    fn rules_write_guard(&self) -> WriteGuard {
        self.last_guard(MailRules::rules_write_guard)
    }

    async fn read_rules(&self, account: &AccountId) -> ProviderResult<RuleSet> {
        self.retrying(false, |provider| async move {
            provider.read_rules(account).await
        })
        .await
    }

    async fn replace_rules(
        &self,
        account: &AccountId,
        base: &RuleSet,
        rules: &[MailRule],
    ) -> ProviderResult<RulesReceipt> {
        self.once(|provider| async move { provider.replace_rules(account, base, rules).await })
            .await
    }
}

#[async_trait]
impl Vacation for ReconnectingGmailProvider {
    async fn vocabulary(&self, account: &AccountId) -> ProviderResult<VacationVocabulary> {
        self.retrying(false, |provider| async move {
            Vacation::vocabulary(&*provider, account).await
        })
        .await
    }

    fn vacation_write_guard(&self) -> WriteGuard {
        self.last_guard(Vacation::vacation_write_guard)
    }

    async fn read_vacation(&self, account: &AccountId) -> ProviderResult<VacationResponse> {
        self.retrying(false, |provider| async move {
            provider.read_vacation(account).await
        })
        .await
    }

    async fn set_vacation(
        &self,
        account: &AccountId,
        precondition: VacationPrecondition<'_>,
        new: &VacationResponse,
    ) -> ProviderResult<VacationReceipt> {
        self.once(|provider| async move { provider.set_vacation(account, precondition, new).await })
            .await
    }
}
