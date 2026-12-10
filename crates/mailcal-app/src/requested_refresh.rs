//! A refresh someone asked for, held in flight until its pass has ended
//! (`docs/sync-progress.md`, "A refresh someone asked for shows that it is working").
//!
//! A host takes a [`RefreshHold`] when the person presses refresh and drops it when the pass that
//! press started, and any re-dial of an unreachable account it started, has ended. The hold is
//! shared, so the last holder to finish is the one that ends it. Both edges raise
//! [`Surface::SyncProgress`], whose snapshot carries the flags
//! ([`SyncProgressSnapshot::requested_refresh`](mailcal_viewmodel::SyncProgressSnapshot)).

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use engine_api::Provider;
use mailcal_viewmodel::RequestedRefresh;

use crate::{App, AppObserver, Surface};

/// How long a requested refresh stays up at least. A pass that finds nothing ends in a few
/// milliseconds, and the progress surface is delivered at most once per debounce window, so
/// without a floor the person's press would show nothing at all.
pub(crate) const SHOWN_FOR: Duration = Duration::from_millis(800);

/// The surface a refresh was asked for on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshSurface {
    /// The mail list's refresh.
    Mail,
    /// The calendar's refresh.
    Calendar,
    /// The contacts' refresh.
    Contacts,
}

/// How many holds each surface has outstanding.
#[derive(Debug, Default)]
pub(crate) struct RefreshCounts {
    mail: AtomicU32,
    calendar: AtomicU32,
    contacts: AtomicU32,
}

impl RefreshCounts {
    fn counter(&self, surface: RefreshSurface) -> &AtomicU32 {
        match surface {
            RefreshSurface::Mail => &self.mail,
            RefreshSurface::Calendar => &self.calendar,
            RefreshSurface::Contacts => &self.contacts,
        }
    }

    pub(crate) fn snapshot(&self) -> RequestedRefresh {
        let running = |counter: &AtomicU32| counter.load(Ordering::SeqCst) > 0;
        RequestedRefresh {
            mail: running(&self.mail),
            calendar: running(&self.calendar),
            contacts: running(&self.contacts),
        }
    }
}

struct Held {
    counts: Arc<RefreshCounts>,
    observer: Arc<dyn AppObserver>,
    surface: RefreshSurface,
    since: Instant,
    floor: Duration,
}

impl Held {
    fn release(&self) {
        // Saturating: a count taken below nought would wrap and keep the control running for
        // good.
        let _ = self.counts.counter(self.surface).try_update(
            Ordering::SeqCst,
            Ordering::SeqCst,
            |held| held.checked_sub(1),
        );
        self.observer.surface_changed(Surface::SyncProgress);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let remaining = self.floor.saturating_sub(self.since.elapsed());
        if remaining.is_zero() {
            self.release();
            return;
        }
        // Dropped on whichever thread finished the pass, which must not sleep: the rest of the
        // floor is waited out on a thread of its own.
        let later = Self {
            counts: Arc::clone(&self.counts),
            observer: Arc::clone(&self.observer),
            surface: self.surface,
            since: self.since,
            floor: Duration::ZERO,
        };
        // A spawn that fails drops its closure, and with it `later`, which releases: this value
        // has handed its release over either way and must not release again.
        let _ = std::thread::Builder::new()
            .name("refresh-shown".into())
            .spawn(move || {
                std::thread::sleep(remaining);
                drop(later);
            });
    }
}

/// A requested refresh in flight. Clones share it: it ends when the last one is dropped.
#[derive(Clone)]
pub struct RefreshHold(Arc<Held>);

impl std::fmt::Debug for RefreshHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RefreshHold").field(&self.0.surface).finish()
    }
}

impl RefreshHold {
    /// The surface this hold is for.
    #[must_use]
    pub fn surface(&self) -> RefreshSurface {
        self.0.surface
    }
}

impl<P: Provider> App<P> {
    /// Marks a refresh the person asked for on `surface` as running, until the returned hold (and
    /// every clone of it) is dropped, and signals [`Surface::SyncProgress`] on both edges.
    ///
    /// `None` while a refresh asked for on `surface` is still running: the control is held from
    /// the press, but a client draws that only once the surface is delivered, so a second press
    /// can arrive in between. It is the same refresh, and starts nothing.
    #[must_use]
    pub fn begin_requested_refresh(&self, surface: RefreshSurface) -> Option<RefreshHold> {
        let counts = self
            .sync_progress
            .lock()
            .expect("sync-progress mutex poisoned")
            .refreshes();
        counts
            .counter(surface)
            .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        Some(held(counts, Arc::clone(&self.observer), surface, SHOWN_FOR))
    }

    /// A mail refresh a person asked for: [`Intent::RefreshMail`](crate::Intent::RefreshMail), with
    /// `hold` let go once the mail is synced and the list rebuilt, before the bodies are warmed.
    pub async fn refresh_mail_requested(&self, hold: RefreshHold) {
        self.refresh_mail_holding(crate::sync::RefreshProgress::Background, Some(hold))
            .await;
    }
}

/// A hold beside any others on `surface`, for the tests of how holds add up.
#[cfg(test)]
fn hold(
    counts: Arc<RefreshCounts>,
    observer: Arc<dyn AppObserver>,
    surface: RefreshSurface,
    floor: Duration,
) -> RefreshHold {
    counts.counter(surface).fetch_add(1, Ordering::SeqCst);
    held(counts, observer, surface, floor)
}

/// A hold whose count has been taken: signals the start edge.
fn held(
    counts: Arc<RefreshCounts>,
    observer: Arc<dyn AppObserver>,
    surface: RefreshSurface,
    floor: Duration,
) -> RefreshHold {
    observer.surface_changed(Surface::SyncProgress);
    RefreshHold(Arc::new(Held {
        counts,
        observer,
        surface,
        since: Instant::now(),
        floor,
    }))
}

#[cfg(test)]
#[path = "requested_refresh_tests.rs"]
mod tests;
