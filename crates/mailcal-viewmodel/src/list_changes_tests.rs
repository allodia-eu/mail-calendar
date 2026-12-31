//! Applying the changes to the first window gives the second, and says no more than it has to.

use engine_api::Importance;
use mailcal_rules::{FlatRow, MessageKind, SnapshotRow, ThreadMessage, ThreadRow};

use super::*;

fn message(key: &str) -> SnapshotRow {
    SnapshotRow::Flat(FlatRow {
        account: "a".to_owned(),
        key: key.to_owned(),
        subject: format!("Subject of {key}"),
        from: "Sender".to_owned(),
        from_address: "sender@test.local".to_owned(),
        avatar: mailcal_rules::Avatar::default(),
        date: "2026-01-02T03:04:05Z".to_owned(),
        unread: true,
        flagged: false,
        has_attachment: false,
        importance: Importance::Normal,
        preview: String::new(),
        kind: MessageKind::Received,
        folders: vec!["inbox".to_owned()],
        labels: mailcal_rules::RowLabels::default(),
    })
}

fn conversation(id: &str, size: u32) -> SnapshotRow {
    let messages = (0..size).rev().map(|n| ThreadMessage {
        account: "a".to_owned(),
        key: format!("{id}-{n}"),
        from: "Sender".to_owned(),
        from_address: "sender@test.local".to_owned(),
        avatar: mailcal_rules::Avatar::default(),
        date: "2026-01-02T03:04:05Z".to_owned(),
        preview: String::new(),
        unread: false,
        flagged: false,
        kind: MessageKind::Received,
        has_attachment: false,
        importance: Importance::Normal,
        folders: vec!["inbox".to_owned()],
        labels: mailcal_rules::RowLabels::default(),
    });
    SnapshotRow::Thread(ThreadRow {
        account: "a".to_owned(),
        thread_id: id.to_owned(),
        latest_key: format!("{id}-{}", size - 1),
        subject: format!("Subject of {id}"),
        latest_from: "Sender".to_owned(),
        latest_from_address: "sender@test.local".to_owned(),
        avatar: mailcal_rules::Avatar::default(),
        latest_date: "2026-01-02T03:04:05Z".to_owned(),
        message_count: size,
        unread_count: 0,
        flagged: false,
        has_attachment: false,
        importance: Importance::Normal,
        labels: mailcal_rules::RowLabels::default(),
        preview: String::new(),
        messages: messages.collect(),
    })
}

fn flagged(row: &SnapshotRow) -> SnapshotRow {
    let mut row = row.clone();
    match &mut row {
        SnapshotRow::Flat(row) => row.flagged = !row.flagged,
        SnapshotRow::Thread(row) => row.flagged = !row.flagged,
    }
    row
}

fn list() -> Vec<SnapshotRow> {
    vec![
        message("m1"),
        conversation("t1", 3),
        message("m2"),
        conversation("t2", 2),
        message("m3"),
    ]
}

fn applied(mut rows: Vec<SnapshotRow>, ops: &[RowOp]) -> Vec<SnapshotRow> {
    for op in ops {
        match op.clone() {
            RowOp::Remove { at } => drop(rows.remove(at)),
            RowOp::Insert { at, row } => rows.insert(at, row),
            RowOp::Replace { at, row } => rows[at] = row,
        }
    }
    rows
}

/// The ops from `before` to `after`, once they are seen to lead there.
fn ops(before: &[SnapshotRow], after: &[SnapshotRow]) -> Vec<RowOp> {
    let ops = row_ops(before, after);
    assert_eq!(applied(before.to_vec(), &ops), after);
    ops
}

#[test]
fn an_arrival_on_top_is_one_insertion() {
    let mut after = list();
    after.insert(0, message("new"));
    let row = message("new");
    assert_eq!(ops(&list(), &after), [RowOp::Insert { at: 0, row }]);
}

#[test]
fn a_changed_flag_replaces_the_row_where_it_is() {
    let mut after = list();
    after[3] = flagged(&after[3]);
    let row = after[3].clone();
    assert_eq!(ops(&list(), &after), [RowOp::Replace { at: 3, row }]);
}

/// The address, the folders and the labels past the shown ones stay in the core: a client that was
/// sent the row again for them would draw what it draws already.
#[test]
fn a_change_no_client_sees_is_no_op() {
    let mut after = list();
    for row in &mut after {
        match row {
            SnapshotRow::Flat(row) => {
                row.from_address = "other@test.local".to_owned();
                row.folders.push("archive".to_owned());
            }
            SnapshotRow::Thread(row) => {
                row.latest_from_address = "other@test.local".to_owned();
                row.messages[0].from_address = "other@test.local".to_owned();
                row.messages[0].folders.clear();
            }
        }
    }
    assert_eq!(row_ops(&list(), &after), []);
}

/// A reply to a single message makes it a conversation: another row, so a client that keeps one
/// view per kind of row never has to turn one into the other.
#[test]
fn a_message_that_becomes_a_conversation_is_taken_out_and_put_in() {
    let row = conversation("m2", 2);
    let mut after = list();
    after[2] = row.clone();
    assert_eq!(
        ops(&list(), &after),
        [RowOp::Remove { at: 2 }, RowOp::Insert { at: 2, row }]
    );
}

#[test]
fn a_removal_is_one_removal_and_no_change_is_no_op() {
    let mut after = list();
    after.remove(2);
    assert_eq!(ops(&list(), &after), [RowOp::Remove { at: 2 }]);
    assert_eq!(ops(&list(), &list()), []);
}

#[test]
fn a_conversation_that_moves_up_is_taken_out_and_put_on_top() {
    let mut after = list();
    after.remove(3);
    let row = conversation("t2", 3);
    after.insert(0, row.clone());
    let moved = [RowOp::Remove { at: 3 }, RowOp::Insert { at: 0, row }];
    assert_eq!(ops(&list(), &after), moved);
}

#[test]
fn a_message_and_a_conversation_of_one_name_are_two_rows_and_so_are_two_of_one_message() {
    let one = [message("x"), message("x"), message("y")];
    let other = [conversation("x", 1), message("y"), message("x")];
    ops(&one, &other);
    ops(&other, &one);
}

#[test]
fn changes_name_the_window_they_apply_to_and_the_one_they_make() {
    let window = |revision, rows| Window { revision, rows };
    let changes = window(4, list()).changes_to(&window(7, Vec::new()));
    assert_eq!((changes.base, changes.revision), (4, 7));
    assert_eq!(changes.ops.len(), list().len());
}

#[test]
fn forty_rounds_of_random_edits_each_lead_to_the_next_list() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % limit as u64).expect("a small number")
    };
    let mut rows = list();
    for round in 0..40 {
        let before = rows.clone();
        for edit in 0..=below(8) {
            let at = below(rows.len() + 1);
            let key = format!("{round}-{edit}");
            match below(5) {
                0 if at < rows.len() => drop(rows.remove(at)),
                1 if at < rows.len() => rows[at] = flagged(&rows[at]),
                2 if at < rows.len() => {
                    let moved = rows.remove(at);
                    rows.insert(below(rows.len() + 1), moved);
                }
                3 => rows.insert(at, conversation(&key, 2)),
                _ => rows.insert(at, message(&key)),
            }
        }
        ops(&before, &rows);
    }
}
