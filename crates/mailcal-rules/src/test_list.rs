//! A mailbox list of rows built by hand, for the tests of what is decided over one: the row menu,
//! the command bar and the reading pane's next stop.

use engine_core::{ids::MailboxId, mail::Importance};

use crate::{
    AccountOffers, AccountPlaces, Avatar, CommandBar, FlatRow, ListedRows, MenuMessage, MenuRow,
    MessageKind, RowLabels, RowMenu, SnapshotRow, ThreadMessage, ThreadRow, command_bar_offering,
    command_bar_over, row_menu_over, row_menu_with_rules, stop_after_removing_from,
};

/// The account every row is of, unless a test says otherwise.
pub(crate) const ACCOUNT: &str = "a";

/// A message row filed in `folder`, unflagged.
pub(crate) fn message(key: &str, kind: MessageKind, unread: bool, folder: &str) -> ThreadMessage {
    ThreadMessage {
        account: ACCOUNT.to_owned(),
        key: key.to_owned(),
        from: String::new(),
        from_address: String::new(),
        avatar: Avatar::default(),
        date: String::new(),
        preview: String::new(),
        unread,
        flagged: false,
        kind,
        has_attachment: false,
        importance: Importance::Normal,
        folders: vec![folder.to_owned()],
        labels: RowLabels::default(),
    }
}

/// A conversation row, its messages newest first.
pub(crate) fn conversation(thread_id: &str, messages: Vec<ThreadMessage>) -> SnapshotRow {
    SnapshotRow::Thread(ThreadRow {
        account: messages
            .first()
            .map_or(ACCOUNT, |m| m.account.as_str())
            .to_owned(),
        thread_id: thread_id.to_owned(),
        latest_key: messages.first().map_or_else(String::new, |m| m.key.clone()),
        subject: String::new(),
        latest_from: String::new(),
        latest_from_address: String::new(),
        avatar: Avatar::default(),
        latest_date: String::new(),
        message_count: u32::try_from(messages.len()).unwrap(),
        unread_count: 0,
        flagged: false,
        has_attachment: false,
        importance: Importance::Normal,
        preview: String::new(),
        labels: RowLabels::default(),
        messages,
    })
}

/// `message` as a row of its own.
fn flat(message: &ThreadMessage) -> SnapshotRow {
    let message = message.clone();
    SnapshotRow::Flat(FlatRow {
        account: message.account,
        key: message.key,
        subject: String::new(),
        from: message.from,
        from_address: message.from_address,
        avatar: message.avatar,
        date: message.date,
        unread: message.unread,
        flagged: message.flagged,
        has_attachment: message.has_attachment,
        importance: message.importance,
        preview: message.preview,
        kind: message.kind,
        folders: message.folders,
        labels: message.labels,
    })
}

/// The account's folders, every one of them present.
pub(crate) fn places() -> AccountPlaces {
    let folder = |key: &str| MailboxId::try_from(key).unwrap();
    AccountPlaces {
        account: ACCOUNT.to_owned(),
        inbox: Some(folder("inbox")),
        archive: Some(folder("archive")),
        trash: Some(folder("trash")),
        junk: Some(folder("junk")),
        kept: vec![folder("sent")],
        beside_trash: ["inbox", "archive", "junk", "sent", "work"]
            .map(folder)
            .to_vec(),
        purge_leaves: Some(folder("trash")),
    }
}

/// One message of a conversation, before it is listed.
#[derive(Clone)]
pub(crate) struct Mail {
    pub(crate) row: ThreadMessage,
    thread: String,
    minute: u8,
}

/// One message of thread `thread`, filed in `folder`, at minute `minute`, read and unflagged.
pub(crate) fn mail(key: &str, folder: &str, minute: u8, thread: &str, kind: MessageKind) -> Mail {
    marked(key, folder, minute, thread, kind, "")
}

/// [`mail`], with `marks` naming what differs: `u` for unread, `f` for flagged.
pub(crate) fn marked(
    key: &str,
    folder: &str,
    minute: u8,
    thread: &str,
    kind: MessageKind,
    marks: &str,
) -> Mail {
    let mut row = message(key, kind, marks.contains('u'), folder);
    row.flagged = marks.contains('f');
    Mail {
        row,
        thread: thread.to_owned(),
        minute,
    }
}

/// A list a test changes one fact of.
pub(crate) struct List {
    pub(crate) rows: Vec<SnapshotRow>,
    pub(crate) places: Vec<AccountPlaces>,
    pub(crate) showing_drafts: bool,
    showing_trash: bool,
}

impl List {
    fn listed(&self) -> ListedRows<'_> {
        ListedRows {
            rows: &self.rows,
            places: &self.places,
            showing_drafts: self.showing_drafts,
            showing_trash: self.showing_trash,
        }
    }
}

/// The list of `folder`, as `mailcal-viewmodel` projects one: a conversation is listed whole,
/// newest message first, when one of its messages is there. The newest of those places the row and
/// is the message it summarises, and a conversation of one message is that message's own row.
pub(crate) fn threaded_in(folder: &str, messages: &[Mail]) -> List {
    let mut newest_first = messages.to_vec();
    newest_first.sort_by_key(|mail| std::cmp::Reverse(mail.minute));
    let mut rows = Vec::new();
    let mut seen = Vec::new();
    for placing in newest_first
        .iter()
        .filter(|mail| mail.row.folders.iter().any(|key| key == folder))
    {
        let of_thread =
            |mail: &&Mail| mail.thread == placing.thread && mail.row.account == placing.row.account;
        if seen.iter().any(|seen: &&Mail| of_thread(seen)) {
            continue;
        }
        seen.push(placing);
        let members: Vec<ThreadMessage> = newest_first
            .iter()
            .filter(of_thread)
            .map(|mail| mail.row.clone())
            .collect();
        rows.push(if members.len() == 1 {
            flat(&placing.row)
        } else {
            let mut row = conversation(&placing.thread, members);
            if let SnapshotRow::Thread(thread) = &mut row {
                thread.latest_key.clone_from(&placing.row.key);
            }
            row
        });
    }
    List {
        rows,
        places: vec![places()],
        showing_drafts: false,
        showing_trash: folder == "trash",
    }
}

pub(crate) fn row_menu(list: &List, rows: &[MenuRow], desktop: bool) -> RowMenu {
    row_menu_over(list.listed(), rows, desktop)
}

pub(crate) fn row_menu_offering(
    list: &List,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> RowMenu {
    row_menu_with_rules(list.listed(), rows, desktop, offers)
}

pub(crate) fn command_bar(list: &List, rows: &[MenuRow], desktop: bool) -> CommandBar {
    command_bar_over(list.listed(), rows, desktop)
}

pub(crate) fn command_bar_with(
    list: &List,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> CommandBar {
    command_bar_offering(list.listed(), rows, desktop, offers)
}

pub(crate) fn stop_after_removing(
    list: &List,
    account: &str,
    key: &str,
    expanded: impl Fn(&ThreadRow) -> bool,
) -> Option<MenuMessage> {
    stop_after_removing_from(list.listed(), account, key, expanded)
}
