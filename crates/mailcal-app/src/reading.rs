//! The reading-view read (`App::open_message_in`): fetch one message's body, sanitise its
//! HTML, and publish a [`ReadingSnapshot`] for the host. A second `impl App` block (like
//! `calendar_ops`) so `lib.rs` stays small.

use std::time::{Duration, Instant};

use engine_api::{
    AccountId, AttachmentPartId, EmailAddress, Message, MessageAttachment, Provider, SystemKeyword,
};
use mailcal_viewmodel::{
    AttachmentRow, Avatar, MailPerson, ReadingSnapshot,
    avatar::{self},
    importance_banner,
};

use crate::{App, ReaderId, reading_trace::OpenTrace, reference::MessageRef};

/// How long a cold reading-open waits for the opened message's account to finish dialing its
/// mail provider before giving up, polled in small steps. A cold open (e.g. tapped from a
/// notification) can beat the async connect that follows boot; sized to cover that connect
/// (observed a few seconds over several accounts) without hanging on a genuine load failure.
const OPEN_DIAL_WAIT: Duration = Duration::from_secs(8);
const OPEN_DIAL_POLL: Duration = Duration::from_millis(400);

/// How long work may run before anything says it is being waited for: the reading view's loading
/// indicator, and the look of a control held while other work runs (`docs/waiting.md` rule 8).
///
/// Work that ends sooner reads as instant, and a waiting look raised and removed within it reads
/// as flicker: a cached body resolves in a few milliseconds, and a rule's switch is written in
/// tens of them. Long enough that anything shorter reads as instant, short enough that a real
/// wait is never silent.
pub const QUICK_WORK: Duration = Duration::from_millis(500);

/// How long an open may run before the reading view is told it is still waiting. Under this, the
/// open publishes once (the body) and no loading indicator is ever shown.
const READING_PENDING_AFTER: Duration = QUICK_WORK;

impl<P: Provider> App<P> {
    /// The body for `message`: one fetch, plus the bounded retry a cold open needs.
    ///
    /// Split out of [`Self::open_message_in`] so the *whole* wait sits under one timeout. A first
    /// fetch that fails fast and then retries for the account to dial is still a user waiting on
    /// a blank pane; timing only the first attempt would leave that wait unannounced for as
    /// long as [`OPEN_DIAL_WAIT`].
    async fn resolve_reading(
        &self,
        message: &MessageRef,
        trace: &mut OpenTrace,
    ) -> ReadingSnapshot {
        // Boxed, both here and in the retry below: the fetch carries the whole snapshot, and held
        // inline twice it lifts every future that opens a message, which is every `dispatch`,
        // past the size clippy allows.
        let mut snapshot = Box::pin(self.fetch_reading_traced(message.clone(), None, trace)).await;
        // A cold open (e.g. tapped from a notification) can beat the account's mail provider,
        // which dials asynchronously a moment after boot: the body fetch then fails for lack of a
        // provider, not because the message is unavailable. Keep waiting and retry while the
        // account has no connected mail provider yet; bounded, so a genuinely unavailable
        // message (or a still-offline account) still surfaces its error, never hangs.
        let mut waited = Duration::ZERO;
        while snapshot.load_error
            && waited < OPEN_DIAL_WAIT
            && !self.account_has_mail_provider(&message.account).await
        {
            trace.total("still waiting for the account's mail provider to connect");
            tokio::time::sleep(OPEN_DIAL_POLL).await;
            waited += OPEN_DIAL_POLL;
            trace.lap = Instant::now();
            snapshot = Box::pin(self.fetch_reading_traced(message.clone(), None, trace)).await;
        }
        snapshot
    }

    /// Fetches the body of `message` (its account + provider key bound together),
    /// sanitises its HTML, stores the reading snapshot, and signals [`Surface::Reading`].
    ///
    /// The raw RFC 5322 source is fetched from the provider on the first open and served
    /// from the store's blob cache afterwards ([`engine_api::Engine::message_body`]). The
    /// provider's `fetch_message_source` selects the message's own mailbox by key, so the
    /// first mail provider serves any folder (the routing mark-read/reply already rely on).
    /// The host always gets a snapshot for the key it opened; a failed fetch is flagged via
    /// [`ReadingSnapshot::load_error`] so it is distinguishable from a body-less message.
    ///
    /// Every rule here belongs to the open rather than to the pane, which is why a detached
    /// reading window (`docs/reading-window.md`) is a `reader` and not a second code path: it
    /// gets the retry, the pending threshold and the mark-read by coming through here. Only the
    /// slot the body lands in differs, so several windows hold several messages at once.
    pub(crate) async fn open_message_in(&self, reader: ReaderId, message: MessageRef) {
        // One trace across the retries: a reading-open that never comes back is the same open to
        // the user however many attempts it took, and separate ids would hide that.
        let mut trace = OpenTrace::new();
        // Read under a filter, it stays listed until the filter goes (`docs/list-view.md`).
        self.keep_listed(&message);
        // A result opened is a search the person meant (`docs/search.md`, rule 11).
        if let Some(query) = self.search_state().query {
            self.remember_search(&query);
        }
        // Claim the slot before the first `await`: a publish only lands in an open one, so this is
        // what lets a close taken mid-open drop the body that arrives after it.
        self.reading.open(reader.clone());
        let snapshot = {
            // The body, and (only if it takes long enough to be worth saying so) a snapshot
            // that announces the wait first. Pinned and re-awaited rather than raced against a
            // spawned timer: it is the same future either way, so the announcement cannot
            // outlive the open that earned it or land after a newer one has published.
            let mut resolve = core::pin::pin!(self.resolve_reading(&message, &mut trace));
            // `as_mut` reborrows, so the timeout does not consume the future: on expiry the
            // work carries on from where it got to rather than starting again.
            if let Ok(snapshot) =
                tokio::time::timeout(READING_PENDING_AFTER, resolve.as_mut()).await
            {
                snapshot
            } else {
                self.reading.publish(
                    &reader,
                    ReadingSnapshot {
                        key: message.key.as_str().to_owned(),
                        pending: true,
                        ..ReadingSnapshot::default()
                    },
                );
                resolve.await
            }
        };
        // Mark the message as read on the server once the body has loaded successfully.
        // Skip when the body was unavailable (load_error): the user never saw the content;
        // or when it is already marked Seen. Publish the snapshot first so the reading view
        // opens immediately; the mark-read settles in the background.
        let load_failed = snapshot.load_error;
        self.reading.publish(&reader, snapshot);
        // The wait ends here, and only here; everything above it is what the user waits on.
        trace.total(if load_failed {
            "published a load error"
        } else {
            "published the message"
        });
        if !load_failed {
            let is_read = self
                .find_message_in(&message)
                .await
                .is_some_and(|m| m.has_system_keyword(SystemKeyword::Seen));
            if !is_read {
                let _ = self.mark_read(message, true).await;
            }
        }
    }

    /// Forgets a closed reading window's body.
    ///
    /// A body is the largest thing the core holds per viewer: sanitised HTML with every inline
    /// image resolved into it. Nothing signals, because the reader that would have pulled has
    /// gone; the pane's slot is a different variant of [`ReaderId`] and cannot be reached from
    /// here, so no host string can empty the pane.
    pub fn close_reader(&self, reader: &ReaderId) {
        self.reading.close(reader);
    }

    /// Whether `account` currently has at least one connected mail provider. A freshly booted
    /// account dials asynchronously and stays a provider-less placeholder until then, so this
    /// lets a cold reading-open tell "still connecting" apart from a genuine load failure.
    async fn account_has_mail_provider(&self, account: &AccountId) -> bool {
        self.account_handle(account)
            .await
            .is_some_and(|acct| !acct.providers.is_empty())
    }

    /// Resolves and fetches the body for `message` **within its account**. Returns a
    /// `load_error` snapshot when the body could not be fetched: the message isn't in that
    /// account's synced set, the account has no mail provider, or a provider/network error
    /// (which also covers a provider that can't fetch sources, e.g. one without
    /// `message_source` support): as distinct from a body-less message.
    ///
    /// **This is the non-mutating read path.** [`App::open_message_in`] is only the wrapper that
    /// stores the snapshot, signals the surface, and marks the message read on the server; the
    /// agent adapter's `query_message` calls *this* instead, so an assistant reading a message
    /// does not silently mark it read in the user's mailbox. Do not copy `open_message_in`'s body.
    /// The reading header's avatar, for the same sender the header names.
    ///
    /// The photo comes from the map the list already filled, so opening a message shows the
    /// face the row showed rather than falling back to the monogram.
    pub(crate) fn sender_avatar(&self, address: Option<&EmailAddress>) -> Avatar {
        address.map_or_else(Avatar::default, |address| {
            avatar::resolve(
                address.name.as_deref().unwrap_or_default(),
                &address.email,
                self.resolved_photo(&address.email),
            )
        })
    }

    pub(crate) async fn fetch_reading(&self, message: MessageRef) -> ReadingSnapshot {
        self.fetch_reading_traced(message, None, &mut OpenTrace::new())
            .await
    }

    /// [`fetch_reading`](Self::fetch_reading) for a caller that has already resolved the message,
    /// so it is not looked up again: a composer quoting it, which opens while the user waits.
    pub(crate) async fn fetch_reading_of(
        &self,
        message: MessageRef,
        original: Message,
    ) -> ReadingSnapshot {
        self.fetch_reading_traced(message, Some(Box::new(original)), &mut OpenTrace::new())
            .await
    }

    /// [`fetch_reading`](Self::fetch_reading), timing each `await` into `trace`. Separate so
    /// [`open_message_in`](Self::open_message_in) can keep one trace across its retries.
    async fn fetch_reading_traced(
        &self,
        message: MessageRef,
        // Boxed: a `Message` held by value here sits in every reading future, and lifts them
        // past the size clippy allows.
        known: Option<Box<Message>>,
        trace: &mut OpenTrace,
    ) -> ReadingSnapshot {
        let key = message.key.as_str().to_owned();
        let load_error = |key: String| ReadingSnapshot {
            key,
            load_error: true,
            ..Default::default()
        };
        let original = if let Some(original) = known {
            *original
        } else if let Some(original) = self.find_message_in(&message).await {
            original
        } else {
            trace.step("gave up: the message is not in that account's synced set");
            return load_error(key);
        };
        trace.step("located the message");
        // Clone the account handle, then fetch with the read guard released: the source
        // fetch is a network round-trip on the first open and must not hold the lock.
        let body = {
            let Some(acct) = self.account_handle(&message.account).await else {
                trace.step("gave up: no such account");
                return load_error(key);
            };
            let Some(provider) = acct.providers.first() else {
                trace.step("gave up: the account has no connected mail provider");
                return load_error(key);
            };
            trace.step("took the account handle");
            self.engine
                .message_body(provider, &message.account, &original)
                .await
        };
        let Ok(body) = body else {
            trace.step("gave up: the body could not be fetched");
            return load_error(key);
        };
        // The one step that can be a network round-trip, and the first suspect whenever an open
        // does not come back. Its size is here because a very large body explains a slow open that
        // nothing else would.
        trace.step(&format!(
            "read the body ({} html / {} plain bytes)",
            body.html().map_or(0, str::len),
            body.plain().map_or(0, str::len)
        ));
        // `html` is the engine's raw (unsanitised) HTML; sanitise before it leaves the core
        // (`engine_html::sanitize`), flagging remote images so the host can gate them; `plain` is
        // the text view. When the body references inline `cid:` images, resolve them to
        // self-contained `data:` URIs so they render under the existing CSP; inline images
        // are part of the message (local), not remote content, so this is not gated.
        let (html, has_remote_images) = match body.html() {
            Some(raw) => {
                let sanitized = engine_html::sanitize(raw);
                let has_remote_images = sanitized.has_remote_images();
                let html = if sanitized.has_cid_references() {
                    self.resolve_inline_images(&message, &original, sanitized.into_html())
                        .await
                } else {
                    sanitized.into_html()
                };
                (Some(html), has_remote_images)
            }
            None => (None, false),
        };
        // Sanitise *and* any inline-image resolution: the latter reuses the raw blob the body
        // fetch just cached, but it is still an await, so it is named rather than hidden here.
        trace.step("prepared the html");
        let attachments = self.message_attachments(&message, &original).await;
        trace.step("read the attachments");
        // The invitation card, when this message carries an iTIP object that warrants one. Reads
        // the same cached raw source the body fetch just populated, so it costs no extra
        // round-trip; `None` for ordinary mail and for anything the RSVP gate rejects.
        let invitation = self.invitation_card(&message, &original).await;
        trace.step("built the invitation card");
        let default_reply = self.default_reply(&message, &original).await;
        let labels = self.message_labels(&message.account, &original).await;
        ReadingSnapshot {
            key,
            // This snapshot IS the answer, so it never announces a wait; `pending` is only ever
            // set by the separate one `open_message_in` publishes while still working.
            pending: false,
            subject: original.envelope.subject.clone().unwrap_or_default(),
            // The sender line, shown in the reading header as the full `Name <email>` (the list
            // row shows just the name). `from` is a list, but a message has one author, take the
            // first, matching the sender the list row summarises.
            from: original
                .envelope
                .from
                .first()
                .map_or_else(String::new, format_address),
            // The header draws the avatar beside the sender, so it names the same person the
            // list row did, and must therefore draw the *same* face. Built without the photo
            // and it replaces the row's when the snapshot lands: the list shows a photograph
            // and opening the message shows a monogram.
            avatar: self.sender_avatar(original.envelope.from.first()),
            // The recipient headers, for the reading view. `bcc` is only ever populated on the
            // sender's own Sent/Drafts copy (whose stored message carries a Bcc header), so
            // the sender sees whom they Bcc'd, while a received message shows none.
            to: format_addresses(&original.envelope.to),
            cc: format_addresses(&original.envelope.cc),
            bcc: format_addresses(&original.envelope.bcc),
            sender: original.envelope.from.first().map_or_default(person),
            to_people: original.envelope.to.iter().map(person).collect(),
            cc_people: original.envelope.cc.iter().map(person).collect(),
            sent_by: sent_by(&original),
            bcc_people: original.envelope.bcc.iter().map(person).collect(),
            default_reply,
            html,
            plain: body.plain().map(str::to_owned),
            has_remote_images,
            load_error: false,
            attachments,
            invitation,
            importance_banner: importance_banner(original.envelope.importance),
            labels,
        }
    }

    /// Resolves the inline `cid:` image references in `sanitized` to self-contained `data:`
    /// URIs, fetching the message's inline parts from its account's provider
    /// ([`engine_api::Engine::message_inline_parts`], which reuses the raw blob the body
    /// fetch already cached). **Best-effort**: any failure: no account/provider, or a
    /// fetch/store error, returns the sanitised HTML unchanged, leaving the references
    /// unresolved rather than failing the open. Called only when the body actually references
    /// `cid:`, so a message with no inline images never reaches the parts fetch.
    async fn resolve_inline_images(
        &self,
        message: &MessageRef,
        original: &Message,
        sanitized: String,
    ) -> String {
        let Some(acct) = self.account_handle(&message.account).await else {
            return sanitized;
        };
        let Some(provider) = acct.providers.first() else {
            return sanitized;
        };
        match self
            .engine
            .message_inline_parts(provider, &message.account, original)
            .await
        {
            Ok(parts) => engine_html::inline_cid_images(&sanitized, &parts),
            Err(_) => sanitized,
        }
    }

    /// Lists downloadable attachments for the open message. Best-effort: a provider/cache
    /// error leaves the attachment strip empty while still showing the message body.
    async fn message_attachments(
        &self,
        message: &MessageRef,
        original: &Message,
    ) -> Vec<AttachmentRow> {
        let Some(acct) = self.account_handle(&message.account).await else {
            return Vec::new();
        };
        let Some(provider) = acct.providers.first() else {
            return Vec::new();
        };
        self.engine
            .message_attachments(provider, &message.account, original)
            .await
            .map_or_default(|attachments| attachments.iter().map(attachment_row).collect())
    }

    /// Writes the raw RFC 5322 source of `message` to `destination_path`: the `.eml` export
    /// (`docs/reading-actions.md`).
    ///
    /// The bytes are the engine's, unaltered, and that is the whole point. Building a file out
    /// of this view's sanitised HTML and its decoded attachments would produce a plausible
    /// message that is not the one that arrived: the headers would be ours, the parts reordered,
    /// the transfer encodings changed, and any signature over the original would no longer
    /// verify. So the only decisions here are the host's: where the file goes, and (through
    /// [`crate::export_file_name`]) what it is called.
    ///
    /// # Errors
    ///
    /// Returns a plain error string for malformed references, missing accounts/providers,
    /// provider/cache failures, or filesystem write failures.
    pub async fn save_message_source(
        &self,
        message: MessageRef,
        destination_path: &str,
    ) -> Result<(), String> {
        let Some(original) = self.find_message_in(&message).await else {
            return Err("message is not available".to_owned());
        };
        let Some(acct) = self.account_handle(&message.account).await else {
            return Err("account is not connected".to_owned());
        };
        let Some(provider) = acct.providers.first() else {
            return Err("mail provider is not connected".to_owned());
        };
        let source = self
            .engine
            .message_source(provider, &message.account, &original)
            .await
            .map_err(|err| err.to_string())?;
        std::fs::write(destination_path, source.as_bytes()).map_err(|err| err.to_string())
    }

    /// Saves one message attachment to `destination_path`.
    ///
    /// The destination is a host-selected filesystem path (save panel, app-cache staging
    /// file, etc.). The bytes do not cross FFI; Rust decodes the selected MIME part from the
    /// cached raw source and writes the file directly.
    ///
    /// # Errors
    ///
    /// Returns a plain error string for malformed references, missing accounts/providers,
    /// missing attachment ids, provider/cache failures, or filesystem write failures.
    pub async fn save_attachment(
        &self,
        message: MessageRef,
        attachment_id: u32,
        destination_path: &str,
    ) -> Result<(), String> {
        let Some(original) = self.find_message_in(&message).await else {
            return Err("message is not available".to_owned());
        };
        let Some(acct) = self.account_handle(&message.account).await else {
            return Err("account is not connected".to_owned());
        };
        let Some(provider) = acct.providers.first() else {
            return Err("mail provider is not connected".to_owned());
        };
        let content = self
            .engine
            .message_attachment(
                provider,
                &message.account,
                &original,
                AttachmentPartId::new(attachment_id),
            )
            .await
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "attachment is not available".to_owned())?;
        std::fs::write(destination_path, content.bytes()).map_err(|err| err.to_string())
    }
}

fn attachment_row(attachment: &MessageAttachment) -> AttachmentRow {
    AttachmentRow {
        id: attachment.id().as_u32(),
        file_name: attachment.file_name().to_owned(),
        media_type: attachment.media_type().to_owned(),
        size: attachment.size(),
    }
}

/// Formats an address list for display: each as `Name <email>` (when a display name is
/// present) or bare `email`, comma-joined. Empty for an empty list.
pub(crate) fn format_addresses(addresses: &[EmailAddress]) -> String {
    addresses
        .iter()
        .map(format_address)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `Sender` of a message as a person, when it names none of the `From` addresses (case
/// aside). IMAP and Graph fill the sender from `From` when no header says otherwise, so equal
/// addresses mean nobody sent on anyone's behalf.
fn sent_by(message: &engine_api::Message) -> Option<MailPerson> {
    let sender = message.envelope.sender.first()?;
    let sender_email = sender.email.trim();
    let authors = &message.envelope.from;
    let is_an_author = authors
        .iter()
        .any(|from| from.email.trim().eq_ignore_ascii_case(sender_email));
    (!sender_email.is_empty() && !authors.is_empty() && !is_an_author).then(|| person(sender))
}

/// One address as a person: the display name trimmed, empty when blank, beside the address.
fn person(address: &EmailAddress) -> MailPerson {
    MailPerson {
        name: address.name.as_deref().map_or_default(str::trim).to_owned(),
        address: address.email.clone(),
    }
}

/// Formats one address as `Name <email>` when it has a non-blank display name, else `email`.
pub(crate) fn format_address(address: &EmailAddress) -> String {
    match &address.name {
        Some(name) if !name.trim().is_empty() => format!("{name} <{}>", address.email),
        _ => address.email.clone(),
    }
}
