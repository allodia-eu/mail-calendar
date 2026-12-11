//! The keyboard moves the selection the model holds (`docs/list-selection.md`, rule 1).
//!
//! `run` is called from [`super::tests`] for the reason [`super::thread_tests`] gives: the crate
//! initialises GTK exactly once.

use std::collections::HashSet;

use adw::prelude::*;
use mailcal_bindings::SnapshotRow;

use super::{
    ThreadKey,
    thread_tests::{flat, message, rendered, reported, snapshot, thread},
};
use crate::ui::{
    mailbox_cursor::{Go, landing},
    mailbox_entries::flatten,
    timestamps::MailClock,
};

/// Every case here that needs a display.
pub(super) fn run() {
    a_plain_arrow_selects_and_opens_the_row_it_lands_on();
    shift_arrow_extends_from_the_anchor_and_opens_nothing();
    an_arrow_inside_a_conversation_opens_the_message_and_selects_the_conversation();
    quick_moves_open_only_the_row_they_come_to_rest_on();
    a_page_key_moves_the_selection_by_a_viewport();
    enter_on_a_focused_row_selects_it_as_a_click_does();
    a_selection_gtk_moves_by_itself_is_put_back_at_once();
    super::thread_tests::close_presented();
}

fn entries(
    rows: Vec<SnapshotRow>,
    expanded: &[ThreadKey],
) -> Vec<crate::ui::mailbox_entries::Entry> {
    let expanded: HashSet<ThreadKey> = expanded.iter().cloned().collect();
    flatten(
        &snapshot(rows),
        &expanded,
        &MailClock::new("UTC", true),
        None,
    )
    .entries
}

#[test]
fn the_cursor_steps_to_the_next_row_and_stops_at_the_ends() {
    let rows = entries(vec![flat("a", "x", false), flat("b", "x", false)], &[]);
    assert_eq!(landing(&rows, Some(0), Go::Step(1)), Some(1));
    assert_eq!(landing(&rows, Some(1), Go::Step(1)), None);
    assert_eq!(landing(&rows, Some(0), Go::Step(-1)), None);
    assert_eq!(landing(&rows, None, Go::Step(1)), Some(0));
    assert_eq!(landing(&rows, None, Go::Step(-1)), Some(1));
    assert_eq!(landing(&rows, Some(0), Go::Last), Some(1));
    assert_eq!(landing(&rows, Some(1), Go::First), Some(0));
    assert_eq!(landing(&[], None, Go::First), None);
}

/// Three flat rows with the second one focused, as a click on it leaves the list.
fn three_rows_at_the_second() -> (
    crate::ui::mailbox_list::MessageList,
    relm4::Sender<crate::ui::AppInput>,
    relm4::Receiver<crate::ui::AppInput>,
) {
    let rows = snapshot(vec![
        flat("one", "Anna", false),
        flat("two", "Bram", false),
        flat("three", "Cees", false),
    ]);
    let (list, sender, receiver) = rendered(&rows, &[]);
    list.draw_selected(&[1]);
    focus(&list, 1);
    // What the setup itself reported.
    reported(&sender, &receiver);
    (list, sender, receiver)
}

fn a_plain_arrow_selects_and_opens_the_row_it_lands_on() {
    let (list, sender, receiver) = three_rows_at_the_second();
    let cursor = list.cursor();
    assert!(cursor.go(Go::Step(1), false, &sender));
    super::thread_tests::spin(300);
    assert_eq!(
        reported(&sender, &receiver),
        ["select 2 Replace", "open three"],
        "Down tells the model what a click on the next row does"
    );
    assert!(cursor.go(Go::Step(-1), false, &sender));
    super::thread_tests::spin(300);
    assert_eq!(
        reported(&sender, &receiver),
        ["select 1 Replace", "open two"],
    );
    assert!(cursor.go(Go::First, false, &sender));
    super::thread_tests::spin(300);
    assert_eq!(
        reported(&sender, &receiver),
        ["select 0 Replace", "open one"],
    );
    assert!(
        !cursor.go(Go::Step(-1), false, &sender),
        "nowhere above the first"
    );
    assert!(
        reported(&sender, &receiver).is_empty(),
        "no move, no message"
    );
}

fn shift_arrow_extends_from_the_anchor_and_opens_nothing() {
    let (list, sender, receiver) = three_rows_at_the_second();
    assert!(list.cursor().go(Go::Step(1), true, &sender));
    assert_eq!(
        reported(&sender, &receiver),
        ["select 2 Range"],
        "a range is not a message to read"
    );
}

fn an_arrow_inside_a_conversation_opens_the_message_and_selects_the_conversation() {
    let rows = snapshot(vec![SnapshotRow::Thread {
        row: thread(
            "Venue",
            vec![
                message("newest", "Anna", "Preview", false, false),
                message("older", "Bram", "Preview", false, false),
            ],
        ),
    }]);
    let key = match &rows.rows[0] {
        SnapshotRow::Thread { row } => ThreadKey::of(row),
        SnapshotRow::Flat { .. } => unreachable!(),
    };
    let (list, sender, receiver) = rendered(&rows, &[key]);
    list.draw_selected(&[0]);
    focus(&list, 0);
    reported(&sender, &receiver);
    assert!(list.cursor().go(Go::Step(2), false, &sender));
    super::thread_tests::spin(300);
    assert_eq!(
        reported(&sender, &receiver),
        ["open older"],
        "a message listed in a conversation is opened, and selects nothing of its own"
    );
}

/// Puts the keyboard focus on the row at `position`, as a click on it does.
fn focus(list: &crate::ui::mailbox_list::MessageList, position: u32) {
    list.widget()
        .scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
    super::thread_tests::spin(50);
}

/// A key held down walks the list a row at a time: each row is selected as it is reached, and
/// the message of the one it rests on is opened, once.
fn quick_moves_open_only_the_row_they_come_to_rest_on() {
    let rows = snapshot(vec![
        flat("one", "Anna", false),
        flat("two", "Bram", false),
        flat("three", "Cees", false),
        flat("four", "Dirk", false),
    ]);
    let (list, sender, receiver) = rendered(&rows, &[]);
    focus(&list, 0);
    reported(&sender, &receiver);
    let cursor = list.cursor();
    for _ in 0..3 {
        assert!(cursor.go(Go::Step(1), false, &sender));
    }
    super::thread_tests::spin(400);
    assert_eq!(
        reported(&sender, &receiver),
        [
            "select 1 Replace",
            "select 2 Replace",
            "select 3 Replace",
            "open four"
        ],
        "the lead moves with each press, and only the last row opens"
    );
}

fn a_page_key_moves_the_selection_by_a_viewport() {
    let (list, sender, receiver) = three_rows_at_the_second();
    let cursor = list.cursor();
    assert!(cursor.page() >= 1);
    assert!(cursor.go(Go::Step(cursor.page()), false, &sender));
    super::thread_tests::spin(300);
    assert_eq!(
        reported(&sender, &receiver),
        ["select 2 Replace", "open three"],
        "a page past the end lands on the last row"
    );
    assert!(cursor.go(Go::Step(-cursor.page()), true, &sender));
    assert_eq!(reported(&sender, &receiver), ["select 0 Range"]);
}

fn enter_on_a_focused_row_selects_it_as_a_click_does() {
    let (list, sender, receiver) = three_rows_at_the_second();
    list.widget().emit_by_name::<()>("activate", &[&2_u32]);
    assert_eq!(
        reported(&sender, &receiver),
        ["select 2 Replace", "open three"]
    );
}

/// Single-click activation selects the row under the pointer on every hover: putting the drawn
/// selection back has to happen before the next frame, not after a render, or the list flickers.
fn a_selection_gtk_moves_by_itself_is_put_back_at_once() {
    let (list, sender, receiver) = three_rows_at_the_second();
    list.selection().select_item(2, true);
    let selected = list.selection().selection();
    assert_eq!(
        (selected.size(), selected.minimum()),
        (1, 1),
        "the drawn selection is back before the call returns"
    );
    assert!(
        reported(&sender, &receiver).is_empty(),
        "and nothing waits for a render to correct it"
    );
}
