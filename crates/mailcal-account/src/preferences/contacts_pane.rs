//! Which account groups are shut in the contacts pane (`docs/contacts-pane.md`).
//!
//! Stored inverted, as the calendar pane's are: the file holds the shut ones, so a group nobody
//! has touched, a new account's included, is open.

use super::Preferences;

impl Preferences {
    /// Whether `account`'s address books are showing in the contacts pane; `true` until shut.
    #[must_use]
    pub fn contact_group_expanded(&self, account: &str) -> bool {
        !self.collapsed_contact_groups.contains(account)
    }

    /// Records whether `account`'s group is open. Opening drops the entry, so the file holds only
    /// the groups the person shut.
    pub fn set_contact_group_expanded(&mut self, account: &str, expanded: bool) {
        if expanded {
            self.collapsed_contact_groups.remove(account);
        } else {
            self.collapsed_contact_groups.insert(account.to_owned());
        }
    }

    /// Forgets whether `account`'s group was shut, for when the account is removed. Returns
    /// whether anything was stored for it.
    pub fn remove_contact_group(&mut self, account: &str) -> bool {
        self.collapsed_contact_groups.remove(account)
    }
}

#[cfg(test)]
mod tests {
    use super::Preferences;

    #[test]
    fn a_group_is_open_until_shut_and_forgotten_with_its_account() {
        let mut prefs = Preferences::default();
        assert!(prefs.contact_group_expanded("acct-1"));
        prefs.set_contact_group_expanded("acct-1", false);
        assert!(!prefs.contact_group_expanded("acct-1"));
        assert!(prefs.contact_group_expanded("acct-2"));
        // The calendar pane's groups are a different set.
        assert!(prefs.calendar_group_expanded("acct-1"));

        let json = serde_json::to_string(&prefs).unwrap();
        let reloaded: Preferences = serde_json::from_str(&json).unwrap();
        assert!(!reloaded.contact_group_expanded("acct-1"));

        prefs.set_contact_group_expanded("acct-1", true);
        assert!(prefs.collapsed_contact_groups.is_empty());
        prefs.set_contact_group_expanded("acct-1", false);
        assert!(prefs.remove_contact_group("acct-1"));
        assert!(!prefs.remove_contact_group("acct-1"));
        assert!(prefs.contact_group_expanded("acct-1"));
    }
}
