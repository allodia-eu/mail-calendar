//! What a sync, a new page and a change of folder do to the list's model: which items they
//! touch, which they leave as the very objects they were, and what a long list costs.
//!
//! Functions rather than `#[test]`s, called from [`super::tests`], for the reason
//! [`super::thread_tests`] gives: the crate initialises GTK exactly once.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::MailboxListSnapshot;

use super::thread_tests::{
    flat, present, pump_until, rendered, row_at, row_showing, shown, snapshot, spin,
};
use crate::ui::{
    AppInput,
    mailbox_list::{ListIdentity, MessageList},
    mailbox_row::Row,
    timestamps::MailClock,
};

/// Every position in the model's store, as the object it holds.
fn items(list: &MessageList) -> Vec<gtk::glib::Object> {
    (0..list.store().n_items())
        .filter_map(|position| list.store().item(position))
        .collect()
}

/// Brings `list` to `after`, as a sync commit does, and reports every `items-changed` the model
/// emitted on the way: its position, what it removed and what it added.
fn rerender(list: &MessageList, after: &MailboxListSnapshot) -> Vec<(u32, u32, u32)> {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&changes);
    let handler = list
        .store()
        .connect_items_changed(move |_, position, removed, added| {
            seen.borrow_mut().push((position, removed, added));
        });
    list.render(
        after,
        &std::collections::HashSet::new(),
        &MailClock::new("UTC", true),
    );
    list.store().disconnect(handler);
    changes.borrow().clone()
}

/// A re-render touches the row whose rendering changed and **nothing else**.
///
/// Nothing else in this suite can see it: every assertion about a rendered row passes just as
/// well over a list that was torn down and rebuilt, which is what a sync commit used to do to it
/// several times a second. So this asserts on what the model was told, and on identity: the same
/// object, not an equal one. A model told about a row it did not change redraws it, and a scroller
/// told about a row above its window moves what the reader is looking at.
pub(super) fn a_rerender_redraws_only_the_row_that_changed() {
    let before = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", true),
        flat("Three", "c@example.test", true),
    ]);
    let (list, _sender, _receiver) = rendered(&before, &[]);
    let held = items(&list);
    assert_eq!(held.len(), 3, "the fixture renders three rows");
    list.draw_selected(&[1]);

    // The middle message has been read; its neighbours are untouched.
    let after = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", false),
        flat("Three", "c@example.test", true),
    ]);
    let changes = rerender(&list, &after);

    assert_eq!(
        changes,
        Vec::<(u32, u32, u32)>::new(),
        "a row that was read is redrawn where it stands, and nothing is spliced"
    );
    assert_eq!(held, items(&list), "every row is still the same object");
    assert!(
        list.selection().is_selected(1),
        "the message remains selected when its read state redraws its row"
    );
    pump_until(|| {
        row_showing(&list, "Two")
            .widget()
            .has_css_class("mailcal-read")
    });
    assert!(row_at(&list, 0).widget().has_css_class("mailcal-unread"));
}

/// A row that leaves takes its place with it, and the survivors keep theirs; the archive case.
pub(super) fn a_removed_row_leaves_its_neighbours_alone() {
    let before = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", true),
        flat("Three", "c@example.test", true),
    ]);
    let (list, _sender, _receiver) = rendered(&before, &[]);
    let held = items(&list);

    let after = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Three", "c@example.test", true),
    ]);
    let changes = rerender(&list, &after);

    assert_eq!(changes, vec![(1, 1, 0)], "the archived row left, alone");
    assert_eq!(items(&list), vec![held[0].clone(), held[2].clone()]);
}

/// New mail arrives at the top, and the rows it pushes down are not touched; the case a sync
/// produces most, and the one a positional rebuild gets wrong for every row at once.
pub(super) fn mail_arriving_at_the_top_does_not_rebuild_the_list_below_it() {
    let before = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", true),
    ]);
    let (list, _sender, _receiver) = rendered(&before, &[]);
    let held = items(&list);

    let after = snapshot(vec![
        flat("Newest", "d@example.test", true),
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", true),
    ]);
    let changes = rerender(&list, &after);

    assert_eq!(changes, vec![(0, 0, 1)], "one insert, at the top");
    let now = items(&list);
    assert_eq!(now.len(), 3, "the new message joined the list");
    assert_eq!(held[0], now[1], "the rows below it shifted, untouched");
    assert_eq!(held[1], now[2], "every one of them");
}

/// A page the core appends is an insert at the end: the rows above it are not touched, which is
/// what keeps the scroller where the reader is.
pub(super) fn a_page_appended_leaves_the_rows_above_it_alone() {
    let page = |count: usize| {
        snapshot(
            (0..count)
                .map(|index| flat(&format!("Row {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (list, _sender, _receiver) = rendered(&page(40), &[]);
    let held = items(&list);

    let changes = rerender(&list, &page(80));

    assert_eq!(
        changes,
        vec![(40, 0, 40)],
        "the page went in after the last row"
    );
    assert_eq!(
        held,
        items(&list)[..40],
        "and the 40 above it are the same objects"
    );
}

/// A row that moves and changes in the same render is drawn as it now is. Leaving one folder for
/// another does this: a conversation listed in the Inbox by the message it received is listed in
/// Drafts by its draft, at another position, and a move that only reparented its widget kept the
/// Inbox's subject and sender on it.
pub(super) fn a_row_that_moved_and_changed_is_drawn_as_it_now_is() {
    let before = snapshot(vec![
        flat("One", "a@example.test", true),
        flat("Two", "b@example.test", true),
    ]);
    let (list, _sender, _receiver) = rendered(&before, &[]);

    let after = snapshot(vec![
        flat("Two", "z@example.test", true),
        flat("One", "a@example.test", true),
    ]);
    rerender(&list, &after);

    pump_until(|| {
        shown(&row_at(&list, 0))
            .iter()
            .any(|label| label == "z@example.test")
    });
    let top = shown(&row_at(&list, 0));
    assert!(
        top.iter().any(|label| label == "z@example.test"),
        "the moved row shows its new sender"
    );
    assert!(
        !top.iter().any(|label| label == "b@example.test"),
        "and not the one it had"
    );
}

/// A list of thousands of rows builds widgets for a screenful and what GTK keeps around it, and
/// the same number whether it holds three thousand rows or thirty: the cost of a page no longer
/// grows with the list. A page appended below the reader leaves the scroll position alone.
pub(super) fn a_long_list_builds_widgets_only_for_the_rows_in_view() {
    let page = |count: usize| {
        snapshot(
            (0..count)
                .map(|index| flat(&format!("Row {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    list.render(&page(30000), &std::collections::HashSet::new(), &clock);
    let window = present(&list, 600);
    pump_until(|| !list.realised().is_empty());
    spin(1500);
    let built = list.realised().len();
    assert!(built > 0, "the rows in view have widgets");
    assert!(
        built < 400,
        "{built} widgets for 30000 rows is not virtualised"
    );

    // Scrolled to the middle, a page appended does not move what the reader is looking at.
    let adjustment = window.1.vadjustment();
    pump_until(|| adjustment.upper() > adjustment.page_size() * 2.0);
    let target = adjustment.upper() / 2.0;
    adjustment.set_value(target);
    pump_until(|| (adjustment.value() - target).abs() < 1.0);
    // Jumping to the middle lands on rows GTK has only estimated, and it corrects the offset by
    // the difference once it has measured them (half a row here), whenever its frames get to it.
    // That is the jump, not the append; the append is judged from where the list came to rest.
    settle(&list, &adjustment);
    let target = adjustment.value();
    list.render(&page(30100), &std::collections::HashSet::new(), &clock);
    pump_until(|| list.store().n_items() == 30100);
    spin(300);
    assert!(
        (adjustment.value() - target).abs() < 1.0,
        "a page appended below moved the scroll position from {target} to {}",
        adjustment.value()
    );
    assert!(list.realised().len() < 400);
    std::mem::forget(window);
}

/// Pumps GTK until the scroller has stopped moving with rows in view, and fails if it never does.
///
/// Counted in frames of the list's own clock, not in turns of the loop: under load a turn passes
/// without a frame, and a list that has not been laid out again has not finished moving.
fn settle(list: &MessageList, adjustment: &gtk::Adjustment) {
    let frames = std::rc::Rc::new(std::cell::Cell::new(0_u32));
    let counted = std::rc::Rc::clone(&frames);
    let tick = list.widget().add_tick_callback(move |_, _| {
        counted.set(counted.get() + 1);
        gtk::glib::ControlFlow::Continue
    });
    let mut at = (adjustment.value(), adjustment.upper());
    let mut since = frames.get();
    let mut at_rest = false;
    // Patient: a machine under load may take seconds to draw thirty frames.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let context = gtk::glib::MainContext::default();
    while !at_rest && std::time::Instant::now() < deadline {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let now = (adjustment.value(), adjustment.upper());
        if now != at || list.realised().is_empty() {
            at = now;
            since = frames.get();
        }
        at_rest = frames.get() - since >= 30;
    }
    tick.remove();
    assert!(at_rest, "the list never came to rest");
}

/// The same list, grown by a page or changed by a sync, keeps where the reader is; another folder
/// starts at the top, though its footer and rows match the old list's by key.
pub(super) fn another_folder_starts_at_the_top_and_the_same_one_keeps_its_place() {
    let page = |folder: &str, count: usize| MailboxListSnapshot {
        selected: Some(folder.to_owned()),
        more_on_server: Some(mailcal_bindings::MoreOnServer {
            account: "fixture".to_owned(),
            folder: folder.to_owned(),
            months: 3,
            can_fetch_older: true,
            fetching: false,
        }),
        ..snapshot(
            (0..count)
                .map(|index| flat(&format!("{folder} {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = std::collections::HashSet::new();
    list.render(&page("inbox", 2000), &none, &clock);
    let (window, scroll) = present(&list, 600);
    pump_until(|| !list.realised().is_empty());
    let adjustment = scroll.vadjustment();
    pump_until(|| adjustment.upper() > adjustment.page_size() * 2.0);
    let deep = adjustment.upper() / 2.0;
    adjustment.set_value(deep);
    pump_until(|| (adjustment.value() - deep).abs() < 1.0);

    list.render(&page("inbox", 2000), &none, &clock);
    spin(300);
    assert!(
        (adjustment.value() - deep).abs() < adjustment.page_size(),
        "the same folder stays where the reader is"
    );

    list.render(&page("sent", 2000), &none, &clock);
    pump_until(|| adjustment.value() < 1.0);
    assert!(
        adjustment.value() < 1.0,
        "another folder starts at its top, not at {}",
        adjustment.value()
    );
    std::mem::forget(window);
}

/// A window with other rows around the reader's does not move them; the same folder opened again
/// starts at its top.
pub(super) fn a_fed_list_moves_only_when_it_is_opened_again() {
    let page = |range: std::ops::Range<usize>| {
        snapshot(
            range
                .map(|index| flat(&format!("row {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = std::collections::HashSet::new();
    let draw = |page: &MailboxListSnapshot, reopened| {
        let identity = ListIdentity::of(page, "").reopened(reopened);
        list.render_list(page, &none, &clock, identity, true);
    };
    draw(&page(0..2000), 1);
    let (window, scroll) = present(&list, 600);
    pump_until(|| !list.realised().is_empty());
    let adjustment = scroll.vadjustment();
    pump_until(|| adjustment.upper() > adjustment.page_size() * 2.0);
    let deep = adjustment.upper() / 2.0;
    adjustment.set_value(deep);
    pump_until(|| (adjustment.value() - deep).abs() < 1.0);

    // As above, the jump ends in a correction of its own.
    settle(&list, &adjustment);
    // Where on screen the row that says `text` stands.
    let stands = |text: &str| {
        let bounds = row_showing(&list, text).widget().compute_bounds(&scroll);
        bounds.expect("the row is in the scroller").y()
    };
    let reading = (0..2000)
        .map(|index| format!("row {index}"))
        .find(|text| {
            let mut drawn = list.realised().into_iter();
            drawn.any(|row| shown(&row).contains(text)) && (100.0..500.0).contains(&stands(text))
        })
        .expect("a row in view");
    let before = stands(&reading);
    let objects = items(&list);
    // One row off the top and one on at the end.
    draw(&page(1..2001), 1);
    settle(&list, &adjustment);
    assert_eq!(items(&list)[..1999], objects[1..], "the rows between stay");
    let after = stands(&reading);
    assert!(
        (after - before).abs() < 1.0,
        "{reading:?} moved on screen from {before} to {after}"
    );

    draw(&page(1..2001), 2);
    pump_until(|| adjustment.value() < 1.0);
    assert!(adjustment.value() < 1.0, "at {}", adjustment.value());
    std::mem::forget(window);
}

/// Switching to a folder that holds more than one page asks for no page by itself: the ask
/// follows the reader reaching the end, and a list that has just been emptied, refilled and put
/// back at its top is not at the end.
pub(super) fn a_folder_switch_asks_for_no_page_until_the_reader_scrolls() {
    let folder = |name: &str, rows: usize, total: u64| MailboxListSnapshot {
        selected: Some(name.to_owned()),
        total,
        ..snapshot(
            (0..rows)
                .map(|index| flat(&format!("{name} {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (sender, receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = std::collections::HashSet::new();
    let (window, scroll) = present(&list, 600);
    let more = crate::ui::mailbox_more::MoreRows::new(&scroll, list.loaded(), &sender);
    let asked = |receiver: &relm4::Receiver<AppInput>| {
        sender.emit(AppInput::SyncPressed);
        let mut steps = 0;
        while let Some(input) = receiver.recv_sync() {
            match input {
                AppInput::ShowMore => steps += 1,
                AppInput::SyncPressed => break,
                _ => {}
            }
        }
        steps
    };
    // A shows everything it holds, deep in a long list.
    let a = folder("inbox", 2000, 2000);
    more.render(&a);
    list.render(&a, &none, &clock);
    let adjustment = scroll.vadjustment();
    pump_until(|| adjustment.upper() > adjustment.page_size() * 2.0);
    adjustment.set_value(adjustment.upper() - adjustment.page_size() * 3.0);
    spin(400);
    assert_eq!(asked(&receiver), 0, "folder A holds all it has");

    // B holds one page of more. The notice learns of it before the list does, as in the shell.
    let b = folder("sent", 100, 481);
    more.render(&b);
    list.render(&b, &none, &clock);
    spin(1500);
    assert!(adjustment.value() < 1.0, "B starts at its top");
    assert_eq!(asked(&receiver), 0, "nobody scrolled in folder B");
    std::mem::forget(window);
}

/// Another folder reuses the row widgets the seen one built: the model is replaced in one splice,
/// so GTK rebinds its list items to the new objects and runs the factory's setup for none.
pub(super) fn a_folder_switch_reuses_the_row_widgets() {
    let folder = |name: &str, rows: usize| MailboxListSnapshot {
        selected: Some(name.to_owned()),
        total: rows as u64,
        ..snapshot(
            (0..rows)
                .map(|index| flat(&format!("{name} {index}"), "a@example.test", false))
                .collect(),
        )
    };
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    let clock = MailClock::new("UTC", true);
    let none = std::collections::HashSet::new();
    let (window, _scroll) = present(&list, 600);
    list.render(&folder("inbox", 3000), &none, &clock);
    pump_until(|| !list.realised().is_empty());
    spin(800);
    let before: Vec<*const Row> = list.realised().iter().map(Rc::as_ptr).collect();
    assert!(before.len() > 5, "the first folder has rows in view");

    list.render(&folder("sent", 434), &none, &clock);
    spin(800);
    let after = list.realised();
    assert!(!after.is_empty(), "the second folder has rows in view");
    let made = after
        .iter()
        .filter(|row| !before.contains(&Rc::as_ptr(row)))
        .count();
    assert!(
        made <= 2,
        "{made} of {} row widgets were built anew by a folder switch",
        after.len()
    );
    std::mem::forget(window);
}
