//! Widget-level regressions for what a conversation row draws of its messages' state, and how
//! the list folds a conversation away (`docs/row-actions.md`).
//!
//! Functions rather than `#[test]`s, called from [`super::tests`], for the reason
//! [`super::thread_tests`] gives: the crate initialises GTK exactly once.

use adw::prelude::*;
use mailcal_bindings::SnapshotRow;

/// Every case here, in the order the runner calls them.
pub(super) fn run() {
    a_conversation_draws_its_flag_and_a_draft_resumes_from_inside_it();
    the_list_folds_a_conversation_the_selection_has_left();
    a_press_on_a_rows_menu_is_the_menus_and_not_a_click_on_the_row();
    a_redraw_keeps_the_keyboard_focus_and_an_open_menu();
    only_a_primary_press_reaches_the_list_item();
}

use super::{
    ThreadKey,
    tests::labels,
    thread_tests::{
        header_at, message, pump_until, rendered, reported, row_showing, rows, snapshot, thread,
    },
};
use crate::ui::timestamps::MailClock;

/// A conversation draws the flag while any message on it is flagged, which is when its menu
/// offers Unflag, and each message inside it draws its own (`docs/row-actions.md`, rule 3). A
/// draft inside it says it is one, so it resumes in a composer from whatever folder it is shown in
/// (`docs/drafts.md`).
fn a_conversation_draws_its_flag_and_a_draft_resumes_from_inside_it() {
    let mut flagged = message("flagged", "Anna Bakker", "Flagged reply", false, false);
    flagged.flagged = true;
    let mut draft = message("draft", "Me", "Unfinished answer", false, false);
    draft.draft = true;
    let mut conversation = thread(
        "Contribution for next year",
        vec![
            draft,
            flagged,
            message("plain", "Bram", "Opening", false, false),
        ],
    );
    conversation.flagged = true;
    let key = ThreadKey::of(&conversation);
    let rows = snapshot(vec![SnapshotRow::Thread {
        row: conversation.clone(),
    }]);
    let (widgets, sender, receiver) = rendered(&rows, std::slice::from_ref(&key));
    let header = header_at(&widgets, 0);
    assert_eq!(
        flags(header.widget().upcast_ref()),
        1,
        "the conversation's own flag; its flagged message draws its own, on its own row"
    );
    assert_eq!(
        flags(row_showing(&widgets, "Flagged reply").widget().upcast_ref()),
        1
    );
    assert_eq!(
        flags(row_showing(&widgets, "Opening").widget().upcast_ref()),
        0
    );

    row_showing(&widgets, "Unfinished answer").activate();
    assert_eq!(reported(&sender, &receiver), vec!["open draft as a draft"]);

    // Nothing flagged on it: no flag on the conversation either.
    conversation.flagged = false;
    for message in &mut conversation.messages {
        message.flagged = false;
    }
    let rows = snapshot(vec![SnapshotRow::Thread { row: conversation }]);
    let (widgets, _sender, _receiver) = rendered(&rows, std::slice::from_ref(&key));
    let drawn: usize = self::rows(&widgets)
        .iter()
        .map(|row| flags(row.widget().upcast_ref()))
        .sum();
    assert_eq!(drawn, 0);
}

/// The list is drawn from the model's expansion, so leaving a conversation folds it away
/// (`docs/row-actions.md`, rule 8): its messages leave the list, and nothing is reported back.
fn the_list_folds_a_conversation_the_selection_has_left() {
    let mut second = thread(
        "Second",
        vec![message("second", "Bram", "Second preview", false, false)],
    );
    second.thread_id = "thread-2".to_owned();
    let first = thread(
        "First",
        vec![message("first", "Anna", "First preview", false, false)],
    );
    let (one, two) = (ThreadKey::of(&first), ThreadKey::of(&second));
    let rows = snapshot(vec![
        SnapshotRow::Thread { row: first },
        SnapshotRow::Thread { row: second },
    ]);
    let (widgets, sender, receiver) = rendered(&rows, &[one, two.clone()]);
    assert_eq!(widgets.entries().len(), 4, "two headers and their messages");

    let expanded = std::collections::HashSet::from([two]);
    widgets.render(&rows, &expanded, &MailClock::new("UTC", true));
    pump_until(|| header_at(&widgets, 0).expanded() == Some(false));
    assert_eq!(
        widgets.entries().len(),
        3,
        "the first conversation's message left"
    );
    assert_eq!(header_at(&widgets, 0).expanded(), Some(false));
    assert_eq!(header_at(&widgets, 1).expanded(), Some(true));
    assert_eq!(reported(&sender, &receiver), Vec::<String>::new());
}

/// The ⋯ on a row, a conversation's or a message's inside it, takes its own press: the list does
/// not read it as a click on the row, so opening the menu leaves the selection as it was
/// (`docs/list-selection.md`, rule 12). A press on the row's text is still the row's.
fn a_press_on_a_rows_menu_is_the_menus_and_not_a_click_on_the_row() {
    let rows = snapshot(vec![SnapshotRow::Thread {
        row: thread(
            "Venue for the spring meeting",
            vec![message("only", "Anna", "Preview", false, false)],
        ),
    }]);
    let key = ThreadKey::of(match &rows.rows[0] {
        SnapshotRow::Thread { row } => row,
        SnapshotRow::Flat { .. } => unreachable!(),
    });
    let (list, _sender, _receiver) = rendered(&rows, &[key]);
    let view = list.widget();
    let menus = more_buttons(view.upcast_ref());
    assert_eq!(menus.len(), 2, "the conversation's ⋯ and its message's");
    for menu in &menus {
        let (x, y) = centre_in(menu, view);
        let picked = view
            .pick(x, y, gtk::PickFlags::DEFAULT)
            .expect("something is drawn under the button");
        assert!(
            crate::ui::selection_input::pressed_on_control(view, &picked),
            "a press on ⋯ is the button's"
        );
    }
    // The conversation's own text is the row's.
    let first = super::thread_tests::row_at(&list, 0);
    let subject = labels(first.widget().upcast_ref())
        .into_iter()
        .next()
        .expect("the row has text");
    let (x, y) = centre_in(&subject, view);
    let picked = view
        .pick(x, y, gtk::PickFlags::DEFAULT)
        .expect("the text is drawn there");
    assert!(
        !crate::ui::selection_input::pressed_on_control(view, &picked),
        "a press on the row's text is the row's"
    );
}

/// Every ⋯ button under `root`.
pub(super) fn more_buttons(root: &gtk::Widget) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    if let Some(button) = root.downcast_ref::<gtk::Button>()
        && button.icon_name().as_deref() == Some(crate::ui::icons::MORE)
    {
        found.push(button.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.extend(more_buttons(&widget));
        child = widget.next_sibling();
    }
    found
}

/// The centre of `widget`, in `list`'s coordinates.
fn centre_in(widget: &impl IsA<gtk::Widget>, list: &gtk::ListView) -> (f64, f64) {
    let bounds = widget
        .as_ref()
        .compute_bounds(list)
        .expect("the widget is inside the list");
    (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    )
}

/// How many flags `root` draws.
fn flags(root: &gtk::Widget) -> usize {
    if !root.is_visible() {
        return 0;
    }
    let own = root
        .downcast_ref::<gtk::Image>()
        .is_some_and(|image| image.icon_name().as_deref() == Some(crate::ui::icons::FLAG));
    let mut count = usize::from(own);
    let mut child = root.first_child();
    while let Some(widget) = child {
        count += flags(&widget);
        child = widget.next_sibling();
    }
    count
}

/// The popover a ⋯ button holds.
fn popover_of(button: &gtk::Button) -> gtk::Popover {
    std::iter::successors(button.first_child(), gtk::Widget::next_sibling)
        .find_map(|child| child.downcast::<gtk::Popover>().ok())
        .expect("the ⋯ button holds its menu")
}

/// A sync redraws the rows it changed, and the one the reader is on keeps the keyboard focus and
/// its open menu: the widget is drawn again, not replaced.
fn a_redraw_keeps_the_keyboard_focus_and_an_open_menu() {
    let conversation = thread(
        "Quarterly planning",
        vec![message("newest", "Anna", "Latest reply", false, false)],
    );
    let key = ThreadKey::of(&conversation);
    let flat = |unread: bool| super::thread_tests::flat("Receipt", "shop", unread);
    let before = snapshot(vec![
        SnapshotRow::Thread {
            row: conversation.clone(),
        },
        flat(true),
    ]);
    let (list, _sender, _receiver) = rendered(&before, &[]);
    let header = header_at(&list, 0);
    let item = header.widget().parent().expect("the list item");
    let window = item
        .root()
        .and_downcast::<gtk::Window>()
        .expect("the list is in a window");
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(&item));
    assert!(item.is_focus(), "the keyboard is on the conversation");
    let menu = more_buttons(row_at_widget(&list, 1).upcast_ref())
        .into_iter()
        .next()
        .expect("the receipt's ⋯");
    menu.emit_clicked();
    let popover = popover_of(&menu);
    assert!(popover.is_visible(), "the receipt's menu is open");

    // Enter opens the conversation, and a sync reads the receipt in the same render.
    let after = snapshot(vec![SnapshotRow::Thread { row: conversation }, flat(false)]);
    list.render(
        &after,
        &std::collections::HashSet::from([key]),
        &MailClock::new("UTC", true),
    );
    pump_until(|| header_at(&list, 0).expanded() == Some(true));
    assert!(item.is_focus(), "the conversation kept the keyboard");
    pump_until(|| {
        row_showing(&list, "Receipt")
            .widget()
            .has_css_class("mailcal-read")
    });
    assert!(popover.is_visible(), "the redrawn row kept its menu open");
}

fn row_at_widget(list: &crate::ui::mailbox_list::MessageList, position: usize) -> gtk::Box {
    super::thread_tests::row_at(list, position).widget().clone()
}

/// A right or middle press is not a click on the list: its own item selects and activates on the
/// primary button alone, and the row's menu claims the secondary one before the item sees it, so
/// the selection, the pane and the menu's target stay where they were
/// (`docs/list-selection.md`, rule 12).
fn only_a_primary_press_reaches_the_list_item() {
    let rows = snapshot(vec![SnapshotRow::Thread {
        row: thread(
            "Quarterly planning",
            vec![message("only", "Anna", "Preview", false, false)],
        ),
    }]);
    let (list, _sender, _receiver) = rendered(&rows, &[]);
    let row = super::thread_tests::row_at(&list, 0);
    let clicks = |widget: &gtk::Widget| -> Vec<gtk::GestureClick> {
        let controllers = widget.observe_controllers();
        (0..controllers.n_items())
            .filter_map(|index| controllers.item(index))
            .filter_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
            .collect()
    };
    let item = row.widget().parent().expect("the list item");
    for click in clicks(&item) {
        assert_eq!(
            click.button(),
            gtk::gdk::BUTTON_PRIMARY,
            "the list item answers the primary button only"
        );
    }
    let secondary = clicks(row.widget().upcast_ref())
        .into_iter()
        .filter(|click| click.button() == gtk::gdk::BUTTON_SECONDARY)
        .count();
    assert_eq!(secondary, 1, "the row's own menu takes the secondary press");
}
