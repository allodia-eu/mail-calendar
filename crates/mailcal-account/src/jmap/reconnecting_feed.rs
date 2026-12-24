//! A JMAP account's mail as the engine's [`MailFeed`], read on the provider in use and on one
//! connected again after a dead connection (`crate::redialled`).
//!
//! A pass is made again only while it has handed nothing on. Made again after that, a listing
//! would name as present the messages either attempt saw, and the sync would keep one destroyed
//! between them for good; a delta would hand on again what the sync has stored a checkpoint past.
//! So a later failure ends the pass, and the next one goes on from the last checkpoint.

use engine_core::{
    ids::{AccountId, MailboxId},
    sync::MailboxWindows,
};
use engine_provider::{
    Account, Checkpoint, FeedGuarantee, FeedItem, FeedPass, FeedScope, FeedTuning, MailFeed,
    PassFailure, refuse_mismatch,
};
use provider_jmap::{JmapAccount, JmapProvider};

use crate::{redialled::Redialled, shared_client::should_reconnect};

/// The feed of a JMAP account whose provider is connected again after a dead connection.
#[derive(Debug)]
pub(super) struct ReconnectingJmapFeed<'p> {
    provider: &'p Redialled<JmapProvider>,
    account: AccountId,
    /// The engine's account over the provider connected when the feed was made, for what a feed
    /// answers without a request.
    offered: JmapAccount,
}

impl<'p> ReconnectingJmapFeed<'p> {
    /// The feed of `account`'s mail, where the provider connected last has mail.
    pub(super) fn of(provider: &'p Redialled<JmapProvider>, account: &AccountId) -> Option<Self> {
        let offered = JmapAccount::new(provider.last(), account.clone());
        offered.mail_feed().is_some().then(|| Self {
            provider,
            account: account.clone(),
            offered: offered.clone(),
        })
    }
}

impl MailFeed for ReconnectingJmapFeed<'_> {
    fn scopes(&self) -> Vec<FeedScope> {
        self.offered.scopes()
    }

    fn scope_for(&self, folder: &MailboxId) -> Option<FeedScope> {
        self.offered.scope_for(folder)
    }

    fn guarantee(&self) -> FeedGuarantee {
        self.offered.guarantee()
    }

    fn pass<'a>(
        &'a self,
        scope: &'a FeedScope,
        from: Option<&'a Checkpoint>,
        window: MailboxWindows,
        tuning: FeedTuning,
    ) -> FeedPass<'a> {
        if let Some(refused) = refuse_mismatch(self, scope, from) {
            return refused;
        }
        FeedPass::new(Box::pin(async_stream::try_stream! {
            let mut may_redial = true;
            'attempt: loop {
                let (generation, provider) = self.provider.get().await?;
                let current = JmapAccount::new(provider, self.account.clone());
                let mut pass = current.pass(scope, from, window.clone(), tuning);
                loop {
                    let item = match pass.next().await {
                        Ok(item) => item,
                        Err(failure) => {
                            if is_dead(&failure) {
                                self.provider.drop_dead(generation);
                                if std::mem::take(&mut may_redial) {
                                    continue 'attempt;
                                }
                            }
                            Err(failure)?
                        }
                    };
                    may_redial = false;
                    let ended = matches!(item, FeedItem::End(_));
                    yield item;
                    if ended {
                        return;
                    }
                }
            }
        }))
    }
}

/// Whether a pass failed as a dead connection does.
fn is_dead(failure: &PassFailure) -> bool {
    matches!(failure, PassFailure::Failed(error) if should_reconnect(error))
}

#[cfg(test)]
#[path = "reconnecting_feed_tests.rs"]
mod tests;
