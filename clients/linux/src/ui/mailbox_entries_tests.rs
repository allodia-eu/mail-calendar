//! The flat model's rules, which need no display: what entries a snapshot has, and which of them
//! an edit leaves alone.

use std::collections::HashSet;

use mailcal_bindings::{MailboxListSnapshot, SnapshotRow};

use super::{Edit, Entry, FooterData, Kind, diff, edits, flatten};
use crate::ui::{
    mailbox::{
        ThreadKey,
        thread_tests::{flat, message, snapshot, thread},
    },
    timestamps::MailClock,
};

fn clock() -> MailClock {
    MailClock::new("UTC", true)
}

fn footer(fetching: bool) -> FooterData {
    FooterData {
        account: "fixture".to_owned(),
        folder: "inbox".to_owned(),
        months: 3,
        can_fetch_older: true,
        fetching,
    }
}

fn entries(
    snapshot: &MailboxListSnapshot,
    expanded: &HashSet<ThreadKey>,
    footer: Option<FooterData>,
) -> Vec<Entry> {
    flatten(snapshot, expanded, &clock(), footer).entries
}

fn keys(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.key.as_str()).collect()
}

fn flats(names: &[&str]) -> MailboxListSnapshot {
    snapshot(
        names
            .iter()
            .map(|name| flat(name, "a@example.test", true))
            .collect(),
    )
}

fn conversation() -> SnapshotRow {
    SnapshotRow::Thread {
        row: thread(
            "Planning",
            vec![
                message("new", "Anna", "Latest", true, false),
                message("old", "Bram", "First", false, false),
            ],
        ),
    }
}

fn is_untouched(edit: &Edit) -> bool {
    edit.removed == 0 && edit.added == 0 && edit.redraw.is_empty()
}

#[test]
fn a_folded_conversation_is_its_header_alone_and_an_open_one_is_followed_by_its_messages() {
    let list = snapshot(vec![conversation(), flat("Receipt", "shop", false)]);
    let folded = flatten(&list, &HashSet::new(), &clock(), None);
    assert_eq!(keys(&folded.entries).len(), 2);
    assert_eq!(folded.owners, vec![0, 1]);

    let SnapshotRow::Thread { row } = &list.rows[0] else {
        unreachable!("the fixture is a conversation")
    };
    let open: HashSet<ThreadKey> = [ThreadKey::of(row)].into();
    let opened = flatten(&list, &open, &clock(), None);
    assert!(matches!(
        opened.entries[0].kind,
        Kind::Conversation { expanded: true, .. }
    ));
    assert!(matches!(opened.entries[1].kind, Kind::Member { .. }));
    assert!(matches!(opened.entries[2].kind, Kind::Member { .. }));
    assert!(matches!(opened.entries[3].kind, Kind::Message { .. }));
    assert_eq!(
        opened.owners,
        vec![0, 0, 0, 1],
        "a message listed in a conversation belongs to the conversation's row"
    );
}

#[test]
fn the_footer_is_the_last_entry_and_belongs_to_no_row() {
    let flattened = flatten(
        &flats(&["a", "b"]),
        &HashSet::new(),
        &clock(),
        Some(footer(false)),
    );
    assert!(matches!(
        flattened.entries.last().map(|entry| &entry.kind),
        Some(Kind::Footer(_))
    ));
    assert_eq!(flattened.owners, vec![0, 1, 2], "past the last row");
}

#[test]
fn an_unchanged_snapshot_edits_nothing() {
    let list = flats(&["a", "b", "c"]);
    let before = entries(&list, &HashSet::new(), Some(footer(false)));
    assert!(is_untouched(&diff(&before, &before.clone())));
}

#[test]
fn a_page_appended_before_the_footer_touches_none_of_the_rows_above() {
    let before = entries(&flats(&["a", "b"]), &HashSet::new(), Some(footer(false)));
    let after = entries(
        &flats(&["a", "b", "c", "d"]),
        &HashSet::new(),
        Some(footer(false)),
    );
    assert_eq!(
        diff(&before, &after),
        Edit {
            position: 2,
            removed: 0,
            added: 2,
            redraw: Vec::new(),
        }
    );
}

#[test]
fn mail_arriving_at_the_top_is_one_insert_and_leaves_the_rows_below_alone() {
    let before = entries(&flats(&["a", "b"]), &HashSet::new(), None);
    let after = entries(&flats(&["new", "a", "b"]), &HashSet::new(), None);
    assert_eq!(
        diff(&before, &after),
        Edit {
            position: 0,
            removed: 0,
            added: 1,
            redraw: Vec::new(),
        }
    );
}

#[test]
fn an_archived_row_is_one_removal() {
    let before = entries(&flats(&["a", "b", "c"]), &HashSet::new(), None);
    let after = entries(&flats(&["a", "c"]), &HashSet::new(), None);
    assert_eq!(
        diff(&before, &after),
        Edit {
            position: 1,
            removed: 1,
            added: 0,
            redraw: Vec::new(),
        }
    );
}

#[test]
fn a_row_that_was_read_is_redrawn_where_it_stands_and_nothing_else_is() {
    let before = entries(
        &snapshot(vec![
            flat("a", "x", true),
            flat("b", "y", true),
            flat("c", "z", true),
        ]),
        &HashSet::new(),
        None,
    );
    let after = entries(
        &snapshot(vec![
            flat("a", "x", true),
            flat("b", "y", false),
            flat("c", "z", true),
        ]),
        &HashSet::new(),
        None,
    );
    assert_eq!(
        diff(&before, &after),
        Edit {
            position: 3,
            removed: 0,
            added: 0,
            redraw: vec![1],
        },
        "a splice would reset what the scroller holds for no reason"
    );
}

#[test]
fn a_row_that_moved_is_spliced_with_what_lies_between() {
    let before = entries(&flats(&["a", "b", "c", "d"]), &HashSet::new(), None);
    let after = entries(&flats(&["a", "c", "b", "d"]), &HashSet::new(), None);
    let edit = diff(&before, &after);
    assert_eq!((edit.position, edit.removed, edit.added), (1, 2, 2));
    assert!(edit.redraw.is_empty(), "the ends are untouched");
}

/// New mail on a full page takes the last row off as well: two edits, and the rows between keep
/// their place. One that changed on the way is redrawn.
#[test]
fn a_fed_list_is_edited_in_each_place_it_changed() {
    let before = entries(&flats(&["a", "b", "c", "d"]), &HashSet::new(), None);
    let mut after = entries(&flats(&["new", "a", "c", "e"]), &HashSet::new(), None);
    let Kind::Message { row, .. } = &mut after[2].kind else {
        unreachable!()
    };
    row.flagged = true;
    let edit = |position, removed, added, redraw| Edit {
        position,
        removed,
        added,
        redraw,
    };
    assert_eq!(
        edits(&before, &after),
        [
            edit(0, 0, 1, vec![]),
            edit(2, 1, 0, vec![2]),
            edit(3, 1, 1, vec![]),
        ]
    );
    assert!(
        edits(&after, &after)
            .iter()
            .all(|edit| edit.removed + edit.added + edit.redraw.len() == 0)
    );
    let moved = entries(&flats(&["b", "a", "c", "d"]), &HashSet::new(), None);
    assert_eq!(edits(&before, &moved), [diff(&before, &moved)]);
    assert_eq!(edits(&[], &before), [edit(0, 0, 4, vec![])]);
}

#[test]
fn another_folder_replaces_the_list() {
    let before = entries(&flats(&["a", "b"]), &HashSet::new(), None);
    let after = entries(&flats(&["x", "y", "z"]), &HashSet::new(), None);
    let edit = diff(&before, &after);
    assert_eq!((edit.position, edit.removed, edit.added), (0, 2, 3));
}

#[test]
fn opening_a_conversation_inserts_its_messages_under_it_and_redraws_its_chevron() {
    let list = snapshot(vec![conversation(), flat("Receipt", "shop", false)]);
    let SnapshotRow::Thread { row } = &list.rows[0] else {
        unreachable!("the fixture is a conversation")
    };
    let folded = entries(&list, &HashSet::new(), None);
    let open: HashSet<ThreadKey> = [ThreadKey::of(row)].into();
    let opened = entries(&list, &open, None);

    assert_eq!(
        diff(&folded, &opened),
        Edit {
            position: 1,
            removed: 0,
            added: 2,
            redraw: vec![0],
        }
    );
    assert_eq!(
        diff(&opened, &folded),
        Edit {
            position: 1,
            removed: 2,
            added: 0,
            redraw: vec![0],
        },
        "folding it takes them out again"
    );
}

#[test]
fn a_changed_clock_or_footer_redraws_the_rows_that_show_it() {
    let list = flats(&["a", "b"]);
    let utc = flatten(&list, &HashSet::new(), &MailClock::new("UTC", true), None).entries;
    let amsterdam = flatten(
        &list,
        &HashSet::new(),
        &MailClock::new("Europe/Amsterdam", true),
        None,
    )
    .entries;
    assert_eq!(diff(&utc, &amsterdam).redraw, vec![0, 1]);

    let idle = entries(&list, &HashSet::new(), Some(footer(false)));
    let busy = entries(&list, &HashSet::new(), Some(footer(true)));
    assert_eq!(
        diff(&idle, &busy).redraw,
        vec![2],
        "a fetch that starts redraws the footer's button"
    );
}

#[test]
fn a_list_of_many_thousand_rows_is_diffed_in_one_pass() {
    let names: Vec<String> = (0..20_000).map(|index| format!("row {index}")).collect();
    let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
    let before = entries(&flats(&borrowed), &HashSet::new(), None);
    let mut grown = borrowed.clone();
    grown.extend(["more 1", "more 2"]);
    let after = entries(&flats(&grown), &HashSet::new(), None);
    assert_eq!(
        diff(&before, &after),
        Edit {
            position: 20_000,
            removed: 0,
            added: 2,
            redraw: Vec::new(),
        }
    );
}
