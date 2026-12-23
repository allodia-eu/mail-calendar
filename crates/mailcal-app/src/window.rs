//! The mailbox-list paging window: how many rows are shown, and how deep the store read that
//! backs them goes. Factored out of `lib.rs` (which holds the runtime struct) so the sizing
//! policy (a single responsibility) lives on its own and the struct file stays under the
//! length cap. The tuning constants themselves stay in the crate root beside the struct.

use engine_api::{AccountId, Provider};

use crate::{App, MIN_LOAD_WINDOW, PAGE, WINDOW_BUCKET, WINDOW_ROW_FACTOR};

/// How far down the list is shown, and how far its messages are read for that.
#[derive(Debug)]
pub(crate) struct ListWindow {
    /// The rows shown at most.
    limit: usize,
    /// The messages read at least, whatever `limit` asks for: how far long conversations made
    /// earlier steps read. Kept for as long as the list shows, so a rebuild reads as far again.
    floor: usize,
    /// The rows there were when more were last asked for, until a list with more than these, or
    /// with everything there is, reaches the screen.
    passing: usize,
    /// Which opening of a list this is: another folder, order, filter, grouping or search each
    /// start one.
    epoch: u64,
    /// The builds begun so far, and the latest of them to reach the screen.
    begun: u64,
    shown: u64,
}

impl Default for ListWindow {
    fn default() -> Self {
        Self {
            limit: PAGE,
            floor: MIN_LOAD_WINDOW,
            passing: 0,
            epoch: 0,
            begun: 0,
            shown: 0,
        }
    }
}

impl ListWindow {
    /// How many messages to read ([`App::load_window`]).
    fn messages(&self) -> usize {
        let needed = self.limit.saturating_mul(WINDOW_ROW_FACTOR);
        if needed <= MIN_LOAD_WINDOW {
            // Keep boot's first window at the small floor: no bucketing, so it stays fast.
            return self.floor;
        }
        // Round up to the bucket so consecutive ShowMore steps land on the same window and reuse
        // the cache, reloading only when scrolling crosses a bucket boundary.
        needed
            .div_ceil(WINDOW_BUCKET)
            .saturating_mul(WINDOW_BUCKET)
            .max(self.floor)
    }
}

/// What one build of the list shows and reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reach {
    /// The rows shown at most.
    pub(crate) limit: usize,
    /// The messages read of each view to begin with.
    pub(crate) messages: usize,
    /// The rows it has to show, reading further for them while the store holds more.
    pub(crate) rows: usize,
    /// Its place in the order builds were begun in.
    build: u64,
}

/// How many messages to read when `messages` made too few rows: twice as many, so that a list
/// read ever further reads each message a bounded number of times over.
pub(crate) fn further(messages: usize) -> usize {
    messages
        .saturating_mul(2)
        .max(messages.saturating_add(WINDOW_BUCKET))
}

impl<P: Provider> App<P> {
    /// Resets the visible mailbox-list window to the first [`PAGE`]; called on any
    /// navigation that changes which list is shown, so it always opens at the top.
    pub(crate) fn reset_window(&self) {
        let mut window = self.list_window();
        *window = ListWindow {
            epoch: window.epoch + 1,
            begun: window.begun,
            shown: window.shown,
            ..ListWindow::default()
        };
    }

    /// Grows the visible window by one [`PAGE`]: the host's "scrolled near the end, show
    /// more" step. It can grow past the row count harmlessly; the projection just returns
    /// every row (and reports `total`), so the host stops asking once it has them all.
    ///
    /// The step is only over once a list with more rows than there are now is on screen
    /// ([`finish_build`](Self::finish_build)): a client that is handed the same rows
    /// again has nothing new to scroll to and does not ask twice.
    pub(crate) fn grow_window(&self) {
        let scope = self.scope.lock().expect("scope mutex poisoned").clone();
        // A list of another folder, or of a search, is no measure of this one.
        let shown = self.mailbox_list.read(|list| {
            let this = list.selected_account.as_deref() == scope.account().map(AccountId::as_str)
                && list.selected.as_deref() == scope.folder()
                && list.search_horizon.is_none();
            if this { list.rows.len() } else { 0 }
        });
        let mut window = self.list_window();
        window.limit = window.limit.saturating_add(PAGE);
        window.passing = shown;
    }

    /// Which opening of a list the window belongs to; see [`ListWindow::epoch`].
    pub(crate) fn list_epoch(&self) -> u64 {
        self.list_window().epoch
    }

    /// What the build that starts now shows and reads.
    pub(crate) fn begin_build(&self) -> Reach {
        let mut window = self.list_window();
        window.begun += 1;
        Reach {
            limit: window.limit,
            messages: window.messages(),
            // Never more than the limit lets through, which no depth of reading would satisfy.
            rows: window.passing.saturating_add(1).min(window.limit),
            build: window.begun,
        }
    }

    /// Whether the build that began with `reach` may go on screen, with the `rows` it made of a
    /// load that was `cut` or not. Not when the list was opened anew since `epoch`, nor when a
    /// build begun later is on screen already: that one read the store later, and may show the
    /// rows of a step this one knew nothing of.
    pub(crate) fn finish_build(&self, epoch: u64, reach: Reach, rows: usize, cut: bool) -> bool {
        let mut window = self.list_window();
        if window.epoch != epoch || reach.build < window.shown {
            return false;
        }
        window.shown = reach.build;
        // A later rebuild of the same list may well show fewer, when a conversation was archived.
        if rows > window.passing || !cut {
            window.passing = 0;
        }
        true
    }

    /// Has every further read of the list on screen reach at least `messages`, unless it was
    /// opened anew since `epoch`: the window then belongs to another list.
    pub(crate) fn deepen_load(&self, epoch: u64, messages: usize) -> bool {
        let mut window = self.list_window();
        if window.epoch != epoch {
            return false;
        }
        window.floor = window.floor.max(messages);
        true
    }

    fn list_window(&self) -> std::sync::MutexGuard<'_, ListWindow> {
        self.list_window.lock().expect("window mutex poisoned")
    }

    /// The current visible window size, for [`rebuild_snapshot`](Self::rebuild_snapshot).
    pub(crate) fn visible_limit(&self) -> usize {
        self.list_window().limit
    }

    /// How many of each account's newest messages a snapshot reads from the store; the
    /// message-load window. Scales with the visible row limit (so
    /// [`Intent::ShowMore`](crate::Intent::ShowMore) loads deeper) over a floor of
    /// [`MIN_LOAD_WINDOW`], and stays far below a large mailbox's total so boot reads hundreds
    /// of rows, not thousands. The threaded view still pulls a shown conversation's
    /// out-of-window members from the store's thread index, so this window bounds only which
    /// conversations *appear*, never how much of one the user can read. Where long conversations
    /// leave a step without a new row, the build reads further and
    /// [`deepen_load`](Self::deepen_load) keeps it.
    pub(crate) fn load_window(&self) -> usize {
        self.list_window().messages()
    }
}
