//! The folders a user asked to hold further back than their account's sync depth: the per-folder
//! half of "fetch older messages" (`docs/folder-pane.md`, rule 36).

use super::{Preferences, SyncDepth};

impl Preferences {
    /// How far back `account`'s `folder` is held, when it is held further back than the account
    /// as a whole; `None` for a folder that follows its account.
    #[must_use]
    pub fn folder_depth(&self, account: &str, folder: &str) -> Option<SyncDepth> {
        self.deeper_folders.get(account)?.get(folder).copied()
    }

    /// Holds `folder` back to `depth`. Returns whether anything changed.
    pub fn set_folder_depth(&mut self, account: &str, folder: &str, depth: SyncDepth) -> bool {
        let folders = self.deeper_folders.entry(account.to_owned()).or_default();
        folders.insert(folder.to_owned(), depth) != Some(depth)
    }

    /// Drops every folder of `account` that its account's own `depth` now reaches as far back
    /// as, since holding it further back no longer holds anything. Returns whether any went.
    pub fn drop_folder_depths_within(&mut self, account: &str, depth: SyncDepth) -> bool {
        let Some(folders) = self.deeper_folders.get_mut(account) else {
            return false;
        };
        let before = folders.len();
        folders.retain(|_, held| depth.wider(*held) != depth);
        let changed = folders.len() != before;
        if folders.is_empty() {
            self.deeper_folders.remove(account);
        }
        changed
    }

    /// Forgets every folder of `account`, for an account that is removed: a re-added one starts
    /// at its own depth.
    pub fn remove_account_folder_depths(&mut self, account: &str) -> bool {
        self.deeper_folders.remove(account).is_some()
    }

    /// Forgets one folder's depth, for a folder that no longer exists.
    pub fn remove_folder_depth(&mut self, account: &str, folder: &str) -> bool {
        let Some(folders) = self.deeper_folders.get_mut(account) else {
            return false;
        };
        let removed = folders.remove(folder).is_some();
        if folders.is_empty() {
            self.deeper_folders.remove(account);
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, SyncDepth};

    #[test]
    fn a_folder_nobody_deepened_follows_its_account() {
        assert_eq!(Preferences::default().folder_depth("a", "inbox"), None);
    }

    #[test]
    fn a_deepened_folder_is_read_back_and_a_repeat_changes_nothing() {
        let mut prefs = Preferences::default();
        assert!(prefs.set_folder_depth("a", "inbox", SyncDepth::Months(6)));
        assert!(!prefs.set_folder_depth("a", "inbox", SyncDepth::Months(6)));
        assert_eq!(prefs.folder_depth("a", "inbox"), Some(SyncDepth::Months(6)));
        assert_eq!(prefs.folder_depth("b", "inbox"), None);
    }

    #[test]
    fn a_folder_the_account_now_reaches_is_dropped_and_a_deeper_one_stays() {
        let mut prefs = Preferences::default();
        prefs.set_folder_depth("a", "six", SyncDepth::Months(6));
        prefs.set_folder_depth("a", "all", SyncDepth::AllTime);
        assert!(prefs.drop_folder_depths_within("a", SyncDepth::Months(12)));
        assert_eq!(prefs.folder_depth("a", "six"), None);
        assert_eq!(prefs.folder_depth("a", "all"), Some(SyncDepth::AllTime));
        assert!(!prefs.drop_folder_depths_within("a", SyncDepth::Months(12)));
        assert!(prefs.drop_folder_depths_within("a", SyncDepth::AllTime));
        assert!(
            prefs.deeper_folders.is_empty(),
            "an emptied account leaves no row"
        );
        assert!(!prefs.drop_folder_depths_within("gone", SyncDepth::AllTime));
    }

    #[test]
    fn forgetting_a_folder_or_an_account_removes_only_what_it_names() {
        let mut prefs = Preferences::default();
        prefs.set_folder_depth("a", "x", SyncDepth::AllTime);
        prefs.set_folder_depth("a", "y", SyncDepth::AllTime);
        prefs.set_folder_depth("b", "x", SyncDepth::AllTime);
        assert!(prefs.remove_folder_depth("a", "x"));
        assert!(!prefs.remove_folder_depth("a", "x"));
        assert!(!prefs.remove_folder_depth("gone", "x"));
        assert!(prefs.remove_account_folder_depths("a"));
        assert!(!prefs.remove_account_folder_depths("a"));
        assert!(prefs.remove_folder_depth("b", "x"));
        assert!(prefs.deeper_folders.is_empty());
    }
}
