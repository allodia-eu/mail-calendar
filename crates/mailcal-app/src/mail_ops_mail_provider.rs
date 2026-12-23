//! The mail-serving provider the reply, forward and draft-resume tests share: it **syncs**
//! a configurable set of stored messages (so a reply, a forward or a resume can resolve one
//! through `find_message_in`) and **records** what it is asked to submit, store as a draft
//! and remove.
//!
//! Its own file, as [`super::fake`] is for the submitting one, so each test module stays
//! under the 500-line limit.

use std::sync::{Arc, Mutex};

use engine_api::{
    AccountId, CalendarWrites, Draft, DraftReceipt, EmailAddress, Engine, MessageIdHeader,
    MessageMetadata, ProviderKey, SubmissionReceipt, TimeZoneId,
};
use engine_core::{
    ids::{MailboxId, MessageId},
    mail::{Keyword, Mailbox, MailboxRole, Message, SystemKeyword},
    membership::Memberships,
    raw::RawMime,
    sync::{JmapDataType, MailboxWindows, SyncScope, SyncState, SyncUpdate},
};
use engine_provider::{
    Capabilities, ConnectionInfo, EmailChunk, EmailStream, Provider, ProviderError, ProviderResult,
    ScopeSync,
};

use super::SilentObserver;
use crate::{Account, App, Intent, SendStatus, Telemetry, TimeZoneInit};

/// A mail provider that both **syncs** a configurable set of original messages (so a
/// reply/forward can resolve the original via `find_message_in`) and **records** the
/// drafts it is asked to submit: so a test can assert the derived recipient/subject/
/// threading and the rich body on the submitted draft.
pub(super) struct ThreadProvider {
    caps: Capabilities,
    mailboxes: Vec<Mailbox>,
    messages: Vec<Message>,
    /// When set, every draft save lands here for the next sync to find, and its answer is lost.
    landed: Option<Mutex<Vec<Message>>>,
    submissions: Arc<Mutex<Vec<Draft>>>,
    /// Serves an error instead of the raw source, so a test can drive the path where a
    /// forward cannot read the files it is meant to carry.
    source_fails: bool,
    /// Every draft stored, with the key each save said it was superseding: the pair, because
    /// whether a save names the copy it replaces is the whole draft contract
    /// (`docs/drafts.md`).
    draft_puts: Arc<Mutex<Vec<DraftSave>>>,
    /// The metadata each save asked for, and which of it the receipt says was kept.
    draft_metadata: Arc<Mutex<Vec<MessageMetadata>>>,
    kept_draft_metadata: fn(&MessageMetadata) -> MessageMetadata,
    /// Every stored draft removed.
    draft_deletes: Arc<Mutex<Vec<ProviderKey>>>,
    /// When set, `submit_email` fails **permanently**: the one send outcome that leaves the
    /// composer's stored draft where it is.
    send_fails: bool,
    /// When set, `submit_email` fails **retryably**, so the engine parks the message in the
    /// outbox: sent from a train, not lost.
    send_queues: bool,
    /// Raw sources served for particular messages, by id, ahead of every built-in one: a draft
    /// another client stored, byte for byte.
    sources: Vec<(String, Vec<u8>)>,
}

/// One recorded draft save: what was stored, and the key it said it was superseding.
pub(super) type DraftSave = (Draft, Option<ProviderKey>);

/// Everything a [`ThreadProvider`] records, for a test that asserts on more than the sends.
pub(super) struct ProviderLogs {
    pub(super) submissions: Arc<Mutex<Vec<Draft>>>,
    pub(super) draft_puts: Arc<Mutex<Vec<DraftSave>>>,
    pub(super) draft_metadata: Arc<Mutex<Vec<MessageMetadata>>>,
    pub(super) draft_deletes: Arc<Mutex<Vec<ProviderKey>>>,
}

impl ThreadProvider {
    pub(super) fn with(messages: Vec<Message>) -> Self {
        let mut inbox = Mailbox::new(MailboxId::try_from("inbox").unwrap(), "Inbox");
        inbox.role = Some(MailboxRole::Inbox);
        let mut drafts = Mailbox::new(MailboxId::try_from("drafts").unwrap(), "Drafts");
        drafts.role = Some(MailboxRole::Drafts);
        Self {
            caps: Capabilities::none()
                .with_mail()
                .with_submission()
                .with_message_source(),
            mailboxes: vec![inbox, drafts],
            messages,
            landed: None,
            submissions: Arc::new(Mutex::new(Vec::new())),
            source_fails: false,
            draft_puts: Arc::new(Mutex::new(Vec::new())),
            draft_metadata: Arc::default(),
            kept_draft_metadata: MessageMetadata::clone,
            draft_deletes: Arc::new(Mutex::new(Vec::new())),
            send_fails: false,
            send_queues: false,
            sources: Vec::new(),
        }
    }

    /// A provider that serves `source` as the raw message `id`.
    pub(super) fn serving(mut self, id: &str, source: &[u8]) -> Self {
        self.sources.push((id.to_owned(), source.to_vec()));
        self
    }

    /// A provider with a Sent folder, for messages filed there.
    pub(super) fn with_sent_folder(mut self) -> Self {
        let mut sent = Mailbox::new(MailboxId::try_from("sent").unwrap(), "Sent");
        sent.role = Some(MailboxRole::Sent);
        self.mailboxes.push(sent);
        self
    }

    /// A provider whose every send fails outright, with nothing queued behind it.
    pub(super) fn failing_send(mut self) -> Self {
        self.send_fails = true;
        self
    }

    /// A provider whose drafts keep no keyword, as IMAP's do where Drafts takes no new flag.
    pub(super) fn keeping_no_draft_keywords(mut self) -> Self {
        self.kept_draft_metadata = |_| MessageMetadata::default();
        self
    }

    /// A provider with no network for sending, so every message goes to the outbox instead.
    pub(super) fn queueing_send(mut self) -> Self {
        self.send_queues = true;
        self
    }

    /// A provider that stores every draft it is asked to and never gets to say so.
    pub(super) fn losing_save_answers(mut self) -> Self {
        self.landed = Some(Mutex::default());
        self
    }

    pub(super) fn logs(&self) -> ProviderLogs {
        ProviderLogs {
            submissions: Arc::clone(&self.submissions),
            draft_puts: Arc::clone(&self.draft_puts),
            draft_metadata: Arc::clone(&self.draft_metadata),
            draft_deletes: Arc::clone(&self.draft_deletes),
        }
    }

    pub(super) fn failing_source(mut self) -> Self {
        self.source_fails = true;
        self
    }

    pub(super) fn submissions(&self) -> Arc<Mutex<Vec<Draft>>> {
        Arc::clone(&self.submissions)
    }
}

#[async_trait::async_trait]
impl Provider for ThreadProvider {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(self.caps)
    }

    fn mailbox_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::JmapType {
            account: account.clone(),
            data_type: JmapDataType::Mailbox,
        }
    }

    fn email_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::JmapType {
            account: account.clone(),
            data_type: JmapDataType::Email,
        }
    }

    async fn sync_mailboxes(
        &self,
        _account: &AccountId,
        cursor: Option<&SyncState>,
    ) -> ProviderResult<ScopeSync<Mailbox>> {
        if cursor.is_some() {
            return Ok(ScopeSync::new(
                SyncUpdate::delta(Vec::new(), Vec::new()),
                SyncState::new("mbox-2"),
            ));
        }
        let present = self.mailboxes.iter().map(|m| m.id.key().clone()).collect();
        Ok(ScopeSync::new(
            SyncUpdate::snapshot(self.mailboxes.clone(), present),
            SyncState::new("mbox-1"),
        ))
    }

    fn stream_email<'a>(
        &'a self,
        _account: &AccountId,
        cursor: Option<&'a SyncState>,
        _window: MailboxWindows,
        _fetch_batch: usize,
        _chunk_size: usize,
    ) -> EmailStream<'a> {
        let chunk = if cursor.is_some() {
            let landed = self.landed.as_ref();
            let landed = landed.map(|landed| std::mem::take(&mut *landed.lock().unwrap()));
            EmailChunk::additive(
                landed.unwrap_or_default(),
                Vec::new(),
                None,
                SyncState::new("email-2"),
            )
        } else {
            let present = self.messages.iter().map(|m| m.id.key().clone()).collect();
            EmailChunk::reconcile_last(
                self.messages.clone(),
                present,
                Some(self.messages.len()),
                SyncState::new("email-1"),
            )
        };
        Box::pin(futures::stream::iter(vec![Ok(chunk)]))
    }

    async fn submit_email(
        &self,
        _account: &AccountId,
        draft: &Draft,
        hand_over: &engine_provider::HandOver<'_>,
    ) -> ProviderResult<SubmissionReceipt> {
        self.submissions.lock().unwrap().push(draft.clone());
        if self.send_fails {
            return Err(ProviderError::permanent("mailbox refused"));
        }
        if self.send_queues {
            return Err(ProviderError::retryable("no route to host"));
        }
        let handed = hand_over.commit().await?;
        Ok(SubmissionReceipt::filed(
            ProviderKey::new("sent-1").unwrap(),
            draft.message_id.clone(),
            &handed,
        ))
    }

    /// Stores a draft, answering with a key that **moves on every save**, which is what the
    /// IMAP and JMAP adapters do: a caller that never passes `replacing` therefore
    /// leaves a second copy here too, rather than passing quietly.
    async fn put_draft(
        &self,
        _account: &AccountId,
        draft: &Draft,
        replacing: Option<&ProviderKey>,
        metadata: &MessageMetadata,
    ) -> ProviderResult<DraftReceipt> {
        let mut puts = self.draft_puts.lock().unwrap();
        puts.push((draft.clone(), replacing.cloned()));
        self.draft_metadata.lock().unwrap().push(metadata.clone());
        let key = ProviderKey::new(format!("draft-{}", puts.len())).unwrap();
        if let Some(landed) = &self.landed {
            let mut message = stored_draft(key.as_str());
            message.envelope.message_id = vec![draft.message_id.clone()];
            landed.lock().unwrap().push(message);
            return Err(ProviderError::needs_confirmation("no answer"));
        }
        Ok(DraftReceipt::stored(key).with_kept((self.kept_draft_metadata)(metadata)))
    }

    async fn delete_draft(&self, _account: &AccountId, draft: &ProviderKey) -> ProviderResult<()> {
        self.draft_deletes.lock().unwrap().push(draft.clone());
        Ok(())
    }

    /// Serves an original carrying both kinds of part: one inline `image/png`
    /// (`Content-ID: <part1.demo@allodia.local>`, base64 `aGVsbG8=` = `hello`), so a
    /// reply/forward can re-derive the inline parts and re-attach them as `cid:` on send,
    /// and one downloadable `invoice.pdf` (base64 `SU5WT0lDRQ==` = `INVOICE`), which is what
    /// a forward has to carry on to its recipient.
    async fn fetch_message_source(
        &self,
        _account: &AccountId,
        message: &Message,
    ) -> ProviderResult<RawMime> {
        if self.source_fails {
            return Err(engine_provider::ProviderError::retryable(
                "message source unavailable",
            ));
        }
        if let Some((_, source)) = self
            .sources
            .iter()
            .find(|(id, _)| id == message.id.as_str())
        {
            return Ok(RawMime::new(source.clone()));
        }
        // A stored draft is a half-written message with a file on it: the shape a resume has
        // to carry back into the composer whole (`docs/drafts.md`).
        if message.is_draft() && message.id.as_str().starts_with("rich") {
            return Ok(RawMime::new(RICH_DRAFT.as_bytes().to_vec()));
        }
        if message.is_draft() {
            return Ok(RawMime::new(
                concat!(
                    "Content-Type: multipart/mixed; boundary=\"d\"\r\n\r\n",
                    "--d\r\nContent-Type: text/plain\r\n\r\n",
                    "Half a sentence\r\n",
                    "--d\r\nContent-Type: application/pdf\r\n",
                    "Content-Disposition: attachment; filename=\"terms.pdf\"\r\n",
                    "Content-Transfer-Encoding: base64\r\n\r\nVEVSTVM=\r\n",
                    "--d--\r\n",
                )
                .as_bytes()
                .to_vec(),
            ));
        }
        Ok(RawMime::new(
            concat!(
                "Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n",
                "--m\r\nContent-Type: multipart/related; boundary=\"b\"\r\n\r\n",
                "--b\r\nContent-Type: text/html\r\n\r\n",
                "<p>Logo:</p><img src=\"cid:part1.demo@allodia.local\">\r\n",
                "--b\r\nContent-Type: image/png\r\n",
                "Content-ID: <part1.demo@allodia.local>\r\n",
                "Content-Transfer-Encoding: base64\r\n",
                "Content-Disposition: inline\r\n\r\naGVsbG8=\r\n",
                "--b--\r\n",
                "--m\r\nContent-Type: application/pdf\r\n",
                "Content-Disposition: attachment; filename=\"invoice.pdf\"\r\n",
                "Content-Transfer-Encoding: base64\r\n\r\nSU5WT0lDRQ==\r\n",
                "--m--\r\n",
            )
            .as_bytes()
            .to_vec(),
        ))
    }
}

impl engine_api::MailboxWrites for ThreadProvider {}
impl engine_api::CalendarSync for ThreadProvider {}
impl CalendarWrites for ThreadProvider {}

/// Builds a one-account app over a [`ThreadProvider`] seeded with `messages`, returning
/// the app and the submission log. The caller dispatches `RefreshMail` to load the
/// originals into the store before replying/forwarding.
pub(super) fn reply_app(
    messages: Vec<Message>,
) -> (Arc<App<ThreadProvider>>, Arc<Mutex<Vec<Draft>>>) {
    app_over(ThreadProvider::with(messages))
}

/// [`reply_app`] over an already-built provider, for a test that configures one (a source
/// that will not serve).
pub(super) fn app_over(
    provider: ThreadProvider,
) -> (Arc<App<ThreadProvider>>, Arc<Mutex<Vec<Draft>>>) {
    let (app, logs) = app_and_logs(provider);
    (app, logs.submissions)
}

/// [`app_over`], handing back every log the provider keeps: what a draft test asserts on is
/// what was stored and removed, not only what was sent.
pub(super) fn app_and_logs(provider: ThreadProvider) -> (Arc<App<ThreadProvider>>, ProviderLogs) {
    let logs = provider.logs();
    let app = App::new(
        Engine::open_in_memory().unwrap(),
        vec![Account {
            id: AccountId::try_from("acct-1").unwrap(),
            providers: vec![provider].into(),
            calendar_provider: None,
            meetings: None,
            contact_providers: Vec::new(),
            identity: EmailAddress::new("me@allodia.local"),
            dialled: true,
            uses_mail: true,
        }],
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: None,
        },
        None,
        std::sync::Arc::new(SilentObserver),
        Telemetry::off(),
    );
    (Arc::new(app), logs)
}

/// Spawns `intent`, drives it under paused virtual time until it reaches `target`, and
/// flushes the post-send `refresh_mail` so the auto-clear sleep parks; the
/// `ThreadProvider` twin of the parent module's `dispatch_until` (which is monomorphized
/// over its own provider).
pub(super) async fn dispatch_until(
    app: &Arc<App<ThreadProvider>>,
    intent: Intent,
    target: SendStatus,
) -> tokio::task::JoinHandle<()> {
    let task = tokio::spawn({
        let app = Arc::clone(app);
        async move {
            app.dispatch(intent).await;
        }
    });
    while app.send_status() != target {
        tokio::task::yield_now().await;
    }
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
    task
}

/// An original message `key` in the inbox, carrying a `Reply-To`, a `From`, a `To`/`Cc`
/// (including the account's own identity and the `Reply-To`, so reply-all dedup/self-removal
/// is exercised), a parent `Message-ID`, and a one-entry `References` chain; enough to
/// exercise reply recipient derivation (`Reply-To` wins over `From`), reply-all `Cc`
/// derivation, and `In-Reply-To`/`References` threading.
pub(super) fn original_message(key: &str) -> Message {
    let mut message = Message::new(
        MessageId::try_from(key).unwrap(),
        Memberships::of_one(MailboxId::try_from("inbox").unwrap()),
    );
    message.envelope.subject = Some("Quarterly report".to_owned());
    message.envelope.from = vec![EmailAddress::new("sender@remote.test")];
    message.envelope.reply_to = vec![EmailAddress::new("reply@remote.test")];
    // To/Cc include the account's own identity (`me@allodia.local`) and the Reply-To
    // address (which a reply-all puts in To), so both must be excluded from the reply-all Cc.
    message.envelope.to = vec![
        EmailAddress::new("me@allodia.local"),
        EmailAddress::new("colleague@remote.test"),
    ];
    message.envelope.cc = vec![
        EmailAddress::new("boss@remote.test"),
        EmailAddress::new("reply@remote.test"),
    ];
    message.envelope.message_id = vec![MessageIdHeader::new("parent@remote").unwrap()];
    message.envelope.references = vec![MessageIdHeader::new("root@remote").unwrap()];
    message
}

/// A stored draft written in this app's composer: formatted words, a script a hostile copy could
/// carry, a reply's quote showing a picture its message carries as a part (base64 `aGVsbG8=`),
/// and a file. Served for every draft whose key starts `rich` ([`rich_stored_draft`]).
const RICH_DRAFT: &str = concat!(
    "Content-Type: multipart/mixed; boundary=\"d\"\r\n\r\n",
    "--d\r\nContent-Type: multipart/related; boundary=\"r\"\r\n\r\n",
    "--r\r\nContent-Type: text/html\r\n\r\n",
    "<p><strong>Half</strong> a sentence</p><script>steal()</script>",
    "<p>On Monday, Bob wrote:</p>",
    "<blockquote style=\"margin:0 0 0 0.8ex;border-left:2px solid #cccccc;padding-left:1ex\">",
    "<img src=\"cid:chart@remote.test\" alt=\"chart\"></blockquote>\r\n",
    "--r\r\nContent-Type: image/png\r\nContent-ID: <chart@remote.test>\r\n",
    "Content-Transfer-Encoding: base64\r\nContent-Disposition: inline\r\n\r\naGVsbG8=\r\n",
    "--r--\r\n",
    "--d\r\nContent-Type: application/pdf\r\n",
    "Content-Disposition: attachment; filename=\"terms.pdf\"\r\n",
    "Content-Transfer-Encoding: base64\r\n\r\nVEVSTVM=\r\n",
    "--d--\r\n",
);

/// A stored reply written in this app ([`RICH_DRAFT`]), answering the conversation
/// [`original_message`] starts.
pub(super) fn rich_stored_draft(key: &str) -> Message {
    let mut message = stored_draft(key);
    message.envelope.in_reply_to = vec![MessageIdHeader::new("parent@remote").unwrap()];
    message.envelope.references = vec![
        MessageIdHeader::new("root@remote").unwrap(),
        MessageIdHeader::new("parent@remote").unwrap(),
    ];
    message
}

/// A stored draft `key` in the Drafts folder: a half-addressed, half-written message with a
/// file on it, carrying the `$draft` keyword every adapter family sets.
///
/// The keyword rather than the folder is what a resume asks about, so this fixture is what
/// tells a resume that refuses ordinary mail from one that lets a composer adopt it.
pub(super) fn stored_draft(key: &str) -> Message {
    let mut message = Message::new(
        MessageId::try_from(key).unwrap(),
        Memberships::of_one(MailboxId::try_from("drafts").unwrap()),
    );
    message
        .keywords
        .insert(Keyword::system(SystemKeyword::Draft));
    message.envelope.subject = Some("Half a subject".to_owned());
    message.envelope.from = vec![EmailAddress::new("me@allodia.local")];
    message.envelope.to = vec![EmailAddress::new("you@remote.test")];
    message.envelope.cc = vec![EmailAddress::new("cc@remote.test")];
    message.envelope.message_id = vec![MessageIdHeader::new("half@allodia.local").unwrap()];
    message.has_attachment = true;
    message
}

/// A staging directory named `name` inside `scratch`, the test's own; nothing is there yet.
pub(super) fn staging_dir(scratch: &tempfile::TempDir, name: &str) -> String {
    scratch.path().join(name).to_string_lossy().into_owned()
}
