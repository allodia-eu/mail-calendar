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

/// What the server and the device each say a folder holds, for [`server_holds_more`].
///
/// A server count is `None` where the provider reports none (Gmail's labels report neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderCounts {
    /// The server's unread count (`Mailbox::unread_count`).
    pub server_unread: Option<u32>,
    /// The server's all-time message count (`Mailbox::total_count`).
    pub server_total: Option<u32>,
    /// What the device holds of the folder, or `None` while it has not been counted.
    pub held: Option<HeldCount>,
}

/// How much of a folder the device holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldCount {
    /// The folder's unread messages the device holds.
    pub unread: u32,
    /// The folder's messages the device holds, read or not.
    pub total: u32,
}

/// Whether the server holds more of a **bounded** folder than the device does.
///
/// A list with no rows at all always says so: the folder may be empty or hold only older mail,
/// and a count the provider does not report cannot tell the two apart. A list with rows says so
/// when either server count is known and higher than the device's: the unread count, or the
/// all-time total. The total is what catches older **read** mail, which leaves the unread counts
/// equal. A count the provider does not report claims nothing, and neither does a folder the
/// device has not counted yet.
#[must_use]
pub fn server_holds_more(list_is_empty: bool, counts: FolderCounts) -> bool {
    let more = |held: HeldCount| {
        counts
            .server_unread
            .is_some_and(|server| server > held.unread)
            || counts
                .server_total
                .is_some_and(|server| server > held.total)
    };
    list_is_empty || counts.held.is_some_and(more)
}

#[cfg(test)]
mod tests {
    use super::{FolderCounts, HeldCount, server_holds_more};

    fn counts(
        server_unread: Option<u32>,
        server_total: Option<u32>,
        local_unread: u32,
        local_total: u32,
    ) -> FolderCounts {
        FolderCounts {
            server_unread,
            server_total,
            held: Some(HeldCount {
                unread: local_unread,
                total: local_total,
            }),
        }
    }

    #[test]
    fn an_empty_list_always_says_the_server_may_hold_more() {
        assert!(server_holds_more(true, counts(None, None, 0, 0)));
        assert!(server_holds_more(true, counts(Some(0), Some(0), 0, 0)));
        assert!(server_holds_more(true, counts(Some(9), Some(9), 0, 0)));
    }

    #[test]
    fn a_folder_not_counted_yet_claims_nothing_beside_its_rows() {
        let uncounted = FolderCounts {
            held: None,
            ..counts(Some(12), Some(1075), 0, 0)
        };
        assert!(!server_holds_more(false, uncounted));
        assert!(server_holds_more(true, uncounted), "no rows need no count");
    }

    #[test]
    fn a_list_with_rows_says_so_when_the_servers_unread_count_is_higher() {
        assert!(server_holds_more(false, counts(Some(12), None, 3, 3)));
        assert!(
            !server_holds_more(false, counts(Some(3), None, 3, 3)),
            "equal counts hold nothing more"
        );
        assert!(
            !server_holds_more(false, counts(Some(1), None, 3, 3)),
            "the device may hold more unread"
        );
        assert!(
            !server_holds_more(false, counts(None, None, 0, 5)),
            "a count never reported claims nothing"
        );
    }

    #[test]
    fn a_list_with_rows_says_so_when_the_servers_total_is_higher_whatever_the_unread_counts() {
        assert!(
            server_holds_more(false, counts(Some(3), Some(1075), 3, 40)),
            "unread counts match, older read mail sits on the server"
        );
        assert!(server_holds_more(false, counts(None, Some(41), 0, 40)));
        assert!(
            !server_holds_more(false, counts(Some(3), Some(40), 3, 40)),
            "both counts match"
        );
        assert!(
            !server_holds_more(false, counts(Some(3), Some(30), 3, 40)),
            "the device may hold more than the server's count"
        );
    }
}
