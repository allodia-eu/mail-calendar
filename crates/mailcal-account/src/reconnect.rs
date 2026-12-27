//! An IMAP [`Provider`] wrapper that retries a call once after its socket died.
//!
//! The engine's `ImapProvider` borrows a connection from its account per call and replaces a
//! dead one on the *next* call, but the call that found it dead has already failed with a
//! [`FailureClass::Retryable`](engine_core::error::FailureClass::Retryable) transport error
//! (`Broken pipe`, `peer closed connection without sending TLS close_notify`). After the machine
//! slept or the network dropped, that is the first thing the user does: a Refresh, or opening a
//! message, and it would fail once for no reason they can see.
//!
//! [`ReconnectingImapProvider`] retries it the way [`ReconnectingGraphProvider`] does on the
//! Graph side ([`crate::graph`]): it caches a live delegate and, on a retryable transport
//! failure, drops it, takes a fresh one, and retries the (idempotent) call once. The fresh one
//! comes from an **injected closure** ([`Redial`]) so the path is unit-testable without a real
//! socket; the live closure (`imap::make_imap_redial`) drops the account's resting connections
//! and binds the folder again, so the retry runs on a connection dialled for it.
//!
//! [`ReconnectingGraphProvider`]: crate::graph

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use engine_api::{CalendarWrites, DraftReceipt, MailLabels, MailRules, ProviderKey, Vacation};
use engine_core::{
    ids::{AccountId, MailboxId},
    mail::{Mailbox, Message, MessageMetadata},
    raw::RawMime,
    sync::{MailboxWindows, SyncScope, SyncState, Widening},
};
use engine_provider::{
    ConnectionInfo, Draft, EmailStream, HandOver, MailEdit, MailEditReceipt, MailFeed, MailboxEdit,
    MailboxEditReceipt, MailboxWrites, MessageReport, Provider, ProviderResult, ReportReceipt,
    ScopeSync, SharedAccount, SourceStream, SubmissionReceipt,
};
use futures::StreamExt;

use crate::{
    feed_redial::{Connections, redialled_feed},
    shared_client::{lost_its_connection, should_reconnect},
};

/// Re-dials a fresh, logged-in IMAP session bound to the wrapper's mailbox. Boxed so it can
/// be injected (a real `ImapProvider::connect` on the live path, a fake in tests).
pub(crate) type Redial = Box<
    dyn Fn() -> Pin<Box<dyn Future<Output = ProviderResult<Arc<dyn Provider>>> + Send>>
        + Send
        + Sync,
>;

/// Wraps an IMAP mail provider and reconnects it after a dropped connection. Bound to one
/// mailbox (its email scope), mirroring the engine's `ImapProvider`.
pub(crate) struct ReconnectingImapProvider {
    /// Rebuilds a live delegate; called whenever no live session is cached.
    redial: Redial,
    /// The mailbox this provider is bound to; used to report the sync scopes without
    /// touching the (possibly dead) delegate, exactly as [`crate::graph`] does for Graph.
    mailbox: MailboxId,
    /// The delegate connected last, for what is answered without a request, so the wrapper still
    /// answers it while no session is cached. Not the defaults: those offer no feed, and say one
    /// fetch at a time and one message per request, and a sync or a body warm that reads them in
    /// the moment between a lost connection and the redial runs its whole pass that way. The
    /// answers describe the account, which outlives any one session.
    last: Mutex<Arc<dyn Provider>>,
    /// The live delegate, or `None` after a retryable failure invalidated it (the next call
    /// re-dials). Held behind a std mutex read only to clone the `Arc`; never across an
    /// `.await`.
    cached: Mutex<Option<Arc<dyn Provider>>>,
}

impl core::fmt::Debug for ReconnectingImapProvider {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ReconnectingImapProvider")
            .field("mailbox", &self.mailbox)
            .finish_non_exhaustive()
    }
}

impl ReconnectingImapProvider {
    /// Adopts an already-connected `initial` provider bound to `mailbox`, capturing what it
    /// reports and the `redial` closure that rebuilds a fresh session after a drop. No
    /// second connect happens: the initial session is used until it fails.
    pub(crate) fn adopt(initial: Arc<dyn Provider>, mailbox: MailboxId, redial: Redial) -> Self {
        Self {
            redial,
            mailbox,
            last: Mutex::new(Arc::clone(&initial)),
            cached: Mutex::new(Some(initial)),
        }
    }

    /// The live delegate, re-dialing a fresh session (and caching it) when none is held.
    async fn delegate(&self) -> ProviderResult<Arc<dyn Provider>> {
        {
            let cached = self.cached.lock().expect("imap delegate mutex poisoned");
            if let Some(provider) = cached.as_ref() {
                return Ok(Arc::clone(provider));
            }
        }
        let provider = (self.redial)().await?;
        *self.cached.lock().expect("imap delegate mutex poisoned") = Some(Arc::clone(&provider));
        *self.last.lock().expect("imap last mutex poisoned") = Arc::clone(&provider);
        Ok(provider)
    }

    /// The delegate connected last, live or not.
    fn last(&self) -> Arc<dyn Provider> {
        Arc::clone(&self.last.lock().expect("imap last mutex poisoned"))
    }

    /// Drops the cached delegate so the next [`delegate`](Self::delegate) re-dials; called
    /// after a retryable transport failure, whose socket is presumed dead.
    fn invalidate(&self) {
        *self.cached.lock().expect("imap delegate mutex poisoned") = None;
    }

    /// Runs `op` on the live delegate; on a failure on a dead socket ([`should_reconnect`]), drops
    /// the session, re-dials, and retries `op` **once** on the fresh session.
    /// A write fails that way only where its command did not leave; one that may have been made
    /// is answered as it stands, and drops the session for the next call. `op` takes an owned
    /// `Arc`, so the retry holds nothing borrowed across the `.await`.
    async fn with_reconnect<T, F, Fut>(&self, op: F) -> ProviderResult<T>
    where
        F: Fn(Arc<dyn Provider>) -> Fut + Send,
        Fut: Future<Output = ProviderResult<T>> + Send,
    {
        let provider = self.delegate().await?;
        match op(Arc::clone(&provider)).await {
            Err(err) if should_reconnect(&err) => {
                self.invalidate();
                let provider = self.delegate().await?;
                op(provider).await
            }
            Err(err) => {
                if lost_its_connection(&err) {
                    self.invalidate();
                }
                Err(err)
            }
            answered => answered,
        }
    }
}

#[async_trait]
impl Provider for ReconnectingImapProvider {
    fn connection_info(&self) -> ConnectionInfo {
        self.last().connection_info()
    }

    fn mailbox_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::ImapMailboxList {
            account: account.clone(),
        }
    }

    fn email_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::ImapMailbox {
            account: account.clone(),
            mailbox: self.mailbox.clone(),
        }
    }

    async fn sync_mailboxes(
        &self,
        account: &AccountId,
        cursor: Option<&SyncState>,
    ) -> ProviderResult<ScopeSync<Mailbox>> {
        let account = account.clone();
        let cursor = cursor.cloned();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let cursor = cursor.clone();
            async move { provider.sync_mailboxes(&account, cursor.as_ref()).await }
        })
        .await
    }

    /// Passes each chunk on as it arrives: a first sync of a large mailbox takes many seconds,
    /// and each chunk is what puts its rows on screen.
    ///
    /// A retryable failure, a dead session's first command or a connection dropped partway
    /// through, is redialled once and the pass goes on from the last checkpoint passed on, or from
    /// its start where there was none. A second failure is reported, and the next pass resumes
    /// from the last checkpoint committed.
    fn stream_email<'a>(
        &'a self,
        account: &'a AccountId,
        cursor: Option<&'a SyncState>,
        window: MailboxWindows,
        fetch_batch: usize,
        chunk_size: usize,
    ) -> EmailStream<'a> {
        crate::stream_redial::redialling_stream(
            || async { self.delegate().await.map(|provider| ((), provider)) },
            |()| self.invalidate(),
            account,
            cursor,
            window,
            fetch_batch,
            chunk_size,
        )
    }

    /// The folder's mail as a feed that says how each pass ended (`crate::feed_redial`): what the
    /// sync reads the mail through, [`stream_email`](Self::stream_email) being for a reader that
    /// takes none.
    fn mail_feed(&self, account: &AccountId) -> Option<Box<dyn MailFeed + '_>> {
        redialled_feed(self, self.last(), account)
    }

    /// Forwarded with the capability that promises it (`widens_mail_by_band`): the trait's default
    /// reads the whole folder anew, and the sync would take what is left of an interrupted one for
    /// a pass that had asked what changed.
    fn widen_email<'a>(
        &'a self,
        account: &'a AccountId,
        cursor: &'a SyncState,
        widening: &'a Widening,
        fetch_batch: usize,
        chunk_size: usize,
    ) -> EmailStream<'a> {
        crate::stream_redial::redialling_widening(
            || async { self.delegate().await.map(|provider| ((), provider)) },
            |()| self.invalidate(),
            account,
            cursor,
            widening,
            fetch_batch,
            chunk_size,
        )
    }

    /// Made again on a fresh session only where the dead one never took the command: an edit whose
    /// answer was lost comes back as one that may have been made
    /// ([`with_reconnect`](Self::with_reconnect)).
    async fn edit_mail(
        &self,
        account: &AccountId,
        edit: &MailEdit,
    ) -> ProviderResult<MailEditReceipt> {
        let account = account.clone();
        let edit = edit.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let edit = edit.clone();
            async move { provider.edit_mail(&account, &edit).await }
        })
        .await
    }

    async fn fetch_message_source(
        &self,
        account: &AccountId,
        message: &Message,
    ) -> ProviderResult<RawMime> {
        let account = account.clone();
        let message = message.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let message = message.clone();
            async move { provider.fetch_message_source(&account, &message).await }
        })
        .await
    }

    /// Forwarded to the delegate, whose batch is what makes a warm fast: without this the
    /// trait's default would fetch the batch one message at a time. Not retried as a whole,
    /// because the engine already asks once more on a fresh connection for what a lost one had
    /// not delivered, and repeating the batch here would fetch again what already arrived. A
    /// lost connection still drops the session, so the next call redials, as a single fetch's
    /// would. A session that cannot be dialled answers each message with the dial's failure,
    /// every fact a caller reads kept
    /// ([`ProviderError::reworded`](engine_provider::ProviderError::reworded)).
    fn fetch_message_sources<'a>(
        &'a self,
        account: &'a AccountId,
        messages: &'a [Message],
    ) -> SourceStream<'a> {
        Box::pin(async_stream::stream! {
            let provider = match self.delegate().await {
                Ok(provider) => provider,
                Err(err) => {
                    for index in 0..messages.len() {
                        yield (index, Err(err.reworded(err.detail())));
                    }
                    return;
                }
            };
            let mut lost = false;
            {
                let mut sources = provider.fetch_message_sources(account, messages);
                while let Some((index, result)) = sources.next().await {
                    lost |= matches!(&result, Err(err) if should_reconnect(err));
                    yield (index, result);
                }
            }
            if lost {
                self.invalidate();
            }
        })
    }

    /// Submitting is **not** auto-retried: a send is not idempotent (a drop after the end of
    /// `DATA` may have delivered), so blind-retrying could double-send. A lost connection
    /// ([`lost_its_connection`]) only invalidates the session so the next attempt re-dials; the
    /// outbox decides whether there is one, from the hand-over record the SMTP adapter writes
    /// before that end goes out.
    async fn submit_email(
        &self,
        account: &AccountId,
        draft: &Draft,
        hand_over: &HandOver<'_>,
    ) -> ProviderResult<SubmissionReceipt> {
        let provider = self.delegate().await?;
        match provider.submit_email(account, draft, hand_over).await {
            Err(err) if lost_its_connection(&err) => {
                self.invalidate();
                Err(err)
            }
            result => result,
        }
    }

    /// Saving a draft is **not** auto-retried, for the reason a send is not: it is an `APPEND`,
    /// and one that landed before the socket died would be stored a second time by a replay.
    /// The outbox op behind it retries on a fresh session instead.
    async fn put_draft(
        &self,
        account: &AccountId,
        draft: &Draft,
        replacing: Option<&ProviderKey>,
        metadata: &MessageMetadata,
    ) -> ProviderResult<DraftReceipt> {
        let provider = self.delegate().await?;
        match provider
            .put_draft(account, draft, replacing, metadata)
            .await
        {
            Err(err) if lost_its_connection(&err) => {
                self.invalidate();
                Err(err)
            }
            result => result,
        }
    }

    /// Removing one is retried: the trait requires an absent draft to settle as done, so a
    /// repeat of a removal that already landed is a no-op.
    async fn delete_draft(&self, account: &AccountId, draft: &ProviderKey) -> ProviderResult<()> {
        let account = account.clone();
        let draft = draft.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let draft = draft.clone();
            async move { provider.delete_draft(&account, &draft).await }
        })
        .await
    }

    /// Filing the sender's copy of a delivered message is retried on a dropped socket, unlike the
    /// send itself: the trait requires the filing to look for the copy before placing one, so a
    /// repeat finds what the first attempt placed rather than storing it twice.
    async fn file_sent_copy(
        &self,
        account: &AccountId,
        draft: &Draft,
    ) -> ProviderResult<ProviderKey> {
        let account = account.clone();
        let draft = draft.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let draft = draft.clone();
            async move { provider.file_sent_copy(&account, &draft).await }
        })
        .await
    }

    /// IMAP reports a message by storing the `$Junk`/`$NotJunk` keyword, forwarded through the same
    /// redial helper as [`edit_mail`](Provider::edit_mail) so a dropped socket is redialled once
    /// rather than surfacing as a failed report.
    async fn report_message(
        &self,
        account: &AccountId,
        report: &MessageReport,
    ) -> ProviderResult<ReportReceipt> {
        let account = account.clone();
        let report = report.clone();
        self.with_reconnect(move |provider| {
            let account = account.clone();
            let report = report.clone();
            async move { provider.report_message(&account, &report).await }
        })
        .await
    }

    /// The mailboxes the account's login opens besides its own, read through the same redial as
    /// a sync: the folder this provider is bound to plays no part in the answer.
    async fn list_shared_accounts(&self) -> ProviderResult<Vec<SharedAccount>> {
        self.with_reconnect(|provider| async move { provider.list_shared_accounts().await })
            .await
    }

    /// This wrapper, where the delegate last offered a reply (`reconnect_settings`).
    fn vacation(&self) -> Option<&dyn Vacation> {
        self.last().vacation().is_some().then_some(self)
    }

    /// This wrapper, where the delegate last offered rules (`reconnect_settings`): ManageSieve
    /// answered, and the folder is the account's own rather than a shared mailbox's.
    fn mail_rules(&self) -> Option<&dyn MailRules> {
        self.last().mail_rules().is_some().then_some(self)
    }

    /// This wrapper, where the delegate last offered labels (`reconnect_labels`).
    fn mail_labels(&self) -> Option<&dyn MailLabels> {
        self.last().mail_labels().is_some().then_some(self)
    }
}

impl Connections for ReconnectingImapProvider {
    type Generation = ();
    type Provider = dyn Provider;

    const RESUMES: bool = true;

    async fn connected(&self) -> ProviderResult<((), Arc<dyn Provider>)> {
        self.delegate().await.map(|provider| ((), provider))
    }

    fn drop_dead(&self, (): ()) {
        self.invalidate();
    }
}

impl engine_api::CalendarSync for ReconnectingImapProvider {}
impl CalendarWrites for ReconnectingImapProvider {}

/// A folder change is **not** auto-retried on a dropped socket, unlike [`edit_mail`]: a
/// `RENAME` replayed after it landed meets a path that no longer exists and reads as a
/// conflict. A lost connection only invalidates the session; the outbox retries the change
/// after re-reading the folder list, which is what makes a repeat safe.
///
/// [`edit_mail`]: Provider::edit_mail
#[async_trait]
impl MailboxWrites for ReconnectingImapProvider {
    async fn edit_mailbox(
        &self,
        account: &AccountId,
        edit: &MailboxEdit,
    ) -> ProviderResult<MailboxEditReceipt> {
        let provider = self.delegate().await?;
        match provider.edit_mailbox(account, edit).await {
            Err(err) if lost_its_connection(&err) => {
                self.invalidate();
                Err(err)
            }
            result => result,
        }
    }
}

#[path = "reconnect_labels.rs"]
mod labels;
#[path = "reconnect_settings.rs"]
mod settings;

#[cfg(test)]
#[path = "reconnect_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "reconnect_credential_tests.rs"]
mod credential_tests;
