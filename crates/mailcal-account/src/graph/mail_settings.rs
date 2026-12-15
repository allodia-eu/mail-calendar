//! The out-of-office reply and the inbox rules of [`ReconnectingGraphProvider`]: a read made once
//! more on a new client after a dead connection, a write made once. Graph keeps both on every
//! own mailbox, over the API, so the wrapper offers them as the provider it forwards to does;
//! whether the grant may read them is known only by asking, and a grant without
//! `MailboxSettings.ReadWrite` is answered `403`, a permanent refusal the pages offer to sign in
//! again for.

use async_trait::async_trait;
use engine_api::{
    AccountId, Label, LabelChange, LabelReceipt, LabelSupport, MailLabels, MailRule, MailRules,
    ProviderResult, RuleSet, RuleVocabulary, RulesReceipt, Vacation, VacationPrecondition,
    VacationReceipt, VacationResponse, VacationVocabulary, WriteGuard,
};

use super::ReconnectingGraphProvider;

#[async_trait]
impl MailLabels for ReconnectingGraphProvider {
    fn label_support(&self, account: &AccountId) -> LabelSupport {
        self.delegate.last().label_support(account)
    }

    async fn list_labels(&self, account: &AccountId) -> ProviderResult<Vec<Label>> {
        self.delegate
            .retrying(|provider| async move { provider.list_labels(account).await })
            .await
    }

    async fn change_label(
        &self,
        account: &AccountId,
        change: &LabelChange,
    ) -> ProviderResult<LabelReceipt> {
        self.delegate
            .once(|provider| async move { provider.change_label(account, change).await })
            .await
    }
}

#[async_trait]
impl MailRules for ReconnectingGraphProvider {
    async fn rule_vocabulary(&self, account: &AccountId) -> ProviderResult<RuleVocabulary> {
        self.delegate
            .retrying(|provider| async move { provider.rule_vocabulary(account).await })
            .await
    }

    /// The delegate's own guard, which does not depend on a connection.
    fn rules_write_guard(&self) -> WriteGuard {
        self.delegate.last().rules_write_guard()
    }

    async fn read_rules(&self, account: &AccountId) -> ProviderResult<RuleSet> {
        self.delegate
            .retrying(|provider| async move { provider.read_rules(account).await })
            .await
    }

    async fn replace_rules(
        &self,
        account: &AccountId,
        base: &RuleSet,
        rules: &[MailRule],
    ) -> ProviderResult<RulesReceipt> {
        self.delegate
            .once(|provider| async move { provider.replace_rules(account, base, rules).await })
            .await
    }
}

#[async_trait]
impl Vacation for ReconnectingGraphProvider {
    async fn vocabulary(&self, account: &AccountId) -> ProviderResult<VacationVocabulary> {
        self.delegate
            .retrying(|provider| async move { Vacation::vocabulary(&*provider, account).await })
            .await
    }

    /// The delegate's own guard, which does not depend on a connection.
    fn vacation_write_guard(&self) -> WriteGuard {
        Vacation::vacation_write_guard(&*self.delegate.last())
    }

    async fn read_vacation(&self, account: &AccountId) -> ProviderResult<VacationResponse> {
        self.delegate
            .retrying(|provider| async move { provider.read_vacation(account).await })
            .await
    }

    async fn set_vacation(
        &self,
        account: &AccountId,
        precondition: VacationPrecondition<'_>,
        new: &VacationResponse,
    ) -> ProviderResult<VacationReceipt> {
        self.delegate
            .once(|provider| async move { provider.set_vacation(account, precondition, new).await })
            .await
    }
}
