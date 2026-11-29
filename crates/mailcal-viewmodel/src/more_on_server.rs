//! Whether a folder's server holds mail this device was never asked for, which the folder's
//! list says at its end and in its empty state (`docs/folder-pane.md`, rule 36).

/// A folder held to a bounded window whose server holds more of it than the device does.
///
/// The notice it drives offers two ways on: the account's sync depth, and holding this one folder
/// further back. Carried by a list that shows one
/// folder; an account's all-mail view and the unified inbox carry none, because there is no one
/// folder to hold further back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoreOnServer {
    /// The account the folder belongs to.
    pub account: String,
    /// The folder's key within that account.
    pub folder: String,
    /// How many months back the folder is held now: its account's depth, or its own when the
    /// user held it further back. Never zero, since an unbounded folder holds everything.
    pub months: u16,
    /// Whether the folder can be held further back on its own. `false` where the provider has
    /// no mailbox to fetch (Gmail's synthetic Archive): only the account's depth is offered.
    pub can_fetch_older: bool,
    /// Whether a fetch of this folder is running. The fetch action waits until it ends.
    pub fetching: bool,
}

/// Whether the server holds more of a **bounded** folder than the device does.
///
/// `server_unread` is the server's own count (`Mailbox::unread_count`, `None` where the provider
/// reports none) and `local_unread` what the device holds of the folder. The server's all-time
/// total is not carried, so unread against unread is the comparison there is.
///
/// A list with no rows at all always says so: the folder may be empty or hold only older mail,
/// and a count the provider does not report cannot tell the two apart. A list with rows says so
/// only when the server's unread count is known and higher than the device's.
#[must_use]
pub fn server_holds_more(
    list_is_empty: bool,
    server_unread: Option<u32>,
    local_unread: u32,
) -> bool {
    list_is_empty || server_unread.is_some_and(|server| server > local_unread)
}

#[cfg(test)]
mod tests {
    use super::server_holds_more;

    #[test]
    fn an_empty_list_always_says_the_server_may_hold_more() {
        assert!(server_holds_more(true, None, 0));
        assert!(server_holds_more(true, Some(0), 0));
        assert!(server_holds_more(true, Some(9), 0));
    }

    #[test]
    fn a_list_with_rows_says_so_only_when_the_servers_unread_count_is_higher() {
        assert!(server_holds_more(false, Some(12), 3));
        assert!(
            !server_holds_more(false, Some(3), 3),
            "equal counts hold nothing more"
        );
        assert!(
            !server_holds_more(false, Some(1), 3),
            "the device may hold more unread"
        );
        assert!(
            !server_holds_more(false, None, 0),
            "a count never reported claims nothing"
        );
    }
}
