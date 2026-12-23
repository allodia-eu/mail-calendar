//! The two routes from a message row into a window of its own
//! (`docs/reading-window.md`), and the row that deliberately has neither.
//!
//! Functions rather than `#[test]`s, called from [`super::tests`], for the reason
//! [`super::thread_tests`] gives: the crate initialises GTK exactly once.
//!
//! The gesture is driven by emitting `pressed` on the row's own controller. A `GtkGestureClick`
//! cannot be fed a synthetic `GdkEvent` from here, and the assertion worth making is not that GTK
//! counts presses: it is that the second one, and only the second one, asks for a window.

use std::rc::Rc;

use adw::prelude::*;
use mailcal_bindings::{
    FlatRow, MenuMessage, MessageKind, RowAction, RowMenu, RowMenuItem, RowMenuSection,
    SelectedRow, SnapshotRow, ThreadMessage, ThreadRow,
};

use super::{
    ThreadKey,
    thread_tests::{pump_until, rendered, reported, row_at, snapshot},
};
use crate::{
    l10n,
    ui::{
        AppInput,
        mail_actions::tests::{button, popover_content},
        row_menu::RowPick,
    },
};

fn message_row() -> FlatRow {
    FlatRow {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar: crate::ui::model::blank_avatar(),
        account: "account-a".to_owned(),
        key: "message-a".to_owned(),
        subject: "Quarterly planning".to_owned(),
        from: "Sender".to_owned(),
        date: "2026-07-20".to_owned(),
        unread: false,
        flagged: false,
        draft: false,
        has_attachment: false,
        preview: String::new(),
    }
}

fn conversation() -> ThreadRow {
    ThreadRow {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar: crate::ui::model::blank_avatar(),
        account: "account-a".to_owned(),
        thread_id: "thread-a".to_owned(),
        latest_key: "message-b".to_owned(),
        subject: "Quarterly planning".to_owned(),
        latest_from: "Sender".to_owned(),
        latest_date: "2026-07-20".to_owned(),
        message_count: 2,
        unread_count: 0,
        flagged: false,
        has_attachment: false,
        preview: String::new(),
        messages: vec![thread_message()],
    }
}

fn thread_message() -> ThreadMessage {
    ThreadMessage {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar: crate::ui::model::blank_avatar(),
        account: "account-a".to_owned(),
        key: "message-b".to_owned(),
        from: "Sender".to_owned(),
        date: "2026-07-20".to_owned(),
        preview: String::new(),
        unread: false,
        flagged: false,
        outgoing: false,
        draft: false,
        has_attachment: false,
    }
}

/// The row's own primary-button gesture, or `None` where the row carries none.
fn double_click(row: &gtk::Widget) -> Option<gtk::GestureClick> {
    let controllers = row.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .filter_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
        .find(|gesture| gesture.button() == gtk::gdk::BUTTON_PRIMARY)
}

/// Presses `row`'s gesture `presses` times over, and reports everything that came back.
///
/// Read behind a sentinel, because the interesting answer is often *nothing*: a receiver with no
/// sentinel in it blocks rather than reporting an empty queue.
fn pressed(
    row: &gtk::Widget,
    presses: i32,
    sender: &relm4::Sender<AppInput>,
    receiver: &relm4::Receiver<AppInput>,
) -> Vec<String> {
    if let Some(gesture) = double_click(row) {
        gesture.emit_by_name::<()>("pressed", &[&presses, &0.0_f64, &0.0_f64]);
    }
    sender.emit(AppInput::ClearSelection);
    let mut seen = Vec::new();
    while let Some(input) = receiver.recv_sync() {
        match input {
            AppInput::ClearSelection => break,
            AppInput::OpenMessageInWindow(message) => seen.push(format!("window {}", message.key)),
            other => seen.push(format!("{other:?}")),
        }
    }
    seen
}

/// A double-click opens the row's message in a window; one click asks for no window at all, and
/// the click the list reads is what still opens the message in the pane.
pub(crate) fn a_second_click_asks_for_a_window_and_a_first_click_asks_for_nothing() {
    let rows = snapshot(vec![SnapshotRow::Flat { row: message_row() }]);
    let (list, sender, receiver) = rendered(&rows, &[]);
    let widget = row_at(&list, 0).widget().clone().upcast::<gtk::Widget>();

    assert!(
        pressed(&widget, 1, &sender, &receiver).is_empty(),
        "a single click is the list's own, and opens the message in the pane"
    );
    assert_eq!(
        pressed(&widget, 2, &sender, &receiver),
        ["window message-a"]
    );
}

/// A message inside an expanded conversation is a message row, so it opens in a window too. The
/// conversation's own header is not one: a double-click there belongs to its disclosure.
pub(crate) fn a_conversations_messages_open_in_windows_and_its_header_does_not() {
    let thread = conversation();
    let key = ThreadKey::of(&thread);
    let rows = snapshot(vec![SnapshotRow::Thread { row: thread }]);
    let (list, sender, receiver) = rendered(&rows, &[key]);
    let member = row_at(&list, 1).widget().clone().upcast::<gtk::Widget>();
    assert_eq!(
        pressed(&member, 2, &sender, &receiver),
        ["window message-b"]
    );

    let header = row_at(&list, 0).widget().clone().upcast::<gtk::Widget>();
    assert!(
        pressed(&header, 2, &sender, &receiver).is_empty(),
        "a conversation header keeps whatever a double-click already did there"
    );
}

/// The gesture is not reachable from the keyboard and cannot be invoked by a screen reader, so
/// every message row names the same thing on its menu; that item, not the gesture, is what the
/// capability matrix claims. The core puts it on a desktop's menu; each message row, a flat one
/// and one inside a conversation, draws that menu and opens the window it names.
pub(crate) fn every_message_row_offers_the_window_by_name() {
    let thread = conversation();
    let key = ThreadKey::of(&thread);
    let rows = snapshot(vec![
        SnapshotRow::Flat { row: message_row() },
        SnapshotRow::Thread { row: thread },
    ]);
    let (list, sender, receiver) = rendered(&rows, &[key]);
    let menus = list.menus().clone();
    menus.source.answer_with(Rc::new(|rows| {
        let Some(SelectedRow::Message { account, key }) = rows.into_iter().next() else {
            return RowMenu::default();
        };
        let target = MenuMessage {
            account,
            key,
            kind: MessageKind::Received,
        };
        RowMenu {
            sections: vec![RowMenuSection {
                items: vec![RowMenuItem {
                    action: RowAction::OpenInWindow,
                    enabled: true,
                    target: Some(target),
                    confirm: false,
                    submenu: None,
                    stays_elsewhere: false,
                }],
            }],
        }
    }));
    // A message row of the flat list, and one inside the open conversation.
    let rows: [gtk::Widget; 2] = [
        row_at(&list, 0).widget().clone().upcast(),
        row_at(&list, 2).widget().clone().upcast(),
    ];
    for (row, key) in rows.iter().zip(["message-a", "message-b"]) {
        let content = popover_content(row)
            .and_downcast::<gtk::Box>()
            .expect("the row's menu");
        let row = SelectedRow::Message {
            account: "account-a".to_owned(),
            key: key.to_owned(),
        };
        crate::ui::mail_actions_menu::fill(&content, &row, &menus, &sender);
        button(content.upcast_ref(), l10n::action_open_in_window())
            .expect("every message row names the window on its menu")
            .emit_clicked();
        assert!(matches!(
            receiver.recv_sync(),
            Some(AppInput::RowMenuPick(pick))
                if matches!(&*pick, RowPick::OpenInWindow(message) if message.key == key)
        ));
    }
}

/// A message row and a conversation row lead the same way, the unread dot and then the avatar,
/// so every avatar in the list stands in one column; and neither draws an arrow, because the
/// avatar carries the row's own action (`row_action`).
pub(crate) fn every_mail_row_leads_with_its_chevron_column_the_dot_and_the_avatar() {
    let thread = conversation();
    let key = ThreadKey::of(&thread);
    let rows = snapshot(vec![
        SnapshotRow::Flat { row: message_row() },
        SnapshotRow::Thread { row: thread },
    ]);
    let (list, sender, receiver) = rendered(&rows, &[]);
    let flat = row_at(&list, 0).widget().clone();
    let header = row_at(&list, 1).widget().clone();
    for (kind, row) in [
        ("message", flat.upcast_ref::<gtk::Widget>()),
        ("conversation", header.upcast_ref::<gtk::Widget>()),
    ] {
        assert_eq!(leading(row), ["dot", "avatar"], "a {kind} row");
        assert!(
            !buttons(row)
                .iter()
                .any(|button| button.icon_name().as_deref() == Some(crate::ui::icons::NEXT)),
            "a {kind} row draws no arrow"
        );
    }

    // The conversation's chevron leads its row, ahead of the dot, pointing the way the folder
    // pane's do; and the row says it once.
    let lead_of = |row: &gtk::Widget| {
        let open = buttons(row)
            .into_iter()
            .find(|button| !button.can_target())
            .expect("the avatar's button");
        open.parent().expect("the lead box")
    };
    let chevron = first_shown(&lead_of(header.upcast_ref()))
        .and_downcast::<gtk::Button>()
        .expect("a conversation leads with its chevron");
    assert_eq!(
        chevron.icon_name().as_deref(),
        Some(crate::ui::icons::COLLAPSED)
    );
    // Folding is the host's to decide, so the chevron asks it; and the list, drawn again with
    // the conversation open, points it down.
    chevron.emit_clicked();
    assert_eq!(reported(&sender, &receiver), vec!["expanded true"]);
    list.render(
        &rows,
        &std::collections::HashSet::from([key]),
        &crate::ui::timestamps::MailClock::new("UTC", true),
    );
    pump_until(|| {
        first_shown(&lead_of(row_at(&list, 1).widget().upcast_ref()))
            .and_downcast::<gtk::Button>()
            .and_then(|button| button.icon_name())
            .as_deref()
            == Some(crate::ui::icons::EXPANDED)
    });
    let open = row_at(&list, 1);
    let chevron = first_shown(&lead_of(open.widget().upcast_ref()))
        .and_downcast::<gtk::Button>()
        .expect("the open conversation leads with its chevron");
    chevron.emit_clicked();
    assert_eq!(reported(&sender, &receiver), vec!["expanded false"]);

    // A message has nothing to open, and keeps the column empty at the chevron's width, so the
    // dots and avatars below a conversation line up with its own.
    let slot = first_shown(&lead_of(row_at(&list, 0).widget().upcast_ref()))
        .expect("a message keeps the disclosure column");
    assert!(
        slot.downcast_ref::<gtk::Button>().is_none(),
        "empty, not a control"
    );
    let width = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Horizontal, -1).1;
    assert_eq!(width(&slot), width(chevron.upcast_ref()));
}

/// The first part of a row's lead that is on show: a row keeps the parts it is not using.
fn first_shown(lead: &gtk::Widget) -> Option<gtk::Widget> {
    std::iter::successors(lead.first_child(), gtk::Widget::next_sibling)
        .find(gtk::Widget::is_visible)
}

/// The unread dot and the avatar's action button under `root`, in the order they are drawn.
fn leading(root: &gtk::Widget) -> Vec<&'static str> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if !button.can_target() {
                found.push("avatar");
                continue;
            }
        } else if widget
            .downcast_ref::<gtk::DrawingArea>()
            .is_some_and(|area| area.content_width() == 8)
        {
            found.push("dot");
        }
        let mut children = Vec::new();
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            children.push(next);
        }
        stack.extend(children.into_iter().rev());
    }
    found
}

/// Every `GtkButton` under `root`.
fn buttons(root: &gtk::Widget) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(widget) = stack.pop() {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            found.push(button.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push(next);
        }
    }
    found
}
