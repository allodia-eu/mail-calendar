//! The reconnect loop of a push watch, over scripted watches and a virtual clock.

use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use engine_provider::{ProviderError, ProviderResult, Watch, WatchEvent};
use mailcal_account::AccountError;

use super::*;
use crate::background::RECONNECT_BACKOFF_BASE;

/// A watch that reports `script` in order, then stays quiet for good.
struct Scripted(VecDeque<ProviderResult<WatchEvent>>);

#[async_trait]
impl Watch for Scripted {
    async fn next(&mut self) -> ProviderResult<WatchEvent> {
        match self.0.pop_front() {
            Some(event) => event,
            None => std::future::pending().await,
        }
    }
}

fn watch(script: Vec<ProviderResult<WatchEvent>>) -> Option<Result<Box<dyn Watch>, AccountError>> {
    Some(Ok(Box::new(Scripted(script.into()))))
}

fn counter() -> (Arc<AtomicUsize>, impl Fn() -> usize) {
    let count = Arc::new(AtomicUsize::new(0));
    let read = Arc::clone(&count);
    (count, move || read.load(Ordering::SeqCst))
}

fn refresher(refreshes: &Arc<AtomicUsize>) -> Refresher {
    let refreshes = Arc::clone(refreshes);
    Refresher::spawn(move || {
        let refreshes = Arc::clone(&refreshes);
        async move {
            refreshes.fetch_add(1, Ordering::SeqCst);
        }
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test(start_paused = true)]
async fn a_change_asks_for_a_sync_and_a_dropped_stream_reconnects_after_a_backoff() {
    let (refreshes, refreshed) = counter();
    let (connects, connected) = counter();
    let refresher = refresher(&refreshes);
    let (_online_tx, mut online) = tokio::sync::watch::channel(true);
    let mut backoff = Backoff::new("account");
    let run = run(
        || {
            let attempt = connects.fetch_add(1, Ordering::SeqCst);
            std::future::ready(match attempt {
                0 => watch(vec![
                    Ok(WatchEvent::KeepAlive),
                    Ok(WatchEvent::Changed),
                    Err(ProviderError::retryable("JMAP event stream closed")),
                ]),
                _ => watch(Vec::new()),
            })
        },
        &mut online,
        &refresher,
        &mut backoff,
        "scope",
    );
    tokio::pin!(run);
    // The loop never ends while there is a watch; let it run for virtual time.
    let _ = tokio::time::timeout(Duration::from_secs(1), &mut run).await;
    assert_eq!(connected(), 1, "the reconnect waits out its backoff");
    assert_eq!(
        refreshed(),
        1,
        "the connect and the change are one sync between them"
    );
    let _ = tokio::time::timeout(RECONNECT_BACKOFF_BASE * 2, &mut run).await;
    assert_eq!(connected(), 2, "then it connects again");
    assert_eq!(
        refreshed(),
        2,
        "and syncs once more before trusting the new watch"
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test(start_paused = true)]
async fn a_refused_token_is_retried_with_a_growing_delay_never_in_a_hot_loop() {
    let (refreshes, _) = counter();
    let (connects, connected) = counter();
    let refresher = refresher(&refreshes);
    let (_online_tx, mut online) = tokio::sync::watch::channel(true);
    let mut backoff = Backoff::new("account");
    let run = run(
        || {
            connects.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Some(Err(AccountError::Watch(
                "401 Unauthorized".to_owned(),
            ))))
        },
        &mut online,
        &refresher,
        &mut backoff,
        "scope",
    );
    let _ = tokio::time::timeout(Duration::from_secs(60), run).await;
    // 2s, 4s, 8s, 16s, 32s (plus under a second each): five or six attempts in a minute.
    assert!(
        (4..=7).contains(&connected()),
        "{} attempts in a minute",
        connected()
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test(start_paused = true)]
async fn nothing_to_watch_ends_the_loop() {
    let (refreshes, refreshed) = counter();
    let refresher = refresher(&refreshes);
    let (_online_tx, mut online) = tokio::sync::watch::channel(true);
    let mut backoff = Backoff::new("account");
    run(
        || std::future::ready(None),
        &mut online,
        &refresher,
        &mut backoff,
        "scope",
    )
    .await;
    assert_eq!(refreshed(), 0);
}

#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test(start_paused = true)]
async fn nothing_connects_while_the_device_is_offline() {
    let (refreshes, _) = counter();
    let (connects, connected) = counter();
    let refresher = refresher(&refreshes);
    let (online_tx, mut online) = tokio::sync::watch::channel(false);
    let mut backoff = Backoff::new("account");
    let run = run(
        || {
            connects.fetch_add(1, Ordering::SeqCst);
            std::future::ready(watch(Vec::new()))
        },
        &mut online,
        &refresher,
        &mut backoff,
        "scope",
    );
    tokio::pin!(run);
    let _ = tokio::time::timeout(Duration::from_secs(120), &mut run).await;
    assert_eq!(connected(), 0);
    online_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), &mut run).await;
    assert_eq!(connected(), 1);
}
