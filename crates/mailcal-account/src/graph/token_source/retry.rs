//! Asking for a token again while nobody else does, until there is one.
//!
//! The engine keeps the schedule and has no timer. An account that never connected is asked for no
//! token: what it could sync with was never opened.

use std::{future::Future, sync::atomic::Ordering, time::Duration};

use engine_oauth::GrantError;

use super::{GrantStanding, GraphTokenSource};

/// How often it is asked while the engine names no time: a question that stands, which it tries
/// once an hour, or a fault on the way to the provider.
const ASK_EVERY: Duration = Duration::from_mins(10);

/// Past the end of a wait the engine named, which counts in whole seconds.
const MARGIN: Duration = Duration::from_secs(1);

impl GraphTokenSource {
    /// Asks for a token again when `err` says to, and from then on until there is one. One task
    /// does so for a source, and ends with it.
    pub(super) fn try_again_after(&self, err: &GrantError) {
        if self.retrying.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.me.clone();
        tokio::spawn(try_until_done(self.wait_after(err), move || {
            let source = me.upgrade();
            async move { source?.try_again().await }
        }));
    }

    fn wait_after(&self, err: &GrantError) -> Duration {
        match err {
            GrantError::Waiting { until } => {
                let now = self.credential.record().clock().now();
                until.since(now).unwrap_or_default() + MARGIN
            }
            _ => ASK_EVERY,
        }
    }

    /// One more try: how long until the next, or `None` once there is nothing left to try.
    async fn try_again(&self) -> Option<Duration> {
        let answer = self.grant.access_token().await;
        self.host.tell().await;
        match answer {
            Ok(_) => {
                self.retrying.store(false, Ordering::SeqCst);
                self.host.tell_renewed_elsewhere().await;
                None
            }
            Err(err) => {
                // Said here too, since the refusal may be one another source met, for a core of its
                // own.
                if self.credential.standing() == GrantStanding::Over {
                    self.host.tell_needed().await;
                }
                Some(self.wait_after(&err))
            }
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
        tokio::time::sleep(wait).await;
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
            .map(|minutes| minutes.map(|minutes| Duration::from_secs(60 * minutes)))
            .into_iter();
        let mut tried = Vec::new();
        try_until_done(Duration::from_secs(60), || {
            tried.push(started.elapsed().as_secs() / 60);
            let answer = answers.next().expect("no try after the last");
            async move { answer }
        })
        .await;
        assert_eq!(tried, [1, 11, 21]);
    }
}
