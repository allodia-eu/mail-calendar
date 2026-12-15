//! The labels of [`ReconnectingImapProvider`]: the list read once more on a fresh binding after a
//! dead connection, a change made once (the engine's outbox retries it). Offered where the
//! delegate bound last offered them.

use async_trait::async_trait;
use engine_api::{
    AccountId, Label, LabelChange, LabelReceipt, LabelSupport, MailLabels, Provider, ProviderError,
    ProviderResult,
};

use super::ReconnectingImapProvider;

/// `provider`'s labels, or a failure when the binding no longer offers them.
fn labels_of(provider: &dyn Provider) -> ProviderResult<&dyn MailLabels> {
    provider
        .mail_labels()
        .ok_or_else(|| ProviderError::invalid_state("the account no longer offers labels"))
}

#[async_trait]
impl MailLabels for ReconnectingImapProvider {
    /// What the live delegate says, or what an account's keywords allow while none is bound.
    fn label_support(&self, account: &AccountId) -> LabelSupport {
        self.cached
            .lock()
            .expect("imap delegate mutex poisoned")
            .as_ref()
            .and_then(|provider| {
                provider
                    .mail_labels()
                    .map(|labels| labels.label_support(account))
            })
            .unwrap_or_else(LabelSupport::keywords)
    }

    async fn list_labels(&self, account: &AccountId) -> ProviderResult<Vec<Label>> {
        let account = account.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            async move { labels_of(provider.as_ref())?.list_labels(&account).await }
        })
        .await
    }

    async fn change_label(
        &self,
        account: &AccountId,
        change: &LabelChange,
    ) -> ProviderResult<LabelReceipt> {
        self.once(|provider| async move {
            labels_of(provider.as_ref())?
                .change_label(account, change)
                .await
        })
        .await
    }
}

#[cfg(test)]
#[path = "reconnect_labels_tests.rs"]
mod tests;
