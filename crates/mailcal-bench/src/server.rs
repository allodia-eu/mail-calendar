//! The mail server behind the app: a [`Provider`] that answers from memory and counts what it is
//! asked.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use engine_api::{
    AccountId, Capabilities, Mailbox, Message, Provider, ProviderError, ProviderKey,
    ProviderResult, RawMime,
};
use engine_core::sync::{MailboxWindows, SyncState, SyncUpdate};
use engine_provider::{
    CalendarSync, CalendarWrites, ConnectionInfo, EmailChunk, EmailStream, MailboxWrites, ScopeSync,
};

/// Messages in one chunk of a first sync: one store transaction each.
const FIRST_SYNC_CHUNK: usize = 2_000;

/// What the next sync that has a cursor brings.
#[derive(Debug, Default)]
struct Pending {
    messages: Vec<Message>,
    gone: Vec<ProviderKey>,
}

/// One account on the server, with one scope for all its mail, as JMAP and Gmail have.
#[derive(Debug, Clone, Default)]
pub(crate) struct Server {
    folders: Arc<Vec<Mailbox>>,
    /// The whole mailbox, for a first sync; empty on a server that only ever brings changes.
    everything: Arc<Vec<Message>>,
    pending: Arc<Mutex<Pending>>,
    calls: Arc<AtomicUsize>,
}

impl Server {
    /// A server holding `everything`, which it hands to a first sync.
    pub(crate) fn holding(folders: Vec<Mailbox>, everything: Arc<Vec<Message>>) -> Self {
        Self {
            folders: Arc::new(folders),
            everything,
            ..Self::default()
        }
    }

    /// The next sync brings `messages` and reports `gone` as deleted.
    pub(crate) fn bring(&self, messages: Vec<Message>, gone: Vec<ProviderKey>) {
        *self.pending.lock().expect("pending mail") = Pending { messages, gone };
    }

    /// How many requests it has answered.
    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn asked(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
    }
}

/// The delivered bytes of `message`. The store names a source by its content, so the few texts
/// there are here take a few files, however many messages share them.
fn source(message: &Message) -> RawMime {
    let text = "A message of a few lines, long enough to be worth searching.\r\n".repeat(6);
    let head = "From: sender@test.local\r\nTo: owner@test.local\r\nMIME-Version: 1.0\r\n";
    // The app reads from the source whether a message has an attachment.
    let whole = if message.has_attachment {
        format!(
            "{head}Content-Type: multipart/mixed; boundary=\"part\"\r\n\r\n--part\r\n\
             Content-Type: text/plain\r\n\r\n{text}\r\n--part\r\n\
             Content-Type: application/pdf\r\n\
             Content-Disposition: attachment; filename=\"file.pdf\"\r\n\r\n%PDF\r\n--part--\r\n"
        )
    } else {
        format!("{head}Content-Type: text/plain\r\n\r\n{text}")
    };
    RawMime::new(whole.into_bytes())
}

impl CalendarSync for Server {}
impl CalendarWrites for Server {}
impl MailboxWrites for Server {}

#[async_trait::async_trait]
impl Provider for Server {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(
            Capabilities::none()
                .with_mail()
                .with_mail_writes()
                .with_message_source(),
        )
        .with_concurrent_fetches(4)
    }

    async fn sync_mailboxes(
        &self,
        _account: &AccountId,
        cursor: Option<&SyncState>,
    ) -> ProviderResult<ScopeSync<Mailbox>> {
        self.asked();
        let update = if cursor.is_some() {
            SyncUpdate::delta(Vec::new(), Vec::new())
        } else {
            let present = self.folders.iter().map(|f| f.id.key().clone()).collect();
            SyncUpdate::snapshot(self.folders.to_vec(), present)
        };
        Ok(ScopeSync::new(update, SyncState::new("folders")))
    }

    fn stream_email<'a>(
        &'a self,
        _account: &'a AccountId,
        cursor: Option<&'a SyncState>,
        _window: MailboxWindows,
        _fetch_batch: usize,
        _chunk_size: usize,
    ) -> EmailStream<'a> {
        self.asked();
        if cursor.is_some() {
            let Pending { messages, gone } =
                std::mem::take(&mut *self.pending.lock().expect("pending mail"));
            let total = messages.len();
            let chunk =
                EmailChunk::additive(messages, gone, Some(total), SyncState::new("changes"));
            return Box::pin(futures::stream::iter([Ok(chunk)]));
        }
        if self.everything.is_empty() {
            // Answering with an empty mailbox would delete the seeded one.
            return Box::pin(futures::stream::iter([Err(ProviderError::invalid_state(
                "a seeded mailbox was asked for from the start",
            ))]));
        }
        let total = self.everything.len();
        let last = total.div_ceil(FIRST_SYNC_CHUNK) - 1;
        let chunks =
            self.everything
                .chunks(FIRST_SYNC_CHUNK)
                .enumerate()
                .map(move |(index, page)| {
                    let present = page.iter().map(|m| m.id.key().clone()).collect();
                    Ok(if index == last {
                        let done = SyncState::new("seeded");
                        EmailChunk::reconcile_last(page.to_vec(), present, Some(total), done)
                    } else {
                        EmailChunk::reconcile_page(page.to_vec(), present, Some(total))
                    })
                });
        Box::pin(futures::stream::iter(chunks))
    }

    async fn fetch_message_source(
        &self,
        _account: &AccountId,
        message: &Message,
    ) -> ProviderResult<RawMime> {
        self.asked();
        Ok(source(message))
    }
}
