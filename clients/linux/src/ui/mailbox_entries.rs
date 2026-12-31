//! The message list as one flat run of display rows, and the smallest edit between two runs.
//!
//! A `GtkListView` shows a `GListModel`, so a conversation cannot hold its messages inside itself
//! the way an expander row did: an open conversation is its header followed by one entry per
//! message, and a folded one is the header alone. The footer that offers older mail is the last
//! entry, so it scrolls with the rows.
//!
//! Everything here is pure, so the rules a scroller depends on are testable without a display:
//! which entries exist, and which of them [`diff`] leaves alone.

use std::collections::HashSet;

use mailcal_bindings::{MailboxListSnapshot, SelectedRow, SnapshotRow, ThreadRow};

use super::{
    mailbox::ThreadKey,
    mailbox_display::{DisplayMessage, DisplayRow, flat_display, message_display, thread_display},
    model::OpenedMessage,
    timestamps::MailClock,
};

/// What opening a message row does, and what the row stands for when it is picked or dragged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MessageTarget {
    pub(super) opened: OpenedMessage,
    /// Whether opening it resumes it in a composer.
    pub(super) draft: bool,
    pub(super) selected: SelectedRow,
}

/// The notice that older mail is on the server, as the footer draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FooterData {
    pub(super) account: String,
    pub(super) folder: String,
    pub(super) months: u32,
    pub(super) can_fetch_older: bool,
    pub(super) fetching: bool,
}

impl FooterData {
    pub(super) fn of(more: &mailcal_bindings::MoreOnServer) -> Self {
        Self {
            account: more.account.clone(),
            folder: more.folder.clone(),
            months: more.months,
            can_fetch_older: more.can_fetch_older,
            fetching: more.fetching,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A single message of the flat list.
    Message {
        row: DisplayRow,
        target: MessageTarget,
    },
    /// A conversation's header; `expanded` is whether its messages follow it.
    Conversation {
        row: DisplayRow,
        thread: ThreadKey,
        expanded: bool,
    },
    /// One message of an expanded conversation.
    Member {
        message: DisplayMessage,
        target: MessageTarget,
        clock: MailClock,
    },
    Footer(FooterData),
}

/// One row of the list. Equal entries draw identically, so an entry that is equal to the one it
/// replaces needs no redraw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    /// What makes this the same row across two snapshots.
    pub(super) key: String,
    pub(super) kind: Kind,
}

impl Entry {
    /// What opening this row sends: the message, or the conversation onto its newest message.
    /// The footer opens nothing.
    pub(super) fn open_input(&self) -> Option<super::AppInput> {
        match &self.kind {
            Kind::Message { target, .. } | Kind::Member { target, .. } => {
                Some(super::AppInput::OpenListedMessage {
                    message: Box::new(target.opened.clone()),
                    draft: target.draft,
                })
            }
            Kind::Conversation { thread, .. } => {
                Some(super::AppInput::OpenConversation(thread.clone()))
            }
            Kind::Footer(_) => None,
        }
    }
}

/// The entries of a snapshot, and for each the snapshot row it belongs to (the footer belongs to
/// none, and is given the row count).
pub(super) struct Flattened {
    pub(super) entries: Vec<Entry>,
    pub(super) owners: Vec<usize>,
}

pub(super) fn flatten(
    snapshot: &MailboxListSnapshot,
    expanded: &HashSet<ThreadKey>,
    clock: &MailClock,
    footer: Option<FooterData>,
) -> Flattened {
    let mut entries = Vec::with_capacity(snapshot.rows.len() + 1);
    let mut owners = Vec::with_capacity(snapshot.rows.len() + 1);
    for (index, row) in snapshot.rows.iter().enumerate() {
        match row {
            SnapshotRow::Flat { row } => {
                let display = flat_display(row, clock);
                let target = MessageTarget {
                    opened: OpenedMessage::from_row(&SnapshotRow::Flat { row: row.clone() }),
                    draft: row.draft,
                    selected: SelectedRow::Message {
                        account: row.account.clone(),
                        key: row.key.clone(),
                    },
                };
                entries.push(Entry {
                    key: display.key.clone(),
                    kind: Kind::Message {
                        row: display,
                        target,
                    },
                });
                owners.push(index);
            }
            SnapshotRow::Thread { row } => {
                let thread = ThreadKey::of(row);
                let open = expanded.contains(&thread);
                let display = thread_display(row, clock);
                let key = display.key.clone();
                entries.push(Entry {
                    key: key.clone(),
                    kind: Kind::Conversation {
                        row: display,
                        thread,
                        expanded: open,
                    },
                });
                owners.push(index);
                if open {
                    push_members(row, &key, clock, index, &mut entries, &mut owners);
                }
            }
        }
    }
    if let Some(footer) = footer {
        entries.push(Entry {
            key: "footer".to_owned(),
            kind: Kind::Footer(footer),
        });
        owners.push(snapshot.rows.len());
    }
    Flattened { entries, owners }
}

fn push_members(
    row: &ThreadRow,
    thread_key: &str,
    clock: &MailClock,
    owner: usize,
    entries: &mut Vec<Entry>,
    owners: &mut Vec<usize>,
) {
    for message in &row.messages {
        let target = MessageTarget {
            opened: OpenedMessage::from_member(row, message),
            draft: message.draft,
            selected: SelectedRow::Message {
                account: message.account.clone(),
                key: message.key.clone(),
            },
        };
        entries.push(Entry {
            // A separator no id carries, so no message of one conversation can be named as
            // another's.
            key: format!("{thread_key}\u{1f}{}", message.key),
            kind: Kind::Member {
                message: message_display(message),
                target,
                clock: clock.clone(),
            },
        });
        owners.push(owner);
    }
}

/// The edit that takes the model from one run of entries to the next.
///
/// Rows are matched by key, from both ends inward: what matches at the front or the back stays
/// exactly where it is, and only what lies between is spliced. That is the shape every change a
/// sync makes has: a page appended is an insert before the footer, mail arriving is an insert at
/// the top, an archive is a removal, a read flag is no splice at all. It costs one pass over
/// each run, however long they are.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Edit {
    /// Where the splice starts, in both runs.
    pub(super) position: usize,
    /// How many old entries it takes out.
    pub(super) removed: usize,
    /// How many new entries it puts in, from `position` in the new run.
    pub(super) added: usize,
    /// Positions in the **new** run of entries that kept their place and key but now draw
    /// differently.
    pub(super) redraw: Vec<usize>,
}

pub(super) fn diff(old: &[Entry], new: &[Entry]) -> Edit {
    let front = old
        .iter()
        .zip(new)
        .take_while(|(old, new)| old.key == new.key)
        .count();
    let back = old[front..]
        .iter()
        .rev()
        .zip(new[front..].iter().rev())
        .take_while(|(old, new)| old.key == new.key)
        .count();
    let redraw = (0..front)
        .chain(new.len() - back..new.len())
        .filter(|&position| {
            let old_position = if position < front {
                position
            } else {
                old.len() - (new.len() - position)
            };
            old[old_position] != new[position]
        })
        .collect();
    Edit {
        position: front,
        removed: old.len() - front - back,
        added: new.len() - front - back,
        redraw,
    }
}

/// As [`diff`], keeping every entry both runs hold where rows come and go in several places at
/// once: new mail on a full page of a fed list also takes the last row off, and [`diff`] would
/// replace all that lies between. Each edit counts in the list as those before it left it.
pub(super) fn edits(old: &[Entry], new: &[Entry]) -> Vec<Edit> {
    let keys = |run: &'_ [Entry]| -> HashSet<String> {
        run.iter().map(|entry| entry.key.clone()).collect()
    };
    let (was, is) = (keys(old), keys(new));
    let kept_of_old = old
        .iter()
        .map(|entry| &entry.key)
        .filter(|key| is.contains(*key));
    let kept_of_new = new
        .iter()
        .map(|entry| &entry.key)
        .filter(|key| was.contains(*key));
    if !kept_of_old.eq(kept_of_new) {
        // A row changed places among the others.
        return vec![diff(old, new)];
    }
    let mut edits = Vec::new();
    let (mut from, mut to) = (0, 0);
    while edits.is_empty() || from < old.len() || to < new.len() {
        let gone = old[from..]
            .iter()
            .take_while(|entry| !is.contains(&entry.key));
        let come = new[to..]
            .iter()
            .take_while(|entry| !was.contains(&entry.key));
        let mut edit = Edit {
            position: to,
            removed: gone.count(),
            added: come.count(),
            redraw: Vec::new(),
        };
        from += edit.removed;
        to += edit.added;
        while from < old.len() && to < new.len() && old[from].key == new[to].key {
            if old[from] != new[to] {
                edit.redraw.push(to);
            }
            from += 1;
            to += 1;
        }
        edits.push(edit);
    }
    edits
}

#[cfg(test)]
#[path = "mailbox_entries_tests.rs"]
mod tests;
