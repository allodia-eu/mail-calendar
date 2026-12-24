//! A JMAP account's mail as the engine's [`MailFeed`], read on the provider in use and on one
//! connected again after a dead connection (`crate::redialled`).
//!
//! A listing is made again once, wherever its connection died: it has no checkpoint before its
//! end, so a pass that failed instead would leave the next one to list from the top. The keys it
//! names as present are held back until it is complete, and only those of the attempt that ended
//! are handed on: the sync removes what a listing did not name, so a message only the first
//! attempt saw, destroyed since, would stay for good. The second attempt is asked for a listing
//! even where the pass was asked for a delta the server could not answer: were it answered now,
//! the delta could leave out such a message (RFC 8620 §5.2), and so could every later one.
//!
//! A delta is made again only while it has handed nothing on. After that its failure ends the
//! pass, and the next one goes on from the last checkpoint.

use engine_core::{
    ids::{AccountId, MailboxId, ProviderKey},
    sync::MailboxWindows,
};
use engine_provider::{
    Account, Checkpoint, FeedChanges, FeedGuarantee, FeedItem, FeedPass, FeedScope, FeedTuning,
    MailFeed, PassFailure, PassOutcome, SyncKind, refuse_mismatch,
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
            let mut asked = from;
            'attempt: loop {
                let (generation, provider) = self.provider.get().await?;
                let current = JmapAccount::new(provider, self.account.clone());
                let mut pass = current.pass(scope, asked, window.clone(), tuning);
                let mut listed: Vec<ProviderKey> = Vec::new();
                loop {
                    let mut item = match pass.next().await {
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
                    match &mut item {
                        FeedItem::Changes(SyncKind::Snapshot, changes) => {
                            asked = None;
                            listed.append(&mut changes.present);
                        }
                        FeedItem::Changes(SyncKind::Delta, _) | FeedItem::Checkpoint(_) => {
                            may_redial = false;
                        }
                        FeedItem::End(PassOutcome::Complete { fell_back, .. }) => {
                            *fell_back = from.is_some();
                            let present = std::mem::take(&mut listed);
                            let changes = FeedChanges { present, ..FeedChanges::default() };
                            yield FeedItem::Changes(SyncKind::Snapshot, changes);
                        }
                        FeedItem::End(_) => {}
                    }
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
