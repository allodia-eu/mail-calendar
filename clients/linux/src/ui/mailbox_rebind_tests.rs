//! What a row does when the list binds it to another entry: it draws into the widgets it has,
//! and builds none.
//!
//! Called from [`super::tests`] for the reason [`super::thread_tests`] gives: the crate
//! initialises GTK exactly once.

use std::{collections::HashSet, rc::Rc, time::Instant};

use adw::prelude::*;
use mailcal_bindings::{MailboxListSnapshot, SnapshotRow};

use super::thread_tests::{flat, pump_until, snapshot, spin};
use crate::ui::{AppInput, mailbox_list::MessageList, mailbox_row::Row, timestamps::MailClock};

pub(super) fn run() {
    if std::env::var_os("MAILCAL_BENCH").is_some() {
        folder_switch_cost();
    }
    a_rebound_row_keeps_its_widgets_and_shows_the_new_entry();
}

fn folder(name: &str, rows: usize, flagged: bool) -> MailboxListSnapshot {
    let rows = (0..rows)
        .map(|index| {
            let mut row = flat(
                &format!("{name} {index}"),
                &format!("{name} sender"),
                index % 2 == 0,
            );
            if let SnapshotRow::Flat { row } = &mut row {
                row.flagged = flagged;
                row.has_attachment = flagged;
                row.avatar.initials = name[..1].to_uppercase();
            }
            row
        })
        .collect::<Vec<_>>();
    MailboxListSnapshot {
        selected: Some(name.to_owned()),
        ..snapshot(rows)
    }
}

/// Every widget under `root`, by identity.
fn descendants(root: &gtk::Widget) -> HashSet<gtk::Widget> {
    let mut found = HashSet::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        let mut child = widget.first_child();
        while let Some(next) = child {
            stack.push(next.clone());
            child = next.next_sibling();
        }
        found.insert(widget);
    }
    found
}

fn a_rebound_row_keeps_its_widgets_and_shows_the_new_entry() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = HashSet::new();
    let (window, _scroll) = super::thread_tests::present(&list, 600);
    list.render(&folder("inbox", 200, false), &none, &clock);
    pump_until(|| list.realised().len() > 5);
    spin(300);
    let row = list.realised().into_iter().next().expect("a row in view");
    let before = descendants(row.widget().upcast_ref());

    list.render(&folder("sent", 200, true), &none, &clock);
    spin(300);
    let after = descendants(row.widget().upcast_ref());
    assert_eq!(
        before, after,
        "binding the row to another entry built or dropped widgets"
    );
    let shown = super::tests::rendered_labels(row.widget().upcast_ref()).join(" ");
    assert!(
        shown.contains("sent"),
        "the row shows the new entry: {shown}"
    );
    // The list item is what a screen reader lands on, and it takes no name from its child: the
    // row names it, and names it again when it is reused.
    let label = row.item().accessible_label();
    assert!(
        label.starts_with("sent "),
        "the list item is named after the entry it now shows: {label:?}"
    );
    assert_eq!(row.item().accessible_description(), "sent sender");
    window.destroy();
}

/// Prints how long the list takes to show another folder's rows, for a before and after.
fn folder_switch_cost() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = HashSet::new();
    let (window, _scroll) = super::thread_tests::present(&list, 900);
    let (inbox, sent) = (folder("inbox", 3000, false), folder("sent", 3000, true));
    list.render(&inbox, &none, &clock);
    pump_until(|| list.realised().len() > 5);
    spin(300);
    let rounds = 20;
    let mut millis = Vec::new();
    for round in 0..rounds {
        let (next, word) = if round % 2 == 0 {
            (&sent, "sent")
        } else {
            (&inbox, "inbox")
        };
        let started = Instant::now();
        list.render(next, &none, &clock);
        pump_until(|| {
            list.realised()
                .iter()
                .all(|row| row.entry().is_some_and(|entry| entry.key.contains(word)))
        });
        millis.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let rows = list.realised().len();
    millis.sort_by(f64::total_cmp);
    eprintln!(
        "BENCH folder switch, {rows} realised rows: median {:.1} ms, min {:.1} ms, max {:.1} ms",
        millis[millis.len() / 2],
        millis[0],
        millis[millis.len() - 1]
    );
    let _: Option<Rc<Row>> = None;
    window.destroy();
}
