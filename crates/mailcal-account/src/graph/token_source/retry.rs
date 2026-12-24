//! Trying a refused refresh token again, until the server takes it or the account has another:
//! one it refused, and one it said it does not take for now.
//!
//! Nothing else would for an account that never connected: what it could sync with was never
//! opened, so nothing asks for its token.

use std::{future::Future, sync::atomic::Ordering};

use time::{Duration, OffsetDateTime};

use super::{GraphTokenSource, failure::FailureKind};

/// How long after one try the next comes, when that try says nothing of its own about it.
const RETRY_EVERY: Duration = Duration::minutes(10);

/// Past the end of the pause the last refusal asked for, so that the try is a real one.
const MARGIN: Duration = Duration::seconds(1);

impl GraphTokenSource {
    /// Tries the refresh token again once `wait` has passed, and from then on for as long as it
    /// is not taken. One task does so for a source, which ends with it.
    pub(super) fn try_again_after(&self, wait: Duration) {
        self.refused.store(true, Ordering::SeqCst);
        if self.retrying.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.me.clone();
        tokio::spawn(try_until_done(wait + MARGIN, move || {
            let source = me.upgrade();
            async move { source?.try_again().await }
        }));
    }

    /// One more try: how long until the next, or `None` once there is nothing left to try.
    async fn try_again(&self) -> Option<Duration> {
        if self.access_token().await.is_ok() {
            self.retrying.store(false, Ordering::SeqCst);
            // Another source for this sign-in may have renewed it: this one's sink hears it here.
            if self.refused.load(Ordering::SeqCst) {
                self.tell_renewed().await;
            }
            return None;
        }
        let Some((FailureKind::Refused(refused), _, remaining)) =
            self.recent_failure(OffsetDateTime::now_utc())
        else {
            return Some(RETRY_EVERY);
        };
        // Said here too, since the refusal may be one another source met, for a core of its own.
        if refused.ask
            && let Some(sink) = self.sink.as_ref()
        {
            sink.sign_in_needed(&self.account, self.sign_in()).await;
        }
        Some(remaining + MARGIN)
    }

    /// Tells the sink that the sign-in was renewed.
    pub(super) async fn tell_renewed(&self) {
        let was_refused = self.refused.swap(false, Ordering::SeqCst);
        if let Some(sink) = self.sink.as_ref() {
            sink.sign_in_renewed(&self.account, self.sign_in(), was_refused)
                .await;
        }
    }
}

/// Runs `attempt` once `wait` has passed, and again after each wait it answers.
async fn try_until_done<F: Future<Output = Option<Duration>>>(
    wait: Duration,
    mut attempt: impl FnMut() -> F,
) {
    let mut next = Some(wait);
    while let Some(wait) = next {
        tokio::time::sleep(wait.unsigned_abs()).await;
        next = attempt().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the runtime's own clock, so no test waits for it.
    #[tokio::test(start_paused = true)]
    async fn each_try_comes_after_the_wait_the_one_before_answered() {
        let started = tokio::time::Instant::now();
        let mut answers = [Some(10), Some(10), None]
            .map(|minutes| minutes.map(Duration::minutes))
            .into_iter();
        let mut tried = Vec::new();
        try_until_done(Duration::minutes(1), || {
            tried.push(started.elapsed().as_secs() / 60);
            let answer = answers.next().expect("no try after the last");
            async move { answer }
        })
        .await;
        assert_eq!(tried, [1, 11, 21]);
    }
}
