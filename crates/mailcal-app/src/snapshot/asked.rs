//! What a rebuild of the list answers, and whether anyone still asks for it.
//!
//! Rebuilds run concurrently (a sync's next to the one a click started) and finish in any order.
//! One begun for a folder that was left, or for an order or a search that changed, must neither
//! reach the screen nor read further on behalf of the list that replaced it.

use engine_api::Provider;
use mailcal_viewmodel::ViewMode;

use crate::{App, Scope};

/// The list a rebuild builds, read once as it starts and carried to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) scope: Scope,
    pub(crate) mode: ViewMode,
    pub(crate) query: Option<String>,
    /// The search `query` belongs to ([`search_state`](App::search_state)).
    pub(crate) search: u64,
    /// The list's opening ([`list_epoch`](App::list_epoch)): the same folder opened again, sorted
    /// or narrowed is another list, starting at its top.
    pub(crate) epoch: u64,
}

impl<P: Provider> App<P> {
    /// The list to show now.
    pub(crate) fn asked(&self) -> Asked {
        // The epoch first: whoever changes the selection does so before the epoch, so one read
        // late is never paired with a selection read early.
        let epoch = self.list_epoch();
        let search = self.search_state();
        Asked {
            // One read of one lock: the account and the folder are one value, so a snapshot can
            // never pair a folder key with an account that was not showing it.
            scope: self.scope.lock().expect("scope mutex poisoned").clone(),
            mode: *self.view_mode.lock().expect("view-mode mutex poisoned"),
            query: search.query,
            search: search.generation,
            epoch,
        }
    }

    /// Whether `asked` is still the list to show.
    pub(crate) fn still_asked(&self, asked: &Asked) -> bool {
        self.search_state().generation == asked.search
            && *self.scope.lock().expect("scope mutex poisoned") == asked.scope
            && *self.view_mode.lock().expect("view-mode mutex poisoned") == asked.mode
            && self.list_epoch() == asked.epoch
    }
}
