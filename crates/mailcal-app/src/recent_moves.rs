//! The folders each account's mail was last moved to (`docs/row-actions.md`, rule 11): what heads
//! the Move submenu, newest first, held in memory so a menu reads no file, and kept on the device
//! in the preferences file.

use engine_api::Provider;
use mailcal_viewmodel::remember_folder;

use crate::App;

impl<P: Provider> App<P> {
    /// The folders `account`'s mail was last moved to, by key, newest first.
    pub(crate) fn recent_folders(&self, account: &str) -> Vec<String> {
        self.recent_moves
            .lock()
            .expect("recent-moves mutex poisoned")
            .get(account)
            .cloned()
            .unwrap_or_default()
    }

    /// Remembers `folder` as where `account`'s mail was just moved.
    pub(crate) fn remember_move(&self, account: &str, folder: &str) {
        let mut held = self
            .recent_moves
            .lock()
            .expect("recent-moves mutex poisoned");
        let recent = held.entry(account.to_owned()).or_default();
        if remember_folder(recent, folder) {
            let (account, recent) = (account.to_owned(), recent.clone());
            self.prefs.edit(move |prefs| {
                prefs
                    .recent_move_folders
                    .insert(account.clone(), recent.clone());
            });
        }
    }

    /// Forgets where `account`'s mail went, for an account that is removed.
    pub(crate) fn forget_recent_moves(&self, account: &str) {
        let mut held = self
            .recent_moves
            .lock()
            .expect("recent-moves mutex poisoned");
        if held.remove(account).is_some() {
            let account = account.to_owned();
            self.prefs.edit(move |prefs| {
                prefs.recent_move_folders.remove(&account);
            });
        }
    }
}

#[cfg(test)]
#[path = "recent_moves_tests.rs"]
mod tests;
