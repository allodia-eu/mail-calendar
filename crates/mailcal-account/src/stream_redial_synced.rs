//! A scripted mail server synced through [`redialling_stream`] by the real engine, for the tests
//! of what the store holds once a pass was cut off and made again.

use std::{collections::BTreeSet, sync::Arc};

use async_trait::async_trait;
use engine_api::{CalendarWrites, Engine, IgnoreCommits, StreamTuning};
use engine_core::{
    ids::{AccountId, MailboxId, MessageId},
    mail::{Mailbox, Message},
    membership::Memberships,
    sync::{MailboxWindows, SyncState, SyncUpdate},
};
use engine_provider::{
    Capabilities, ConnectionInfo, EmailStream, Provider, ProviderResult, ScopeSync,
};

use super::redialling_stream;

/// A server that answers a pass over one connection.
pub(super) trait Serves: Send + Sync + 'static {
    fn pass(self: Arc<Self>, cursor: Option<&SyncState>) -> EmailStream<'static>;
}

/// A provider of the server's mail: a single connection to it, or the wrapper the sync is handed,
/// which makes a pass again on a new one.
struct Mail<S> {
    server: Arc<S>,
    redials: bool,
}

#[async_trait]
impl<S: Serves> Provider for Mail<S> {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(Capabilities::none().with_mail())
    }

    async fn sync_mailboxes(
        &self,
        _account: &AccountId,
        _cursor: Option<&SyncState>,
    ) -> ProviderResult<ScopeSync<Mailbox>> {
        let inbox = Mailbox::new(inbox(), "Inbox");
        let present = BTreeSet::from([inbox.id.key().clone()]);
        Ok(ScopeSync::new(
            SyncUpdate::snapshot(vec![inbox], present),
            SyncState::new("folders"),
        ))
    }

    fn stream_email<'a>(
        &'a self,
        account: &'a AccountId,
        cursor: Option<&'a SyncState>,
        window: MailboxWindows,
        fetch_batch: usize,
        chunk_size: usize,
    ) -> EmailStream<'a> {
        if !self.redials {
            return Arc::clone(&self.server).pass(cursor);
        }
        let connection = || async {
            let server = Arc::clone(&self.server);
            let redials = false;
            Ok(((), Arc::new(Self { server, redials })))
        };
        redialling_stream(
            connection,
            |()| {},
            account,
            cursor,
            window,
            fetch_batch,
            chunk_size,
        )
    }
}

impl<S: Serves> engine_api::MailboxWrites for Mail<S> {}
impl<S: Serves> engine_api::CalendarSync for Mail<S> {}
impl<S: Serves> CalendarWrites for Mail<S> {}

fn inbox() -> MailboxId {
    MailboxId::try_from("inbox").unwrap()
}

fn account() -> AccountId {
    AccountId::try_from("acct").unwrap()
}

pub(super) fn message(id: &str) -> Message {
    Message::new(
        MessageId::try_from(id).unwrap(),
        Memberships::of_one(inbox()),
    )
}

/// One pass over the server's mail, and whether it ended.
pub(super) async fn sync<S: Serves>(engine: &Engine, server: &Arc<S>) -> bool {
    let providers = [Mail {
        server: Arc::clone(server),
        redials: true,
    }];
    let tuning = StreamTuning::default();
    let report = engine
        .sync_mail(&providers, &account(), tuning, &IgnoreCommits)
        .await;
    report.is_ok()
}

/// The messages stored.
pub(super) async fn held(engine: &Engine) -> Vec<String> {
    let messages = engine.messages(&account()).await.unwrap();
    let mut held: Vec<_> = messages
        .iter()
        .map(|message| message.id.as_str().to_owned())
        .collect();
    held.sort();
    held
}
