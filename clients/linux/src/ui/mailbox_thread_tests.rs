//! Widget-level regressions for conversation rows and the unread weight.
//!
//! These are functions rather than `#[test]`s, and [`super::tests`] calls them: GTK initialises
//! **once, on one thread**, and libtest gives every `#[test]` a thread of its own: two of them
//! racing into `gtk::init` abort the process in the IM module. So the crate keeps exactly one GTK
//! test, and what it covers lives in files beside it.

use std::rc::Rc;

use adw::prelude::*;
use gtk::pango::Weight;
use mailcal_bindings::{
    AccountRow, FlatRow, MailboxListSnapshot, SnapshotRow, ThreadMessage, ThreadRow, ViewMode,
};

use super::{
    ThreadKey,
    tests::{glib_records, labels},
};
use crate::ui::{
    AppInput, mailbox_entries::Kind, mailbox_list::MessageList, mailbox_row::Row,
    model::empty_mailbox, timestamps::MailClock,
};

pub(crate) fn message(
    key: &str,
    from: &str,
    preview: &str,
    unread: bool,
    outgoing: bool,
) -> ThreadMessage {
    ThreadMessage {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar: crate::ui::model::blank_avatar(),
        account: "fixture".to_owned(),
        key: key.to_owned(),
        from: from.to_owned(),
        date: "2026-07-20".to_owned(),
        preview: preview.to_owned(),
        unread,
        flagged: false,
        outgoing,
        draft: false,
        has_attachment: false,
    }
}

pub(crate) fn thread(subject: &str, messages: Vec<ThreadMessage>) -> ThreadRow {
    let unread_count = u32::try_from(messages.iter().filter(|message| message.unread).count())
        .expect("a fixture thread is small");
    ThreadRow {
        labels: Vec::new(),
        more_labels: 0,
        importance: mailcal_bindings::MessageImportance::Normal,
        avatar: crate::ui::model::blank_avatar(),
        account: "fixture".to_owned(),
        thread_id: "thread-1".to_owned(),
        latest_key: messages.first().map_or_default(|m| m.key.clone()),
        subject: subject.to_owned(),
        latest_from: messages.first().map_or_default(|m| m.from.clone()),
        latest_date: "2026-07-20".to_owned(),
        message_count: u32::try_from(messages.len()).expect("a fixture thread is small"),
        unread_count,
        flagged: false,
        has_attachment: false,
        preview: String::new(),
        messages,
    }
}

pub(crate) fn snapshot(rows: Vec<SnapshotRow>) -> MailboxListSnapshot {
    MailboxListSnapshot {
        accounts: vec![AccountRow {
            id: "fixture".to_owned(),
            email: "person@example.test".to_owned(),
            name: String::new(),
            expanded: true,
        }],
        mode: ViewMode::Threaded,
        total: u64::try_from(rows.len()).expect("a fixture list is small"),
        rows,
        ..empty_mailbox()
    }
}

pub(crate) fn flat(subject: &str, from: &str, unread: bool) -> SnapshotRow {
    SnapshotRow::Flat {
        row: FlatRow {
            labels: Vec::new(),
            more_labels: 0,
            importance: mailcal_bindings::MessageImportance::Normal,
            avatar: crate::ui::model::blank_avatar(),
            account: "fixture".to_owned(),
            key: subject.to_owned(),
            subject: subject.to_owned(),
            from: from.to_owned(),
            date: "2026-07-19".to_owned(),
            unread,
            flagged: false,
            draft: false,
            has_attachment: false,
            preview: String::new(),
        },
    }
}

/// The weight the given text is drawn at, as the CSS resolved it; never the property we set,
/// which says nothing about what reached the screen.
fn weight_of(root: &gtk::Widget, text: &str) -> Weight {
    labels(root)
        .into_iter()
        .find(|label| label.text() == text)
        .unwrap_or_else(|| panic!("no label renders {text:?}"))
        .pango_context()
        .font_description()
        .expect("a rendered label resolves a font")
        .weight()
}

/// Runs GTK's main loop until `done`, or five seconds have passed.
///
/// A `GtkListView` builds the widgets of the rows in view while its frame is laid out, which is
/// a frame of the clock and not a pass of the loop that is already pending.
pub(crate) fn pump_until(mut done: impl FnMut() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !done() && std::time::Instant::now() < deadline {
        context.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Runs GTK's main loop for `millis`, for a change that has no end to wait for.
pub(crate) fn spin(millis: u64) {
    let started = std::time::Instant::now();
    pump_until(|| started.elapsed() >= std::time::Duration::from_millis(millis));
}

/// Puts `list` in a presented window, as the shell does: in a scroller of its own.
pub(crate) fn present(list: &MessageList, height: i32) -> (gtk::Window, gtk::ScrolledWindow) {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_min_content_height(height);
    scroll.set_min_content_width(420);
    scroll.set_child(Some(list.widget()));
    let window = gtk::Window::new();
    window.set_default_size(420, height);
    window.set_child(Some(&scroll));
    window.present();
    (window, scroll)
}

thread_local! {
    static PRESENTED: std::cell::RefCell<Vec<(gtk::Window, gtk::ScrolledWindow)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Destroys the windows [`rendered`] has presented. A window left on screen keeps drawing, and
/// registering with the accessibility bus, for the rest of the one test that runs them all; on a
/// slow runner that bus is the first thing to give.
pub(crate) fn close_presented() {
    for (window, _) in PRESENTED.with(std::cell::RefCell::take) {
        window.destroy();
    }
}

/// A list holding `snapshot`, with every row in `expanded` open, drawn in a presented window so
/// GTK resolves each row's style against the real display. Returns once the rows the fixture
/// holds have widgets, laid out: the fixtures here are shorter than the window.
pub(crate) fn rendered(
    snapshot: &MailboxListSnapshot,
    expanded: &[ThreadKey],
) -> (
    MessageList,
    relm4::Sender<AppInput>,
    relm4::Receiver<AppInput>,
) {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let list = MessageList::new(&sender);
    list.render(
        snapshot,
        &expanded.iter().cloned().collect(),
        &MailClock::new("UTC", true),
    );
    let window = present(&list, 800);
    let wanted = list.entries().len();
    pump_until(|| {
        let rows = list.realised();
        rows.len() >= wanted && rows.iter().all(|row| row.widget().width() > 0)
    });
    // Kept for `close_presented`, which a suite calls when it is done with its lists.
    PRESENTED.with(|windows| windows.borrow_mut().push(window));
    (list, sender, receiver)
}

/// Everything the rows have reported, read behind a sentinel so a missing report fails the test
/// rather than blocking it.
pub(super) fn reported(
    sender: &relm4::Sender<AppInput>,
    receiver: &relm4::Receiver<AppInput>,
) -> Vec<String> {
    sender.emit(AppInput::KeepEditing);
    let mut reports = Vec::new();
    while let Some(input) = receiver.recv_sync() {
        match input {
            AppInput::KeepEditing => break,
            AppInput::OpenListedMessage { message, draft } => {
                let draft = if draft { " as a draft" } else { "" };
                reports.push(format!("open {}{draft}", message.key));
            }
            AppInput::OpenConversation(thread) => reports.push(format!("open {thread:?}")),
            AppInput::SetThreadExpanded { expanded, .. } => {
                reports.push(format!("expanded {expanded}"));
            }
            AppInput::SelectRow { index, mode } => {
                reports.push(format!("select {index} {mode:?}"));
            }
            other => reports.push(format!("{other:?}")),
        }
    }
    reports
}

/// The rows GTK has built, in order.
pub(crate) fn rows(list: &MessageList) -> Vec<Rc<Row>> {
    list.realised()
}

/// The row at `position`, which must have a widget.
pub(crate) fn row_at(list: &MessageList, position: usize) -> Rc<Row> {
    list.realised()
        .into_iter()
        .find(|row| row.position() == Some(position))
        .unwrap_or_else(|| panic!("no row at {position} has a widget"))
}

/// What a row shows, as the labels it holds read.
pub(crate) fn shown(row: &Row) -> Vec<String> {
    super::tests::rendered_labels(row.widget().upcast_ref())
}

/// The row at `position` that is a conversation's header.
pub(crate) fn header_at(list: &MessageList, position: usize) -> Rc<Row> {
    let row = row_at(list, position);
    assert!(
        matches!(
            row.entry().map(|entry| entry.kind),
            Some(Kind::Conversation { .. })
        ),
        "a conversation renders as a header"
    );
    row
}

/// The row whose label reads `text`.
pub(crate) fn row_showing(list: &MessageList, text: &str) -> Rc<Row> {
    list.realised()
        .into_iter()
        .find(|row| shown(row).iter().any(|label| label == text))
        .unwrap_or_else(|| panic!("no row shows {text:?}"))
}

/// A conversation draws its summary and, opened, every message on it; and unread mail is bold
/// wherever it sits.
pub(super) fn conversation_rows_expand_and_unread_mail_is_bold() {
    let list = snapshot(vec![
        SnapshotRow::Thread {
            row: thread(
                "Research & Development",
                vec![
                    message(
                        "newest",
                        "Allodia Mail & Calendar",
                        "Latest reply",
                        true,
                        false,
                    ),
                    message("mine", "<b>Wire transfer</b>", "My answer", false, true),
                    // A real preview carries the body's own newline.
                    message(
                        "oldest",
                        "Anna Bakker",
                        "Where it started\nand where it went",
                        false,
                        false,
                    ),
                ],
            ),
        },
        flat("Quarterly planning", "Bram de Vries", true),
        flat("Receipt", "shop@example.test", false),
    ]);
    let SnapshotRow::Thread { row: conversation } = &list.rows[0] else {
        unreachable!("the fixture opens with a conversation")
    };
    let open = ThreadKey::of(conversation);

    let ((widgets, _sender, _receiver), records) =
        glib_records(|| rendered(&list, std::slice::from_ref(&open)));
    assert!(
        !records.iter().any(|line| line.contains("from markup")),
        "a conversation must not parse the server's text as markup: {records:?}"
    );
    assert_eq!(
        widgets.entries().len(),
        6,
        "the header, its three messages, two more"
    );

    // The summary, then the whole conversation; one row per message, the owner's own reply
    // included, each showing who sent it and what it says.
    let header = header_at(&widgets, 0);
    let header = header.widget().upcast_ref::<gtk::Widget>();
    assert_eq!(weight_of(header, "Research & Development"), Weight::Bold);
    assert_eq!(
        weight_of(header, "Allodia Mail & Calendar"),
        Weight::Bold,
        "an unread conversation carries its weight on the subject and the sender"
    );
    assert_eq!(weight_of(header, "3"), Weight::Normal);
    for (position, (sender, preview)) in [
        ("Allodia Mail & Calendar", "Latest reply"),
        ("<b>Wire transfer</b>", "My answer"),
        // One line, its newline collapsed; a row may not stand a line taller than its neighbours.
        ("Anna Bakker", "Where it started and where it went"),
    ]
    .into_iter()
    .enumerate()
    {
        let member = row_at(&widgets, position + 1);
        let member = member.widget().upcast_ref::<gtk::Widget>();
        assert_eq!(
            weight_of(member, preview),
            Weight::Normal,
            "the preview line stays regular so an unread mailbox is not one solid block"
        );
        // A markup-shaped sender is shown, never applied; an ampersand is not an entity.
        assert!(
            labels(member).iter().any(|label| label.text() == sender),
            "the conversation must render {sender:?} verbatim"
        );
    }
    // A read reply listed under an unread conversation is drawn at its own weight.
    let oldest = row_at(&widgets, 3);
    assert_eq!(
        weight_of(oldest.widget().upcast_ref(), "Anna Bakker"),
        Weight::Normal
    );
    let mine = row_at(&widgets, 2);
    assert_eq!(
        weight_of(mine.widget().upcast_ref(), crate::l10n::thread_sent()),
        Weight::Normal
    );
    let newest = row_at(&widgets, 1);
    assert_eq!(
        weight_of(newest.widget().upcast_ref(), "Allodia Mail & Calendar"),
        Weight::Bold,
        "an unread message is bold, wherever it is listed"
    );

    let flat_unread = row_at(&widgets, 4);
    let flat_unread = flat_unread.widget().upcast_ref::<gtk::Widget>();
    assert_eq!(weight_of(flat_unread, "Quarterly planning"), Weight::Bold);
    assert_eq!(weight_of(flat_unread, "Bram de Vries"), Weight::Bold);
    assert_eq!(
        weight_of(flat_unread, "2026-07-19"),
        Weight::Normal,
        "the date is chrome, not the message"
    );
    let flat_read = row_at(&widgets, 5);
    let flat_read = flat_read.widget().upcast_ref::<gtk::Widget>();
    assert_eq!(weight_of(flat_read, "Receipt"), Weight::Normal);
    assert_eq!(weight_of(flat_read, "shop@example.test"), Weight::Normal);
}

/// Flat rows, conversation summaries and conversation messages all use the relative formatter.
pub(super) fn every_mail_row_formats_its_timestamp() {
    let flat_raw = "2000-01-02T09:05:00Z";
    let thread_raw = "2000-02-03T09:05:00Z";
    let message_raw = "2000-03-04T09:05:00Z";
    let single = SnapshotRow::Flat {
        row: FlatRow {
            labels: Vec::new(),
            more_labels: 0,
            importance: mailcal_bindings::MessageImportance::Normal,
            avatar: crate::ui::model::blank_avatar(),
            account: "fixture".to_owned(),
            key: "single".to_owned(),
            subject: "Single".to_owned(),
            from: "Sender".to_owned(),
            date: flat_raw.to_owned(),
            unread: false,
            flagged: false,
            draft: false,
            has_attachment: false,
            preview: String::new(),
        },
    };
    let mut conversation = thread(
        "Conversation",
        vec![message("only", "Sender", "Preview", false, false)],
    );
    conversation.latest_date = thread_raw.to_owned();
    conversation.messages[0].date = message_raw.to_owned();
    let open = ThreadKey::of(&conversation);
    let snapshot = snapshot(vec![single, SnapshotRow::Thread { row: conversation }]);
    let (widgets, _sender, _receiver) = rendered(&snapshot, &[open]);
    let shown: Vec<String> = rows(&widgets)
        .iter()
        .flat_map(|row| self::shown(row))
        .collect();

    for raw in [flat_raw, thread_raw, message_raw] {
        let expected = crate::ui::timestamps::relative_date(raw, "UTC", true);
        assert!(
            shown.contains(&expected),
            "the formatted label {expected:?} must be visible: {shown:?}"
        );
        assert!(
            shown.iter().all(|label| label != raw),
            "the engine timestamp must not reach the row unchanged: {shown:?}"
        );
    }
}

/// Opening, closing and reading one message of a conversation each reach the host as themselves.
pub(super) fn a_conversation_reports_what_the_reader_asked_for() {
    let conversation = thread(
        "Quarterly planning",
        vec![
            message("newest", "Anna Bakker", "Latest reply", false, false),
            message("oldest", "Bram de Vries", "Where it started", false, false),
        ],
    );
    let key = ThreadKey::of(&conversation);
    let rows = snapshot(vec![SnapshotRow::Thread { row: conversation }]);

    // Drawn with the conversation recorded open, it comes back open; and reports nothing, so a
    // sync cannot re-open its representative over whichever message the reader is on.
    let (widgets, sender, receiver) = rendered(&rows, std::slice::from_ref(&key));
    let header = header_at(&widgets, 0);
    assert_eq!(header.expanded(), Some(true));
    assert_eq!(
        widgets.entries().len(),
        3,
        "the header and its two messages"
    );
    assert_eq!(reported(&sender, &receiver), Vec::<String>::new());
    // Folding it is asked of the host, which owns whether it is open.
    header.activate();
    assert_eq!(reported(&sender, &receiver), vec!["expanded false"]);

    // The test agent finds a row by its list item and presses it as a click does; it reads a
    // conversation's disclosure and a row's selection off the same widget.
    let item = header
        .widget()
        .parent()
        .expect("the list item holds the row");
    let state = crate::ui::row_state(&item).expect("the agent sees the list item as a row");
    assert_eq!(state.expanded, Some(true));
    assert!(!state.selected);
    assert_eq!(
        crate::ui::row_texts(&item),
        Some(vec![
            "Quarterly planning".to_owned(),
            "Anna Bakker".to_owned()
        ]),
        "the agent finds a row by the two lines it shows"
    );
    assert!(
        crate::ui::row_texts(header.widget().upcast_ref()).is_none(),
        "and by the list item alone, not by its content as well"
    );
    assert!(crate::ui::press_row(&item));
    assert_eq!(reported(&sender, &receiver), vec!["expanded false"]);
    widgets.draw_selected(&[0]);
    assert!(crate::ui::row_state(&item).is_some_and(|state| state.selected));
    assert!(
        crate::ui::row_state(&gtk::Label::new(None).upcast()).is_none(),
        "anything else is not a row"
    );

    // A message opens itself, not the conversation's representative; and opening the header
    // is what shows the messages to open.
    let (widgets, sender, receiver) = rendered(&rows, &[]);
    let header = header_at(&widgets, 0);
    assert_eq!(header.expanded(), Some(false));
    assert_eq!(
        widgets.entries().len(),
        1,
        "a folded conversation is its header"
    );
    header.activate();
    assert_eq!(reported(&sender, &receiver), vec!["expanded true"]);
    let (widgets, sender, receiver) = rendered(&rows, std::slice::from_ref(&key));
    row_showing(&widgets, "Where it started").activate();
    assert_eq!(reported(&sender, &receiver), vec!["open oldest"]);
}
