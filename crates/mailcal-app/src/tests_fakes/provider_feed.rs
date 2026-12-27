//! The [`FakeProvider`]'s mail as a feed, which alone can say what the server withheld.

use engine_core::{
    ids::{MailboxId, ProviderKey},
    sync::{MailboxWindows, SyncScope, SyncState},
};
use engine_provider::{
    Checkpoint, FeedChanges, FeedGuarantee, FeedItem, FeedPass, FeedScope, FeedTuning, MailFeed,
    PassOutcome, RAW_STATE_FEED, SyncKind,
};

use super::FakeProvider;

impl FakeProvider {
    /// Lists the messages `keys` besides its own, and gives no content for them.
    pub(crate) fn withholding(mut self, keys: &[&str]) -> Self {
        let keys = keys.iter().map(|key| ProviderKey::new(*key).unwrap());
        self.withheld = keys.collect();
        self
    }

    pub(super) fn feed(&self, scope: SyncScope) -> Option<Box<dyn MailFeed + '_>> {
        let scope = FeedScope::new(scope, RAW_STATE_FEED);
        let provider = self;
        (!self.withheld.is_empty()).then(|| Box::new(FakeFeed { provider, scope }) as _)
    }
}

struct FakeFeed<'p> {
    provider: &'p FakeProvider,
    scope: FeedScope,
}

impl MailFeed for FakeFeed<'_> {
    fn scopes(&self) -> Vec<FeedScope> {
        vec![self.scope.clone()]
    }

    fn scope_for(&self, _folder: &MailboxId) -> Option<FeedScope> {
        Some(self.scope.clone())
    }

    fn guarantee(&self) -> FeedGuarantee {
        FeedGuarantee::EndsExplicitly
    }

    /// A first sync as an IMAP folder's feed gives it: the messages, a checkpoint behind them, the
    /// withheld ones named, and the end.
    fn pass<'a>(
        &'a self,
        scope: &'a FeedScope,
        _from: Option<&'a Checkpoint>,
        window: MailboxWindows,
        _tuning: FeedTuning,
    ) -> FeedPass<'a> {
        let at = |state: &str| Checkpoint::new(scope.clone(), SyncState::new(state));
        let messages = &self.provider.messages;
        let given = FeedChanges {
            changed: messages.clone(),
            present: messages.iter().map(|m| m.id.key().clone()).collect(),
            ..FeedChanges::default()
        };
        let withheld = FeedChanges {
            withheld: self.provider.withheld.clone(),
            ..FeedChanges::default()
        };
        let end = PassOutcome::Complete {
            to: at("end"),
            window,
            fell_back: false,
        };
        FeedPass::new(Box::pin(futures::stream::iter([
            Ok(FeedItem::Changes(SyncKind::Snapshot, given)),
            Ok(FeedItem::Checkpoint(at("part"))),
            Ok(FeedItem::Changes(SyncKind::Snapshot, withheld)),
            Ok(FeedItem::End(end)),
        ])))
    }
}
