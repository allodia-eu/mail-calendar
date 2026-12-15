//! The filters and the out-of-office reply of `ReconnectingGmailProvider`: a read made once more
//! on a new client after a dead connection, a write made once. Gmail keeps both on every account,
//! over the API, so the wrapper offers them as the provider it forwards to does.

use async_trait::async_trait;
use engine_api::{
    AccountId, Label, LabelChange, LabelReceipt, LabelSupport, MailLabels, MailRule, MailRules,
    ProviderResult, RuleSet, RuleVocabulary, RulesReceipt, Vacation, VacationPrecondition,
    VacationReceipt, VacationResponse, VacationVocabulary, WriteGuard,
};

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

impl ReconnectingGmailProvider {
    /// What Gmail's label list allows, or `None` where it cannot be known: no delegate is built
    /// and no client can be made. Gmail's support does not depend on the account or a connection,
    /// so a delegate that is not built yet is stood in for by one made on the shared client,
    /// which costs no request.
    fn known_label_support(&self, account: &AccountId) -> Option<LabelSupport> {
        let built = self
            .cached
            .lock()
            .expect("gmail delegate mutex poisoned")
            .as_ref()
            .map(|built| built.provider.label_support(account));
        built.or_else(|| {
            let (_, client) = self.client.current().ok()?;
            Some(provider_google::GmailProvider::new(client).label_support(account))
        })
    }
}

impl ReconnectingGmailProvider {
    /// Whether what Gmail's labels allow can be known.
    pub(super) fn labels_known(&self) -> bool {
        self.cached
            .lock()
            .expect("gmail delegate mutex poisoned")
            .is_some()
            || self.client.current().is_ok()
    }
}

#[async_trait]
impl MailLabels for ReconnectingGmailProvider {
    /// Gmail's own support. Only called where [`Provider::mail_labels`] offered the labels, which
    /// it does when the support is known; the answer for an account whose client cannot be made
    /// is the one of a keyword account, which no account that offers labels reaches.
    fn label_support(&self, account: &AccountId) -> LabelSupport {
        self.known_label_support(account)
            .unwrap_or_else(LabelSupport::keywords)
    }

    async fn list_labels(&self, account: &AccountId) -> ProviderResult<Vec<Label>> {
        self.retrying(false, |provider| async move {
            provider.list_labels(account).await
        })
        .await
    }

    async fn change_label(
        &self,
        account: &AccountId,
        change: &LabelChange,
    ) -> ProviderResult<LabelReceipt> {
        self.once(|provider| async move { provider.change_label(account, change).await })
            .await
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
