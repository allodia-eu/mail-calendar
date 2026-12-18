//! The Move submenu of a row menu and of the command bar (`docs/row-actions.md`, rule 11;
//! `docs/folder-pane.md`, rule 24), drawn as the core built it: the folders the account's mail last
//! went to, then its tree, a folder holding others opening them with itself first. Each folder
//! reads as the pane names it, without an icon, as GNOME's menus draw none; its accessible name is
//! its path. The core decides every folder and whether it responds; a pick moves the rows there.

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{MoveFolder, RowSubmenu, SelectedRow, SubmenuItem, SubmenuSection};

use super::{
    AppInput,
    folder_actions::FolderInput,
    folder_menu,
    folder_names::folder_label,
    row_submenu::{self, Back, account_of, close_menu},
};
use crate::l10n;

/// The rows a pick moves, and where it is sent.
#[derive(Clone)]
struct Picks {
    rows: Rc<Vec<SelectedRow>>,
    input: relm4::Sender<AppInput>,
}

/// Draws `submenu` over `rows` into `menu`, in place of what it held (`row_submenu::begin`).
pub(crate) fn draw(
    menu: &gtk::Box,
    submenu: &RowSubmenu,
    rows: &[SelectedRow],
    back: Option<Back>,
    sender: &relm4::Sender<AppInput>,
) {
    let picks = Picks {
        rows: Rc::new(rows.to_vec()),
        input: sender.clone(),
    };
    draw_top(menu, &Rc::new(submenu.sections.clone()), back, &picks);
}

fn draw_top(
    menu: &gtk::Box,
    sections: &Rc<Vec<SubmenuSection>>,
    back: Option<Back>,
    picks: &Picks,
) {
    let up = row_submenu::begin(menu, l10n::action_move(), back.clone());
    let here: Back = {
        let (menu, sections, picks) = (menu.clone(), Rc::clone(sections), picks.clone());
        Rc::new(move || draw_top(&menu, &sections, back.clone(), &picks))
    };
    for (index, section) in sections.iter().enumerate() {
        if index > 0 || up.is_some() {
            menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        let tree: Rc<Vec<MoveFolder>> = Rc::new(
            section
                .items
                .iter()
                .filter_map(|item| match item {
                    SubmenuItem::Folder { folder } => Some(folder.clone()),
                    _ => None,
                })
                .collect(),
        );
        for item in &section.items {
            match item {
                SubmenuItem::RecentFolder { recent } => menu.append(&leaf(recent, picks)),
                SubmenuItem::Folder { folder } if folder.parent.is_none() => {
                    menu.append(&entry(folder, &tree, menu, &here, picks));
                }
                _ => {}
            }
        }
    }
    row_submenu::focus(menu, up);
}

/// The level `folder` opens: itself first where mail may be moved there, then what it holds.
fn draw_level(
    menu: &gtk::Box,
    folder: &MoveFolder,
    tree: &Rc<Vec<MoveFolder>>,
    back: Back,
    picks: &Picks,
) {
    let up = row_submenu::begin(menu, &words(folder), Some(Rc::clone(&back)));
    let here: Back = {
        let (menu, folder, tree, picks) =
            (menu.clone(), folder.clone(), Rc::clone(tree), picks.clone());
        Rc::new(move || draw_level(&menu, &folder, &tree, Rc::clone(&back), &picks))
    };
    menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    if folder.destination {
        menu.append(&leaf(folder, picks));
        menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    }
    for child in inside(tree, folder) {
        menu.append(&entry(child, tree, menu, &here, picks));
    }
    row_submenu::focus(menu, up);
}

/// A folder of the tree: one that holds others opens them, any other is picked.
fn entry(
    folder: &MoveFolder,
    tree: &Rc<Vec<MoveFolder>>,
    menu: &gtk::Box,
    here: &Back,
    picks: &Picks,
) -> gtk::Button {
    if inside(tree, folder).next().is_none() {
        return leaf(folder, picks);
    }
    let button = row_submenu::opener(&words(folder));
    button.update_property(&[AccessibleProperty::Label(&path_words(folder))]);
    let (menu, folder, tree, here, picks) = (
        menu.clone(),
        folder.clone(),
        Rc::clone(tree),
        Rc::clone(here),
        picks.clone(),
    );
    button.connect_clicked(move |_| draw_level(&menu, &folder, &tree, Rc::clone(&here), &picks));
    button
}

/// A folder the rows are moved to when it is picked; it responds where the core says it does.
fn leaf(folder: &MoveFolder, picks: &Picks) -> gtk::Button {
    let button = folder_menu::menu_item(&words(folder));
    button.update_property(&[AccessibleProperty::Label(&path_words(folder))]);
    button.set_sensitive(folder.enabled);
    let (key, picks) = (folder.key.clone(), picks.clone());
    button.connect_clicked(move |button| {
        close_menu(button);
        let Some(account) = picks.rows.first().map(account_of) else {
            return;
        };
        picks.input.emit(AppInput::Folder(FolderInput::MoveRows {
            rows: picks.rows.to_vec(),
            account,
            key: key.clone(),
        }));
    });
    button
}

fn inside<'a>(
    tree: &'a [MoveFolder],
    folder: &'a MoveFolder,
) -> impl Iterator<Item = &'a MoveFolder> {
    tree.iter()
        .filter(move |child| child.parent.as_deref() == Some(folder.key.as_str()))
}

/// The folder as the pane names it.
fn words(folder: &MoveFolder) -> String {
    folder_label(folder.role.as_ref(), &folder.name)
}

/// The folders it sits inside, then itself, each as the pane names it: "Archive / 2025".
fn path_words(folder: &MoveFolder) -> String {
    folder
        .path
        .iter()
        .map(|step| folder_label(step.role.as_ref(), &step.name))
        .chain(std::iter::once(words(folder)))
        .collect::<Vec<_>>()
        .join(" / ")
}

#[cfg(test)]
#[path = "move_submenu_tests.rs"]
pub(super) mod tests;
