//! What the command bar must do, and what it must never do (`docs/command-bar.md`).
//!
//! Called from the crate's single `gtk::init` test (see [`crate::ui::mailbox::tests`]).

use adw::prelude::*;
use mailcal_bindings::{
    Command, CommandBar, CommandItem, CommandSection, ControlState, RowAction, SelectedRow,
};

use super::CommandBarRow;
use crate::{
    l10n,
    ui::{AppInput, folder_actions::FolderInput, message_move::MoveContext},
};

fn act(action: RowAction, enabled: bool) -> CommandItem {
    CommandItem {
        command: Command::Act { action },
        enabled,
        target: None,
        confirm: action == RowAction::PermanentlyDelete,
        submenu: None,
    }
}

/// The core's bar over `selected` rows: what `command_bar` answers outside Trash, toggles
/// naming their affirmative halves.
fn bar(enabled: bool, delete: RowAction) -> CommandBar {
    CommandBar {
        sections: vec![
            CommandSection {
                items: vec![
                    act(delete, enabled),
                    act(RowAction::Archive, enabled),
                    act(RowAction::MoveToFolder, enabled),
                    act(RowAction::Flag, enabled),
                    act(RowAction::MarkRead, enabled),
                ],
            },
            CommandSection {
                items: vec![CommandItem {
                    command: Command::Sync,
                    enabled: true,
                    target: None,
                    confirm: false,
                    submenu: None,
                }],
            },
        ],
        menu: vec![act(RowAction::MarkAsSpam, enabled)],
    }
}

/// The bar draws the core's items in its order, and nothing of its own: no Select all, no Clear
/// selection, no Delete permanently beside Delete (rules 3 and 6). With nothing selected every
/// action is disabled and keeps its place; Sync never is (rule 5).
pub(crate) fn the_bar_draws_the_cores_items_in_order_and_adds_none() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    row.render(&bar(false, RowAction::Delete), MoveContext::default());

    assert_eq!(
        row.labels(),
        [
            l10n::action_delete(),
            l10n::action_archive(),
            l10n::action_move(),
            l10n::action_flag(),
            l10n::action_mark_read(),
            l10n::action_refresh(),
        ]
    );
    for index in 0..5 {
        assert!(
            !row.button(index).is_sensitive(),
            "{} over nothing",
            row.labels()[index]
        );
    }
    let sync = row.button(5);
    assert!(
        sync.is_sensitive(),
        "Sync acts on the mailbox, not the selection"
    );
    sync.emit_clicked();
    assert!(matches!(receiver.recv_sync(), Some(AppInput::SyncPressed)));

    // A selection: what the core enables responds, and a pick is the core's own item.
    row.render(&bar(true, RowAction::Delete), MoveContext::default());
    let delete = row.button(0);
    assert!(delete.is_sensitive());
    assert!(!delete.has_css_class("destructive-action"));
    delete.emit_clicked();
    assert!(matches!(
        receiver.recv_sync(),
        Some(AppInput::BarPick(item)) if *item == act(RowAction::Delete, true)
    ));
    assert!(row.action_enabled("item-0"), "the menu's copy responds too");

    // In Trash, Delete permanently stands in Delete's place, and the pick carries the question.
    row.render(
        &bar(true, RowAction::PermanentlyDelete),
        MoveContext::default(),
    );
    assert_eq!(row.labels()[0], l10n::action_delete_permanently());
    assert_eq!(row.labels().len(), 6, "in Delete's place, never beside it");
    let purge = row.button(0);
    assert!(purge.has_css_class("destructive-action"));
    purge.emit_clicked();
    assert!(matches!(
        receiver.recv_sync(),
        Some(AppInput::BarPick(item)) if item.confirm
    ));
    assert!(
        std::ptr::eq(delete.as_ptr().cast::<u8>(), purge.as_ptr().cast::<u8>()),
        "a bar of the same shape is relabelled in place, so a focused item keeps its focus"
    );
}

/// Items leave from the end, Sync first, into ⋯ in bar order with the bar's dividers between
/// groups, and Report always stands there past them (rule 4). The ⋯ button is drawn only while
/// its menu holds something.
pub(crate) fn items_that_do_not_fit_move_from_the_end_into_the_menu() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    row.render(&bar(true, RowAction::Delete), MoveContext::default());
    let overflow = row.overflow();

    overflow.sense(10_000);
    assert_eq!(overflow.shown(), 6, "a wide window stands every item");
    assert!(overflow.more_shown(), "Report always stands in the menu");
    assert_eq!(
        overflow.menu(),
        [vec![l10n::action_mark_as_spam().to_owned()]]
    );

    overflow.sense(0);
    assert_eq!(overflow.shown(), 0, "nothing fits beside ⋯");
    assert_eq!(
        overflow.menu(),
        [
            vec![
                l10n::action_delete().to_owned(),
                l10n::action_archive().to_owned(),
                l10n::action_move().to_owned(),
                l10n::action_flag().to_owned(),
                l10n::action_mark_read().to_owned(),
            ],
            vec![l10n::action_refresh().to_owned()],
            vec![l10n::action_mark_as_spam().to_owned()],
        ],
        "in bar order, grouped as on the bar, the extras last"
    );

    // Somewhere in between, measured rather than counted: as wide as the first two need.
    let two = natural(&row.button(0)) + natural(&row.button(1)) + natural(&row.button(2)) / 2;
    overflow.sense(two + natural_more());
    let shown = overflow.shown();
    assert!((1..6).contains(&shown), "{shown} items stand");
    let menu = overflow.menu();
    assert_eq!(
        menu.first()
            .and_then(|group| group.first())
            .map(String::as_str),
        Some(row.labels()[shown].as_str()),
        "the menu starts with the first item that did not fit"
    );

    // Without extras, ⋯ is drawn only while something has moved there.
    let mut plain = bar(true, RowAction::Delete);
    plain.menu.clear();
    row.render(&plain, MoveContext::default());
    overflow.sense(10_000);
    assert!(!overflow.more_shown(), "an empty menu has no button");
    overflow.sense(0);
    assert!(overflow.more_shown());
}

/// A refresh the core says is running turns Sync into a spinner and holds it, and it comes back
/// when the refresh ends (`docs/sync-progress.md`).
pub(crate) fn sync_shows_a_running_refresh_and_is_held_meanwhile() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    row.render(&bar(false, RowAction::Delete), MoveContext::default());
    let sync = row.button(5);
    assert!(sync.is_sensitive());

    row.show_refresh(ControlState {
        enabled: false,
        running: true,
    });
    assert!(
        !sync.is_sensitive(),
        "a running refresh is not pressed again"
    );
    assert!(!row.action_enabled("item-5"));
    assert!(!row.button(0).is_sensitive(), "the rest is as it was");

    // A redraw from the core keeps it running.
    row.render(&bar(false, RowAction::Delete), MoveContext::default());
    assert!(!sync.is_sensitive());

    row.show_refresh(ControlState {
        enabled: true,
        running: false,
    });
    assert!(sync.is_sensitive());
    assert!(row.action_enabled("item-5"));
}

/// New Mail stands over the folder pane, in a slot as wide as that pane, so the actions start at
/// the list's leading edge and move with the divider (rule 2).
pub(crate) fn new_mail_leads_the_bar_as_wide_as_the_folder_pane() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    let pane = gtk::Paned::new(gtk::Orientation::Horizontal);
    pane.set_position(260);
    row.follow(&pane);
    assert_eq!(row.lead().size_request().0, 260);
    pane.set_position(410);
    assert_eq!(row.lead().size_request().0, 410, "it follows the divider");

    let compose = row.compose();
    assert!(compose.has_css_class("suggested-action"));
    assert_eq!(
        compose.parent().as_ref(),
        Some(row.lead().upcast_ref::<gtk::Widget>())
    );
    compose.emit_clicked();
    assert!(matches!(receiver.recv_sync(), Some(AppInput::BeginNew)));
}

fn natural(widget: &impl IsA<gtk::Widget>) -> i32 {
    widget.measure(gtk::Orientation::Horizontal, -1).1
}

fn natural_more() -> i32 {
    let more = gtk::MenuButton::new();
    more.set_icon_name(crate::ui::icons::MORE);
    natural(&more) + 8
}

/// Labels in ⋯ opens the core's submenu in the menu's place, titled Labels with no ellipsis; held,
/// it is the plain item (`docs/labels.md`, rule 27).
pub(crate) fn labels_in_the_menu_opens_its_submenu_where_the_core_gives_one() {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    let mut labelled = bar(true, RowAction::Delete);
    labelled.menu.push(CommandItem {
        submenu: Some(crate::ui::labels_submenu::tests::submenu()),
        ..act(RowAction::Labels, true)
    });
    row.render(&labelled, MoveContext::default());
    let overflow = row.overflow();
    overflow.sense(10_000);
    assert_eq!(
        overflow.menu(),
        [vec![
            l10n::action_mark_as_spam().to_owned(),
            l10n::action_labels_menu().to_owned(),
        ]]
    );

    let mut held = bar(false, RowAction::Delete);
    held.menu.push(CommandItem {
        submenu: Some(crate::ui::labels_submenu::tests::submenu()),
        ..act(RowAction::Labels, false)
    });
    row.render(&held, MoveContext::default());
    assert_eq!(
        overflow.menu(),
        [vec![
            l10n::action_mark_as_spam().to_owned(),
            l10n::action_labels().to_owned(),
        ]]
    );
}

/// Move opens its submenu, the core's folders over the selection, as a menu of its own under the
/// button; a folder picked there moves the selection. It responds where the core says it does,
/// and nothing of the bar's own holds it back.
pub(crate) fn move_opens_its_submenu_over_the_selection() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let row = CommandBarRow::new(&sender);
    let window = gtk::Window::builder().child(row.widget()).build();
    let mut moving = bar(true, RowAction::Delete);
    moving.sections[0].items[2].submenu = Some(crate::ui::move_submenu::tests::submenu());
    let selected = vec![SelectedRow::Message {
        account: "work".to_owned(),
        key: "m1".to_owned(),
    }];
    row.render(&moving, MoveContext::new(selected.clone()));
    let button = row.button(2);
    assert!(button.is_sensitive());

    button.emit_clicked();
    let popover = std::iter::successors(button.first_child(), gtk::Widget::next_sibling)
        .find_map(|child| child.downcast::<gtk::Popover>().ok())
        .expect("Move opens a menu under its button");
    let clients = crate::ui::mail_actions::tests::button(popover.upcast_ref(), "Clients")
        .expect("the recent folder, with no way back above it");
    clients.emit_clicked();
    // Read behind a sentinel, so a missing pick fails rather than blocks.
    sender.emit(AppInput::KeepEditing);
    let mut picked = Vec::new();
    while let Some(input) = receiver.recv_sync() {
        match input {
            AppInput::KeepEditing => break,
            AppInput::Folder(pick) => picked.push(pick),
            _ => {}
        }
    }
    assert!(matches!(
        picked.as_slice(),
        [FolderInput::MoveRows { rows, key, .. }] if rows == &selected && key == "Clients"
    ));
    window.destroy();
}
