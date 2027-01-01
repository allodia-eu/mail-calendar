//! What the engine reports of each attempt to renew a sign-in, for the log and for the host.
//!
//! The engine must not be kept waiting, and its refreshes run behind their callers. So what the
//! host has to hear is queued as it happens and told by a task; a caller, and whoever ends the
//! source, waits until the queue is empty.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use engine_core::ids::AccountId;
use engine_oauth::{AttemptResult, RefreshEvent, RefreshObserver};
use mailcal_oauth::GrantedScopes;

use super::{GrantStanding, SignInCredential, TokenSink};
use crate::account_log_handle;

/// What the host has to hear.
#[derive(Clone)]
enum News {
    /// The sign-in was renewed, and the answer named these scopes.
    Renewed(Option<GrantedScopes>),
    /// The person has to sign in again.
    Needed,
}

/// One source's way to its host.
pub(super) struct Host {
    pub(super) account: AccountId,
    /// Names the protocol in a log line, and nothing else.
    pub(super) provider: &'static str,
    pub(super) credential: SignInCredential,
    pub(super) sink: Option<Arc<dyn TokenSink>>,
    /// Whether this source was asked for a token and had none, and has not told the sink of a
    /// renewal since.
    pub(super) had_none: AtomicBool,
    news: Mutex<VecDeque<News>>,
    /// Held while the host is told, so it hears one thing at a time and in order.
    telling: tokio::sync::Mutex<()>,
}

impl Host {
    pub(super) fn new(
        account: AccountId,
        provider: &'static str,
        credential: SignInCredential,
        sink: Option<Arc<dyn TokenSink>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            account,
            provider,
            credential,
            sink,
            had_none: AtomicBool::new(false),
            news: Mutex::default(),
            telling: tokio::sync::Mutex::default(),
        })
    }

    /// Tells the host what it has not heard yet, and waits for whoever is doing so.
    pub(super) async fn tell(&self) {
        let _telling = self.telling.lock().await;
        loop {
            let next = self.news().front().cloned();
            let Some(next) = next else { return };
            match next {
                News::Renewed(granted) => self.tell_renewed(granted).await,
                News::Needed => self.tell_needed().await,
            }
            // Only now: a caller that stops waiting in the middle has it told again.
            self.news().pop_front();
        }
    }

    async fn tell_renewed(&self, granted: Option<GrantedScopes>) {
        let Some(sink) = &self.sink else { return };
        let sign_in = self.credential.number();
        if let Some(granted) = granted {
            sink.scopes_granted(&self.account, sign_in, &granted).await;
        }
        let had_none = self.had_none.swap(false, Ordering::SeqCst);
        sink.sign_in_renewed(&self.account, sign_in, had_none).await;
    }

    pub(super) async fn tell_needed(&self) {
        if let Some(sink) = &self.sink {
            let sign_in = self.credential.number();
            sink.sign_in_needed(&self.account, sign_in).await;
        }
    }

    /// Tells a host that heard nothing of it that another source renewed this sign-in.
    pub(super) async fn tell_renewed_elsewhere(&self) {
        if self.had_none.load(Ordering::SeqCst) {
            self.tell_renewed(None).await;
        }
    }

    fn news(&self) -> MutexGuard<'_, VecDeque<News>> {
        self.news.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn log(&self, event: &RefreshEvent, standing: GrantStanding) {
        let who = format!(
            "oauth: {} [{}]",
            self.provider,
            account_log_handle(self.account.as_str())
        );
        let unanswered = event.unanswered_before;
        match &event.result {
            AttemptResult::Refreshed { .. } => log::info!(
                "{who}: the access token was renewed, and is valid for {} more minute(s){}",
                self.credential
                    .record()
                    .access_left()
                    .unwrap_or_default()
                    .as_secs()
                    / 60,
                if unanswered > 0 {
                    format!("; {unanswered} request(s) before this one had got no answer")
                } else {
                    String::new()
                },
            ),
            AttemptResult::Refused(error) => log::warn!(
                "{who}: the server REFUSED to renew the sign-in; {}: {error}",
                match standing {
                    GrantStanding::Over => "the account has to be signed in to again",
                    GrantStanding::Waits => "the account waits, since a refusal can pass",
                    GrantStanding::Renews => "the access token it has still works",
                },
            ),
            AttemptResult::Throttled => {
                log::warn!("{who}: the server takes no request to renew the sign-in for now");
            }
            AttemptResult::Declined(error) => log::warn!(
                "{who}: the sign-in was not renewed, for a reason that says nothing about it, and \
                 is tried again later: {error}",
            ),
            AttemptResult::NoAnswer(why) => log::warn!(
                "{who}: a request to renew the sign-in got no answer and may have been processed; \
                 the same one is made again soon: {why}",
            ),
            AttemptResult::Unreachable(why) => log::warn!(
                "{who}: the server that renews the sign-in could not be reached; nothing was sent: \
                 {why}",
            ),
            AttemptResult::Withheld(why) => {
                log::warn!("{who}: the sign-in was not renewed, and nothing was sent: {why}");
            }
            AttemptResult::NotStored(error) => log::error!(
                "{who}: the server answered, and its answer could not be stored yet: {error}",
            ),
            AttemptResult::Dropped => log::info!(
                "{who}: the server answered for a sign-in that was replaced meanwhile; nothing was \
                 changed",
            ),
            _ => {}
        }
    }
}

/// [`Host`] as the engine reports to it.
pub(super) struct Reports(pub(super) Arc<Host>);

impl core::fmt::Debug for Reports {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Reports").finish_non_exhaustive()
    }
}

impl RefreshObserver for Reports {
    fn observed(&self, event: &RefreshEvent) {
        let standing = self.0.credential.standing();
        self.0.log(event, standing);
        let news = match &event.result {
            AttemptResult::Refreshed { granted } => News::Renewed(
                granted
                    .as_ref()
                    .and_then(|it| GrantedScopes::from_refresh(&it.as_slice().join(" "))),
            ),
            AttemptResult::Refused(_) if standing == GrantStanding::Over => News::Needed,
            _ => return,
        };
        self.0.news().push_back(news);
        let host = Arc::clone(&self.0);
        tokio::spawn(async move { host.tell().await });
    }
}
