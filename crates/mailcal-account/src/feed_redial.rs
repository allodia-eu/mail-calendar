//! The one way a reconnecting mail wrapper reads its provider's [`MailFeed`], on the provider in
//! use and on one connected again after a dead connection. A pass is made again once.
//!
//! The keys a listing names as present are held back until it is complete, and only those of the
//! attempt that ended are handed on: the sync removes what a listing did not name, so a message
//! only the first attempt saw, destroyed since, would stay for good. A listing cut off is asked
//! for as a listing again, even where the pass was asked for a delta the server could not answer:
//! were it answered now, the delta could leave out such a message (RFC 8620 §5.2), and so could
//! every later one.
//!
//! What was handed on before the connection died decides the rest
//! ([`Connections::RESUMES`]):
//!
//! - An IMAP pass that checkpoints is a backfill. The second attempt goes on from its last
//!   checkpoint, and from where the pass began if there was none.
//! - A JMAP delta that handed something on is not made again: its failure ends the pass, and the
//!   next one goes on from the last checkpoint.
//!
//! The total handed on is the largest any attempt gave, since an attempt that goes on from a
//! checkpoint counts only the messages it has left, and the sync counts the whole pass.

use std::{future::Future, sync::Arc};

use engine_core::{
    ids::{AccountId, MailboxId, ProviderKey},
    sync::MailboxWindows,
};
use engine_provider::{
    Checkpoint, FeedChanges, FeedGuarantee, FeedItem, FeedPass, FeedScope, FeedTuning, MailFeed,
    PassFailure, PassOutcome, Provider, ProviderError, ProviderResult, SyncKind, refuse_mismatch,
};

use crate::shared_client::should_reconnect;

/// Where a feed gets its provider, connected again once the last was dropped.
pub(crate) trait Connections: Send + Sync {
    type Provider: Provider + ?Sized;
    /// Which connected provider a failure was met on.
    type Generation: Copy + Send;

    /// Whether a pass that handed something on is made again, from its last checkpoint.
    ///
    /// Only where every checkpoint before the end is a backfill's, whose rest ends as a listing
    /// that proves nothing. The end of a delta gone on with would prove what changed since that
    /// checkpoint, and not since the one the pass was asked from.
    const RESUMES: bool;

    fn connected(
        &self,
    ) -> impl Future<Output = ProviderResult<(Self::Generation, Arc<Self::Provider>)>> + Send;

    fn drop_dead(&self, generation: Self::Generation);
}

/// The feed of a provider that is connected again after a dead connection.
struct RedialledFeed<'p, C: Connections> {
    connections: &'p C,
    account: AccountId,
    /// The provider connected when the feed was made, for what a feed answers without a request.
    offered: Arc<C::Provider>,
}

/// The feed of `account`'s mail over `connections`, where `last`, the provider connected last,
/// offers one.
pub(crate) fn redialled_feed<'p, C: Connections>(
    connections: &'p C,
    last: Arc<C::Provider>,
    account: &AccountId,
) -> Option<Box<dyn MailFeed + 'p>> {
    last.mail_feed(account)?;
    Some(Box::new(RedialledFeed {
        connections,
        account: account.clone(),
        offered: last,
    }))
}

impl<C: Connections> RedialledFeed<'_, C> {
    fn offered(&self) -> Box<dyn MailFeed + '_> {
        let feed = self.offered.mail_feed(&self.account);
        feed.expect("the provider offered a feed when this one was made")
    }
}

impl<C: Connections> MailFeed for RedialledFeed<'_, C> {
    fn scopes(&self) -> Vec<FeedScope> {
        self.offered().scopes()
    }

    fn scope_for(&self, folder: &MailboxId) -> Option<FeedScope> {
        self.offered().scope_for(folder)
    }

    fn guarantee(&self) -> FeedGuarantee {
        self.offered().guarantee()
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
            let mut next = from.cloned();
            let mut total: Option<usize> = None;
            'attempt: loop {
                let (generation, provider) = self.connections.connected().await?;
                let feed = provider.mail_feed(&self.account).ok_or_else(|| {
                    ProviderError::invalid_state("the account no longer offers its mail as a feed")
                })?;
                let asked = next.clone();
                let mut pass = feed.pass(scope, asked.as_ref(), window.clone(), tuning);
                let mut listed: Vec<ProviderKey> = Vec::new();
                loop {
                    let mut item = match pass.next().await {
                        Ok(item) => item,
                        Err(failure) => {
                            if is_dead(&failure) {
                                self.connections.drop_dead(generation);
                                if std::mem::take(&mut may_redial) {
                                    continue 'attempt;
                                }
                            }
                            Err(failure)?
                        }
                    };
                    match &mut item {
                        FeedItem::Changes(kind, changes) => {
                            total = total.max(changes.total);
                            changes.total = total;
                            if *kind == SyncKind::Snapshot {
                                next = None;
                                listed.append(&mut changes.present);
                            } else {
                                may_redial &= C::RESUMES;
                            }
                        }
                        FeedItem::Checkpoint(at) => {
                            next = Some(at.clone());
                            may_redial &= C::RESUMES;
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
