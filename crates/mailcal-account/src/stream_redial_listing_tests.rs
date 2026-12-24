//! What the sync keeps after a listing's connection died partway and the listing was made again:
//! the messages the second attempt lists, and no message only the first one saw.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use engine_api::{CalendarWrites, Engine, IgnoreCommits, StreamTuning};
use engine_core::{
    ids::{AccountId, MailboxId, MessageId, ProviderKey},
    mail::{Mailbox, Message},
    membership::Memberships,
    sync::{MailboxWindows, SyncState, SyncUpdate},
};
use engine_provider::{
    Capabilities, ConnectionInfo, EmailChunk, EmailStream, Provider, ProviderError, ProviderResult,
    ScopeSync,
};

use super::redialling_stream;

/// What the server holds, and the message it loses as the connection of the listing under way
/// dies.
struct Server {
    mail: Mutex<Vec<&'static str>>,
    dies_with: Mutex<Option<&'static str>>,
}

impl Server {
    fn holding(mail: &[&'static str]) -> Arc<Self> {
        Arc::new(Self {
            mail: Mutex::new(mail.to_vec()),
            dies_with: Mutex::new(None),
        })
    }

    /// The next listing dies after its first page, and `lost` is destroyed before the next one.
    fn die_with(&self, lost: &'static str) {
        *self.dies_with.lock().unwrap() = Some(lost);
    }

    /// One listing, a message a page, as Microsoft 365 answers a folder read without a cursor.
    /// A pass from a cursor finds nothing changed: no listing's cursor tells of a message
    /// destroyed before that listing began.
    fn pass(self: Arc<Self>, cursor: Option<&SyncState>) -> EmailStream<'static> {
        let listing = cursor.is_none();
        Box::pin(async_stream::try_stream! {
            if !listing {
                let same = SyncState::new("listed");
                yield EmailChunk::additive(Vec::new(), Vec::new(), None, same);
                return;
            }
            let listed = self.mail.lock().unwrap().clone();
            for id in listed {
                let present = vec![message(id).id.key().clone()];
                yield EmailChunk::reconcile_page(vec![message(id)], present, None);
                let lost = self.dies_with.lock().unwrap().take();
                if let Some(lost) = lost {
                    self.mail.lock().unwrap().retain(|held| *held != lost);
                    Err(ProviderError::retryable("connection reset"))?;
                }
            }
            yield EmailChunk::reconcile_last(Vec::new(), Vec::new(), None, SyncState::new("listed"));
        })
    }
}

fn inbox() -> MailboxId {
    MailboxId::try_from("inbox").unwrap()
}

fn message(id: &str) -> Message {
    Message::new(
        MessageId::try_from(id).unwrap(),
        Memberships::of_one(inbox()),
    )
}

/// A provider of the server's mail: a single connection to it, or the wrapper the sync is handed,
/// which makes a pass again on a new one.
struct Mail {
    server: Arc<Server>,
    redials: bool,
}

#[async_trait]
impl Provider for Mail {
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

impl engine_api::MailboxWrites for Mail {}
impl engine_api::CalendarSync for Mail {}
impl CalendarWrites for Mail {}

async fn sync(engine: &Engine, server: &Arc<Server>, account: &AccountId) -> Vec<ProviderKey> {
    let providers = [Mail {
        server: Arc::clone(server),
        redials: true,
    }];
    let report = engine
        .sync_mail(&providers, account, StreamTuning::default(), &IgnoreCommits)
        .await;
    assert!(report.is_ok(), "{:?}", report.first_error());
    let mut held: Vec<_> = engine
        .messages(account)
        .await
        .unwrap()
        .iter()
        .map(|message| message.id.key().clone())
        .collect();
    held.sort();
    held
}

/// The first attempt lists `destroyed` and dies; the server then loses it, so the second does not
/// list it. No later pass would say that it is gone, so it must not be counted as present.
#[tokio::test]
async fn a_message_destroyed_between_two_attempts_at_a_listing_is_not_kept() {
    let engine = Engine::open_in_memory().unwrap();
    let account = AccountId::try_from("acct").unwrap();
    let server = Server::holding(&["destroyed", "kept-1", "kept-2"]);
    server.die_with("destroyed");

    let first = sync(&engine, &server, &account).await;
    let later = sync(&engine, &server, &account).await;

    let kept = ["kept-1", "kept-2"].map(|id| message(id).id.key().clone());
    assert_eq!(first, kept);
    assert_eq!(later, kept);
}
