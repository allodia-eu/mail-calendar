//! The menu a mailbox-list row opens, decided once for every client (`docs/row-actions.md`).
//!
//! A client asks about the rows it is opening a menu over (the one under the pointer, or the
//! selection that row belongs to) and draws what comes back: which items, in which order, in
//! which sections, which of them respond, and for an item about one message, which message that
//! is. It decides none of it itself, because a conversation row's answer depends on which of its
//! messages is the newest, which was received and where each is filed, and five clients working
//! that out would be five answers.

use engine_core::ids::MailboxId;

pub use crate::row_menu_offers::AccountOffers;
#[cfg(feature = "engine")]
use crate::view::MailboxListSnapshot;
use crate::{
    conversation_move::moves,
    folders::AccountFolderRow,
    label_rows::RowLabels,
    list_rows::{FlatRow, ListedRows, SnapshotRow, ThreadMessage},
    move_submenu::move_item,
    row_reach::{AccountPlaces, Member, MessageKind, RowAction, conversation_reach},
    row_submenu::{RowSubmenu, labels_item},
};

/// A row a menu is opened over.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MenuRow {
    /// One message: a flat row, or one message of an expanded conversation.
    Message {
        /// The account holding it.
        account: String,
        /// Its provider key.
        key: String,
    },
    /// One conversation row, standing for every message on it.
    Thread {
        /// The account holding it.
        account: String,
        /// The thread's id, as its row carries it.
        thread_id: String,
    },
}

/// The one message an item is about.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MenuMessage {
    /// The account holding it.
    pub account: String,
    /// Its provider key.
    pub key: String,
    /// What it is to its account, which decides how a client opens it: a draft resumes in a
    /// composer, anything else opens for reading.
    pub kind: MessageKind,
}

/// One item of a row menu.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RowMenuItem {
    /// What the item does, and so its label.
    pub action: RowAction,
    /// Whether it responds. A disabled item is still drawn, where it always is, so the menu
    /// keeps its shape from one row to the next.
    pub enabled: bool,
    /// The one message the item acts on, when it acts on one message: a client dispatches the
    /// single-message form. `None` when it acts on the rows the menu was asked about: a client
    /// dispatches the batch over those rows, and the core works out the messages.
    pub target: Option<MenuMessage>,
    /// What the item opens beside it instead of acting: Labels' labels (rule 11).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub submenu: Option<RowSubmenu>,
}

/// A row menu: its items in order, grouped into the sections a client separates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RowMenu {
    /// The sections, in order; never an empty one.
    pub sections: Vec<Vec<RowMenuItem>>,
}

/// The menu for `rows` against `snapshot`: [`row_menu_over`] the snapshot's rows.
#[cfg(feature = "engine")]
#[must_use]
pub fn row_menu(snapshot: &MailboxListSnapshot, rows: &[MenuRow], desktop: bool) -> RowMenu {
    row_menu_over(snapshot.listed(), rows, desktop)
}

/// [`row_menu_with_rules`] on accounts that offer nothing, so a menu without Create rule and
/// Labels.
#[must_use]
pub fn row_menu_over(list: ListedRows<'_>, rows: &[MenuRow], desktop: bool) -> RowMenu {
    row_menu_with_rules(list, rows, desktop, AccountOffers::NONE)
}

/// The menu for `rows` against `snapshot`, [`row_menu_with_rules`] over its rows.
#[cfg(feature = "engine")]
#[must_use]
pub fn row_menu_with_rules_of(
    snapshot: &MailboxListSnapshot,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> RowMenu {
    row_menu_with_rules(snapshot.listed(), rows, desktop, offers)
}

/// The menu for `rows` against `list`: one row's own menu, or, for several, the menu that acts
/// on all of them at once (`docs/list-selection.md`, rule 12). `desktop` adds the items only a
/// desktop offers; `offers` says which accounts (by id) offer mail rules, which puts Create rule
/// on a single row's menu, and labels, which puts Labels on any menu over one account.
///
/// A row the list no longer holds is left out; with none left the menu is empty.
#[must_use]
pub fn row_menu_with_rules(
    list: ListedRows<'_>,
    rows: &[MenuRow],
    desktop: bool,
    offers: AccountOffers<'_>,
) -> RowMenu {
    let found: Vec<Found> = rows.iter().filter_map(|row| find(list, row)).collect();
    let sections = match found.as_slice() {
        [] => Vec::new(),
        [row] => one_row(row, desktop, offers),
        rows => many_rows(rows, offers),
    };
    RowMenu {
        sections: sections.into_iter().filter(|s| !s.is_empty()).collect(),
    }
}

/// One message on a row, read off the list.
pub(crate) struct Fact<'s> {
    account: &'s str,
    key: &'s str,
    kind: MessageKind,
    unread: bool,
    flagged: bool,
    folders: &'s [String],
    labels: &'s RowLabels,
}

impl<'s> Fact<'s> {
    fn of_flat(row: &'s FlatRow) -> Self {
        Self {
            account: &row.account,
            key: &row.key,
            kind: row.kind,
            unread: row.unread,
            flagged: row.flagged,
            folders: &row.folders,
            labels: &row.labels,
        }
    }

    fn of_thread(message: &'s ThreadMessage) -> Self {
        Self {
            account: &message.account,
            key: &message.key,
            kind: message.kind,
            unread: message.unread,
            flagged: message.flagged,
            folders: &message.folders,
            labels: &message.labels,
        }
    }

    fn member(&self) -> Member {
        Member {
            kind: self.kind,
            unread: self.unread,
            flagged: self.flagged,
        }
    }

    fn message(&self) -> MenuMessage {
        MenuMessage {
            account: self.account.to_owned(),
            key: self.key.to_owned(),
            kind: self.kind,
        }
    }

    fn filed_in(&self, folder: &MailboxId) -> bool {
        self.folders.iter().any(|key| key == folder.key().as_str())
    }
}

/// A row the menu is about: one message, or a conversation's messages, newest first, with its
/// account's folders and the one of them the list is showing.
pub(crate) struct Found<'s> {
    members: Vec<Fact<'s>>,
    conversation: bool,
    places: Option<&'s AccountPlaces>,
    pub(crate) folders: Option<&'s AccountFolderRow>,
    pub(crate) showing: Option<&'s str>,
}

fn find<'s>(list: ListedRows<'s>, row: &MenuRow) -> Option<Found<'s>> {
    let (account, members, conversation) = match row {
        MenuRow::Message { account, key } => {
            (account, vec![find_message(list, account, key)?], false)
        }
        MenuRow::Thread { account, thread_id } => {
            let thread = list.rows.iter().find_map(|row| match row {
                SnapshotRow::Thread(t) if &t.account == account && &t.thread_id == thread_id => {
                    Some(t)
                }
                _ => None,
            })?;
            let members: Vec<Fact<'s>> = thread.messages.iter().map(Fact::of_thread).collect();
            // A conversation listed without its messages offers nothing: there is no newest
            // message for its items to be about.
            if members.is_empty() {
                return None;
            }
            (account, members, true)
        }
    };
    Some(Found {
        members,
        conversation,
        places: list.places.iter().find(|p| &p.account == account),
        folders: list.folders.iter().find(|tree| &tree.account_id == account),
        showing: list
            .showing
            .and_then(|(on, key)| (on == account).then_some(key)),
    })
}

fn find_message<'s>(list: ListedRows<'s>, account: &str, key: &str) -> Option<Fact<'s>> {
    list.rows.iter().find_map(|row| match row {
        SnapshotRow::Flat(f) if f.account == account && f.key == key => Some(Fact::of_flat(f)),
        SnapshotRow::Thread(t) => t
            .messages
            .iter()
            .find(|m| m.account == account && m.key == key)
            .map(Fact::of_thread),
        SnapshotRow::Flat(_) => None,
    })
}

impl Found<'_> {
    /// The newest message: what Open, Reply and Forward act on, whatever its kind.
    fn latest(&self) -> &Fact<'_> {
        &self.members[0]
    }

    fn reach(&self, action: RowAction) -> Vec<&Fact<'_>> {
        if !self.conversation {
            return self.members.iter().collect();
        }
        let members: Vec<Member> = self.members.iter().map(Fact::member).collect();
        conversation_reach(action, &members)
            .into_iter()
            .map(|at| &self.members[at])
            .collect()
    }

    /// The read toggle this row offers: Mark read while anything it reaches is unread.
    fn read_action(&self) -> RowAction {
        if self.reach(RowAction::MarkRead).iter().any(|m| m.unread) {
            RowAction::MarkRead
        } else {
            RowAction::MarkUnread
        }
    }

    /// The flag toggle this row offers: Unflag while anything on it is flagged.
    fn flag_action(&self) -> RowAction {
        if self.members.iter().any(|m| m.flagged) {
            RowAction::Unflag
        } else {
            RowAction::Flag
        }
    }

    /// The messages a move to `destination` takes, by the rule the write uses: a
    /// conversation's Sent copies and drafts stay ([`stays_put`](crate::stays_put)), and a
    /// message already there has nowhere to go.
    pub(crate) fn moving(&self, destination: Option<&MailboxId>) -> Vec<&Fact<'_>> {
        let kept = self.places.map_or(&[][..], |p| p.kept.as_slice());
        self.members
            .iter()
            .filter(|m| {
                let folders = m.folders.iter().map(String::as_str);
                let draft = m.kind == MessageKind::Draft;
                moves(self.conversation, draft, folders, kept, destination)
            })
            .collect()
    }

    /// Whether a move to the account's folder `place` (Archive, Trash) takes anything.
    fn moves_to(&self, place: impl Fn(&AccountPlaces) -> Option<&MailboxId>) -> bool {
        self.places
            .and_then(place)
            .is_some_and(|folder| !self.moving(Some(folder)).is_empty())
    }

    /// What Delete does here, and whether it takes anything. It moves to Trash; only what is
    /// in Trash already, or on an account with no Trash, it deletes for good. So nothing is
    /// lost by one click outside Trash, and Trash itself can still be emptied.
    fn delete(&self) -> (RowAction, bool) {
        // Folders not known yet (no Inbox found) say nothing about a Trash being absent.
        let Some(places) = self.places.filter(|p| p.inbox.is_some()) else {
            return (RowAction::Delete, false);
        };
        let taken = !self.moving(None).is_empty();
        match places.trash.as_ref() {
            None => (RowAction::PermanentlyDelete, taken),
            Some(trash) if !self.moving(Some(trash)).is_empty() => (RowAction::Delete, true),
            Some(_) if taken => (RowAction::PermanentlyDelete, true),
            Some(_) => (RowAction::Delete, false),
        }
    }

    /// The one message a report is about: the row's own message, or a conversation's newest
    /// received one.
    fn report_target(&self) -> Option<&Fact<'_>> {
        if self.conversation {
            self.members
                .iter()
                .find(|m| m.kind == MessageKind::Received)
        } else {
            self.members.first()
        }
    }
}

/// The item for `action`, acting on `target` when it is about one message.
fn item(action: RowAction, enabled: bool, target: Option<&Fact<'_>>) -> RowMenuItem {
    RowMenuItem {
        action,
        enabled,
        target: target.map(Fact::message),
        submenu: None,
    }
}

/// One row's own menu.
fn one_row(row: &Found<'_>, desktop: bool, offers: AccountOffers<'_>) -> Vec<Vec<RowMenuItem>> {
    let latest = row.latest();
    // An item that writes acts on the row's message when the row *is* one message, and on the
    // rows otherwise, where the core works out the members at write time.
    let own = (!row.conversation).then_some(latest);

    let mut open = vec![item(RowAction::Open, true, Some(latest))];
    if desktop {
        open.push(item(RowAction::OpenInWindow, true, Some(latest)));
    }

    let answerable = latest.kind != MessageKind::Draft;
    let respond = [RowAction::Reply, RowAction::ReplyAll, RowAction::Forward]
        .map(|action| item(action, answerable, Some(latest)))
        .to_vec();

    let read = row.read_action();
    let flag = row.flag_action();
    let flag_target = match flag {
        RowAction::Flag if row.conversation => row.reach(flag).first().copied(),
        _ => own,
    };
    let mut state = vec![
        item(read, !row.reach(read).is_empty(), own),
        item(flag, !row.reach(flag).is_empty(), flag_target),
    ];
    if let Some(listed) = (offers.labels)(latest.account) {
        let carried = row.members.iter().map(|member| member.labels);
        state.push(labels_item(
            latest.account,
            &listed,
            carried,
            own.map(Fact::message),
        ));
    }

    let report = report_item(row);

    let filing = vec![
        move_item(&[row], offers, own.map(Fact::message)),
        item(
            RowAction::Archive,
            row.moves_to(|p| p.archive.as_ref()),
            own,
        ),
        {
            let (delete, enabled) = row.delete();
            item(delete, enabled, own)
        },
    ];
    let mut menu = vec![open, respond, state, vec![report], filing];
    if let Some(rule) = rule_item(row, offers.rules) {
        menu.push(vec![rule]);
    }
    menu
}

/// Create rule, about the message a rule is made from: the row's own, or a conversation's newest
/// received one. Left out where the message's account offers no rules; disabled where nothing
/// received is there to make one from (a draft or a Sent copy names the owner as its sender).
fn rule_item(row: &Found<'_>, offers_rules: &dyn Fn(&str) -> bool) -> Option<RowMenuItem> {
    let target = row.report_target().or_else(|| row.members.first())?;
    offers_rules(target.account).then(|| {
        let received = target.kind == MessageKind::Received;
        item(RowAction::CreateRule, received, Some(target))
    })
}

/// Report as junk, or as not junk once the message it is about is in Junk.
fn report_item(row: &Found<'_>) -> RowMenuItem {
    let target = row.report_target();
    let junk = row.places.and_then(|p| p.junk.as_ref());
    let in_junk = target.is_some_and(|m| junk.is_some_and(|folder| m.filed_in(folder)));
    if in_junk {
        let inbox = row.places.and_then(|p| p.inbox.as_ref());
        item(RowAction::MarkAsNotSpam, inbox.is_some(), target)
    } else {
        let received = target.is_some_and(|m| m.kind == MessageKind::Received);
        item(RowAction::MarkAsSpam, received && junk.is_some(), target)
    }
}

/// The menu over several rows: the batch actions, labelled as the selection bar labels them
/// (`docs/list-selection.md`, rule 5), acting on every row.
fn many_rows(rows: &[Found<'_>], offers: AccountOffers<'_>) -> Vec<Vec<RowMenuItem>> {
    let any = |test: &dyn Fn(&Found<'_>) -> bool| rows.iter().any(test);
    let read = if any(&|row| row.read_action() == RowAction::MarkRead) {
        RowAction::MarkRead
    } else {
        RowAction::MarkUnread
    };
    let flag = if any(&|row| row.flag_action() == RowAction::Flag) {
        RowAction::Flag
    } else {
        RowAction::Unflag
    };
    let mut state = vec![
        item(read, any(&|row| !row.reach(read).is_empty()), None),
        item(flag, any(&|row| !row.reach(flag).is_empty()), None),
    ];
    // Labels, like moving to a named folder, stay within one account: each account has its own.
    let account = rows[0].latest().account;
    let one_account = rows.iter().all(|row| row.latest().account == account);
    if let Some(listed) = (offers.labels)(account).filter(|_| one_account) {
        let carried = rows
            .iter()
            .flat_map(|row| &row.members)
            .map(|member| member.labels);
        state.push(labels_item(account, &listed, carried, None));
    }

    let mut filing = Vec::new();
    // Moving to a named folder stays within one account (`docs/folder-pane.md`, rule 24).
    if one_account {
        filing.push(move_item(&rows.iter().collect::<Vec<_>>(), offers, None));
    }
    filing.push(item(
        RowAction::Archive,
        any(&|row| row.moves_to(|p| p.archive.as_ref())),
        None,
    ));
    // Delete goes to Trash while anything selected can; only a selection that is all in Trash
    // already (or on accounts with none) deletes for good.
    let deletes: Vec<(RowAction, bool)> = rows.iter().map(Found::delete).collect();
    let delete = if deletes
        .iter()
        .all(|(action, _)| *action == RowAction::PermanentlyDelete)
    {
        RowAction::PermanentlyDelete
    } else {
        RowAction::Delete
    };
    let enabled = deletes
        .iter()
        .any(|&(action, enabled)| action == delete && enabled);
    filing.push(item(delete, enabled, None));
    vec![state, filing]
}

#[cfg(all(test, feature = "engine"))]
#[path = "row_menu_tests.rs"]
pub(crate) mod tests;

#[cfg(all(test, feature = "engine"))]
#[path = "row_menu_move_tests.rs"]
mod move_tests;

#[cfg(test)]
#[path = "row_menu_listed_tests.rs"]
mod listed_tests;

#[cfg(all(test, feature = "engine"))]
#[path = "row_menu_labels_tests.rs"]
mod label_tests;
