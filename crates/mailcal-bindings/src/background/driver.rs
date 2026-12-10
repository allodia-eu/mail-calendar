//! The loop that keeps one push watch alive: connect, sync, wait for changes, and on any failure
//! reconnect after a backoff. Protocol-blind: the caller says how a watch is opened.

use std::future::Future;

use engine_provider::{Watch, WatchEvent};
use mailcal_account::AccountError;
use tokio::sync::watch;

use super::{Backoff, HEALTHY_WATCH_UPTIME, Instant, Refresher, await_online, ended_routinely};

/// Runs until `connect` says there is nothing to watch (`None`). Each pass opens a watch through
/// `connect`, which is asked afresh every time so a reconnect presents current credentials,
/// requests a refresh, and requests another on every `Changed`. Whatever ends a watch (a dropped
/// stream, a refused token) or fails to open one waits out the backoff before the next attempt,
/// so a failing server is never retried in a hot loop.
pub(super) async fn run<C, Fut>(
    mut connect: C,
    online: &mut watch::Receiver<bool>,
    refresher: &Refresher,
    backoff: &mut Backoff,
    log_scope: &str,
) where
    C: FnMut() -> Fut,
    Fut: Future<Output = Option<Result<Box<dyn Watch>, AccountError>>>,
{
    loop {
        // Don't even attempt a connect while the device is offline; park until it returns,
        // so an overnight outage doesn't retry every few seconds against a dead resolver.
        await_online(online).await;
        let Some(connected) = connect().await else {
            return;
        };
        match connected {
            Ok(mut watch) => {
                // Sync once before trusting the watch, to catch anything that changed while
                // we were not idling (the engine's prescribed host loop).
                refresher.request();
                let idling_since = Instant::now();
                loop {
                    match watch.next().await {
                        Ok(WatchEvent::Changed) => refresher.request(),
                        // KeepAlive (and any future non-exhaustive variant): the watch is
                        // healthy, nothing to do until the next change.
                        Ok(_) => {}
                        Err(err) => {
                            let uptime = idling_since.elapsed();
                            if ended_routinely(uptime, err.class()) {
                                log::info!(
                                    "watch[{log_scope}] closed after {}s ({err}); reconnecting",
                                    uptime.as_secs(),
                                );
                            } else {
                                log::warn!("watch[{log_scope}] dropped ({err}); reconnecting");
                            }
                            break;
                        }
                    }
                }
                // Clear the backoff only if the watch stayed up long enough to be healthy; a
                // connection that dropped almost immediately is a flapping server, so keep the
                // escalated delay rather than resetting to the 2s base and busy-looping it.
                if idling_since.elapsed() >= HEALTHY_WATCH_UPTIME {
                    backoff.reset();
                }
            }
            // The account at its connection limit, which lifts by itself: a line for the log,
            // not a warning on every retry.
            Err(err @ AccountError::NoWatchConnection) => {
                log::info!("watch[{log_scope}] waiting ({err}); retrying");
            }
            Err(err) => {
                log::warn!("watch[{log_scope}] connect failed ({err}); retrying");
            }
        }
        // Back off before the next attempt (escalating while the failure persists); if the
        // device goes offline during the wait, the top-of-loop gate parks the retry entirely.
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
