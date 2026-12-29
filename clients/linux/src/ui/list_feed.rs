//! Waiting for the core's list feed (`docs/list-feed.md`): one answer at a time, each taken in
//! before the next is asked for, so a burst of changes arrives as one.
//!
//! The wait is a future on the main loop that holds no thread. The core does the work behind it,
//! the rows' conversion included, on threads of its own.

use std::sync::Arc;

use gtk::glib;
use mailcal_bindings::{ListFeed, ListFeedSeen, ListFeedUpdate, ListUpdate, MailcalApp};

use super::{AppInput, AppModel, mailbox_snapshot::HeldSnapshot};

/// The core's list feed, and the wait for its next answer.
pub(super) struct FeedWait {
    feed: Arc<ListFeed>,
    waiting: Option<glib::JoinHandle<()>>,
}

impl FeedWait {
    /// `None` where the core offers no feed, and the list is drawn from its snapshot alone.
    pub(super) fn begin(
        app: &MailcalApp,
        held: &HeldSnapshot,
        input: &relm4::Sender<AppInput>,
    ) -> Option<Self> {
        let mut wait = Self {
            feed: app.list_feed()?,
            waiting: None,
        };
        wait.ask(held.seen(), input);
        Some(wait)
    }

    /// Asks what a client that has `seen` lacks. The answer comes as [`AppInput::ListFed`], and
    /// nothing comes once the feed has ended.
    pub(super) fn ask(&mut self, seen: ListFeedSeen, input: &relm4::Sender<AppInput>) {
        let (feed, input) = (Arc::clone(&self.feed), input.clone());
        self.waiting = Some(glib::spawn_future_local(async move {
            if let Some(update) = feed.next(seen).await {
                input.emit(AppInput::ListFed(Box::new(update)));
            }
        }));
    }

    /// Ends the wait. The app stops it as it quits, when no main loop is left to see it end, so
    /// the wait is dropped as well: it would keep the core alive.
    pub(super) fn stop(&mut self) {
        self.feed.stop();
        if let Some(waiting) = self.waiting.take() {
            waiting.abort();
        }
    }
}

impl AppModel {
    /// Takes in what the feed answered, and asks for what comes after it.
    pub(super) fn list_fed(&mut self, update: ListFeedUpdate, input: &relm4::Sender<AppInput>) {
        let opened = match &update.list {
            Some(ListUpdate::Window { .. }) => Some(true),
            Some(ListUpdate::Elsewhere { .. }) => Some(false),
            _ => None,
        };
        self.snapshot.take_in(update);
        self.selection.retain_listed(&self.snapshot.rows);
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        {
            self.apply_debug_open_hook();
            crate::agent::surface_changed();
        }
        match opened {
            Some(true) => self.retry_notified_message(),
            // The snapshot of the list it names may still be on its way, and has its own retry.
            Some(false) => self.look_for_notified_message(),
            None => {}
        }
        if let Some(wait) = &mut self.list_feed {
            wait.ask(self.snapshot.seen(), input);
        }
    }
}

#[cfg(test)]
#[path = "list_feed_tests.rs"]
mod tests;
