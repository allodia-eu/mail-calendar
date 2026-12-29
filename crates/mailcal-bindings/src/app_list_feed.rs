//! The list feed across the FFI: one waiting call, and the way to end the wait
//! (`docs/list-feed.md`).

use std::{
    panic::resume_unwind,
    sync::{Arc, Weak},
};

use engine_api::Provider;
use mailcal_app::App;
use tokio::{runtime::Handle, sync::watch, task::JoinSet};

use crate::{ListFeedSeen, ListFeedUpdate, MailcalApp};

/// A client's hold on the list feed: it waits for updates here and stops waiting here.
///
/// It keeps nothing of the core alive.
#[derive(uniffi::Object)]
pub struct ListFeed {
    app: Weak<App<Box<dyn Provider>>>,
    runtime: Handle,
    stopped: watch::Sender<bool>,
}

#[uniffi::export]
impl MailcalApp {
    /// The list feed, or `None` when this core does not offer it and the client draws
    /// [`mailbox_list`](Self::mailbox_list). The answer is the same for as long as the core lives.
    ///
    /// One at a time: [`stop`](ListFeed::stop) the one held before asking for another.
    pub fn list_feed(&self) -> Option<Arc<ListFeed>> {
        self.app.offers_list_feed().then(|| {
            Arc::new(ListFeed {
                app: Arc::downgrade(&self.app),
                runtime: self.runtime.handle().clone(),
                stopped: watch::Sender::new(false),
            })
        })
    }
}

#[uniffi::export]
impl ListFeed {
    /// Waits until the list on screen or the folder pane is not what a client that has `seen`
    /// holds, and returns what it lacks. `None` ends the feed: it was stopped, or the core is gone.
    ///
    /// One call at a time, from a task that does not draw. The wait holds no thread. Dropping it
    /// (a cancelled Kotlin coroutine) ends it; Swift and C# do not pass a cancellation on, so
    /// there only [`stop`](Self::stop) does.
    pub async fn next(&self, seen: ListFeedSeen) -> Option<ListFeedUpdate> {
        let mut stopped = self.stopped.subscribe();
        // Before any work starts: work cut short may still have handed out an update nobody got.
        if *stopped.borrow() {
            return None;
        }
        // The work runs on the core's own threads: whoever polls this, on a stack of the host's
        // size, polls only the wait. The set aborts its task when it is dropped.
        let mut work = JoinSet::new();
        let app = Weak::clone(&self.app);
        work.spawn_on(
            async move {
                let app = app.upgrade()?;
                let update = Box::pin(app.list_feed_next(seen.into())).await?;
                Some(ListFeedUpdate::from(update))
            },
            &self.runtime,
        );
        tokio::select! {
            biased;
            _ = stopped.wait_for(|stopped| *stopped) => None,
            done = work.join_next() => match done? {
                Ok(update) => update,
                Err(error) if error.is_panic() => resume_unwind(error.into_panic()),
                // The core's runtime ended under it.
                Err(_) => None,
            },
        }
    }

    /// Ends the wait that is under way, and every later one, with `None`. Returns at once, from
    /// any thread.
    pub fn stop(&self) {
        self.stopped.send_replace(true);
    }
}

#[cfg(test)]
mod tests {
    use crate::{LogLevel, MailcalApp, tests::NullLogger};

    struct Silent;

    impl crate::Observer for Silent {
        fn surface_changed(&self, _surface: crate::Surface) {}
    }

    /// What the feed does in a core that offers it is in `tests/list_feed.rs`.
    #[test]
    fn a_core_that_was_not_asked_for_the_feed_offers_none() {
        let app = MailcalApp::new_demo(
            Box::new(Silent),
            Box::new(NullLogger),
            LogLevel::Error,
            "Etc/UTC".to_owned(),
        );
        assert!(app.list_feed().is_none());
    }
}
