//! The Move submenu drawn from the core's answer. Called from the crate's single `gtk::init` test
//! (see [`crate::ui::mailbox::tests`]).

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    FolderRole, FolderStep, MoveFolder, RowSubmenu, SelectedRow, SubmenuItem, SubmenuSection,
};

use super::{draw, path_words};
use crate::ui::{AppInput, folder_actions::FolderInput};

fn folder(key: &str, parent: Option<&str>, destination: bool, enabled: bool) -> MoveFolder {
    MoveFolder {
        key: key.to_owned(),
        name: key.to_owned(),
        role: None,
        path: parent
            .map(|parent| FolderStep {
                name: parent.to_owned(),
                role: None,
            })
            .into_iter()
            .collect(),
        parent: parent.map(str::to_owned),
        destination,
        enabled,
    }
}

/// Recent: Clients. The tree: Archive holding 2025, which nothing would move to, and Projects,
/// which takes no mail, holding Clients.
pub(crate) fn submenu() -> RowSubmenu {
    let tree = [
        folder("Archive", None, true, true),
        folder("2025", Some("Archive"), true, false),
        folder("Projects", None, false, false),
        folder("Clients", Some("Projects"), true, true),
    ];
    RowSubmenu {
        sections: vec![
            SubmenuSection {
                items: vec![SubmenuItem::RecentFolder {
                    recent: tree[3].clone(),
                }],
            },
            SubmenuSection {
                items: tree
                    .into_iter()
                    .map(|folder| SubmenuItem::Folder { folder })
                    .collect(),
            },
        ],
    }
}

fn children(menu: &gtk::Box) -> Vec<gtk::Widget> {
    std::iter::successors(menu.first_child(), gtk::Widget::next_sibling).collect()
}

/// What each item reads, `-` for a separator.
fn words(menu: &gtk::Box) -> Vec<String> {
    children(menu)
        .iter()
        .map(|widget| {
            if widget.is::<gtk::Separator>() {
                return "-".to_owned();
            }
            let content = widget.clone().downcast::<gtk::Button>().unwrap().child();
            let label = content
                .and_then(|content| {
                    std::iter::successors(content.first_child(), gtk::Widget::next_sibling)
                        .find_map(|child| child.downcast::<gtk::Label>().ok())
                })
                .expect("every item has its word");
            label.text().into()
        })
        .collect()
}

fn press(menu: &gtk::Box, index: usize) {
    children(menu)[index]
        .clone()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
}

/// What the submenu sent, read behind a sentinel so a missing pick fails rather than blocks.
fn sent(
    sender: &relm4::Sender<AppInput>,
    receiver: &relm4::Receiver<AppInput>,
) -> Vec<FolderInput> {
    sender.emit(AppInput::KeepEditing);
    let mut picks = Vec::new();
    while let Some(input) = receiver.recv_sync() {
        match input {
            AppInput::KeepEditing => break,
            AppInput::Folder(pick) => picks.push(pick),
            _ => {}
        }
    }
    picks
}

/// The recent folders, then the tree's top; a folder holding others opens them in the menu's
/// place, itself first where mail may go there, and its way back returns to the level it came
/// from. A folder nothing would move to stays drawn and does not respond; a pick moves the rows
/// the menu was asked about.
pub(crate) fn a_folder_holding_others_opens_them_and_a_pick_moves_the_rows() {
    let (sender, receiver) = relm4::channel::<AppInput>();
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let rows = vec![SelectedRow::Message {
        account: "work".to_owned(),
        key: "m1".to_owned(),
    }];
    let went_back = Rc::new(Cell::new(0));
    let counting = Rc::clone(&went_back);
    draw(
        &menu,
        &submenu(),
        &rows,
        Some(Rc::new(move || counting.set(counting.get() + 1))),
        &sender,
    );
    let top = ["Move", "-", "Clients", "-", "Archive", "Projects"];
    assert_eq!(words(&menu), top);

    press(&menu, 4);
    assert_eq!(words(&menu), ["Archive", "-", "Archive", "-", "2025"]);
    assert!(
        !children(&menu)[4].is_sensitive(),
        "nothing would move to 2025"
    );
    press(&menu, 0);
    assert_eq!(words(&menu), top, "back to the level Archive opened from");
    assert_eq!(went_back.get(), 0);

    press(&menu, 5);
    assert_eq!(
        words(&menu),
        ["Projects", "-", "Clients"],
        "Projects takes no mail, so it only opens"
    );
    press(&menu, 2);
    assert!(matches!(
        sent(&sender, &receiver).as_slice(),
        [FolderInput::MoveRows { rows: moved, account, key }]
            if moved == &rows && account == "work" && key == "Clients"
    ));

    press(&menu, 0);
    press(&menu, 0);
    assert_eq!(went_back.get(), 1, "the top's way back leaves the submenu");
}

/// A folder is read out by its path, each folder named as the pane names it.
pub(crate) fn a_folder_reads_out_its_path() {
    let mut inbox_child = folder("Receipts", Some("INBOX"), true, true);
    inbox_child.path[0].role = Some(FolderRole::Inbox);
    assert_eq!(path_words(&inbox_child), "Inbox / Receipts");
    assert_eq!(path_words(&folder("Archive", None, true, true)), "Archive");
}
