//! The Move submenu (`docs/row-actions.md`, rule 11; `docs/folder-pane.md`, rule 24): the folders
//! a row menu's Move offers for mail of one account, the recent ones first, then the account's
//! tree, decided here so every client lists the same folders.

use std::collections::{HashMap, HashSet};

use engine_core::ids::MailboxId;

use crate::{
    folders::{FolderRole, FolderRow},
    row_menu::{Found, MenuMessage, RowMenuItem},
    row_menu_offers::AccountOffers,
    row_reach::RowAction,
    row_submenu::{RowSubmenu, SubmenuItem},
};

/// How many recent folders the Move submenu lists.
pub const RECENT_MOVES: usize = 5;

/// How many recent folders an account keeps: more than it lists, so the submenu stays full while
/// the folder on screen, or one that went, is left out of it.
const RECENT_KEPT: usize = 2 * RECENT_MOVES;

/// Puts `folder` first in `recent`, an account's recent destinations newest first, keeping
/// `RECENT_KEPT` of them. Returns whether anything changed.
pub fn remember_folder(recent: &mut Vec<String>, folder: &str) -> bool {
    if recent.first().is_some_and(|newest| newest == folder) {
        return false;
    }
    recent.retain(|known| known != folder);
    recent.insert(0, folder.to_owned());
    recent.truncate(RECENT_KEPT);
    true
}

/// A folder a folder sits inside, as a path names it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FolderStep {
    /// The folder's own name.
    pub name: String,
    /// Its role, which a client words in place of the name.
    pub role: Option<FolderRole>,
}

/// A folder the Move submenu offers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveFolder {
    /// The folder's key in its account: what `FolderIntent::MoveMessages` names.
    pub key: String,
    /// The folder's own name.
    pub name: String,
    /// Its role, which picks its icon and which a client words in place of the name.
    pub role: Option<FolderRole>,
    /// The folders it sits inside, outermost first: what its accessible name and a recent
    /// folder's tooltip read, each folder named as the pane names it.
    pub path: Vec<FolderStep>,
    /// The folder the tree draws it inside, by key; `None` at the top. A folder that holds
    /// others opens their submenu, itself first where it is a destination.
    pub parent: Option<String>,
    /// Whether mail may be moved here. A folder that may not is listed only because one inside
    /// it may, and then only opens its submenu.
    pub destination: bool,
    /// Whether choosing it moves anything: never where it is no destination, nor where every
    /// message it would take is there already or stays put (`docs/row-actions.md`, rule 4).
    pub enabled: bool,
}

/// The Move submenu over mail of one account whose folders are `folders`, in the pane's order:
/// up to [`RECENT_MOVES`] of `recent` (the account's last destinations, newest first) that are
/// still destinations, then every destination and each folder holding one, in the pane's order
/// with every folder open. A destination is a folder that takes mail, other than `showing`, the
/// folder the list is on. `moves` says whether moving the rows into a folder, by key, takes
/// anything. Empty where the account has no destination.
#[must_use]
pub fn move_submenu(
    folders: &[FolderRow],
    showing: Option<&str>,
    recent: &[String],
    moves: &dyn Fn(&str) -> bool,
) -> RowSubmenu {
    let by_key: HashMap<&str, &FolderRow> =
        folders.iter().map(|row| (row.key.as_str(), row)).collect();
    let takes = |row: &FolderRow| row.accepts_messages && Some(row.key.as_str()) != showing;
    let mut shown: HashSet<&str> = HashSet::new();
    for row in folders.iter().filter(|row| takes(row)) {
        let mut key = Some(row.key.as_str());
        // Stops at a folder already shown, whose own parents are then shown too; that also ends
        // a chain that loops.
        while let Some(current) = key.filter(|current| shown.insert(current)) {
            key = by_key.get(current).and_then(|row| row.parent.as_deref());
        }
    }
    let entry = |row: &FolderRow| MoveFolder {
        key: row.key.clone(),
        name: row.name.clone(),
        role: row.role,
        path: path(row, &by_key),
        parent: row.parent.clone(),
        destination: takes(row),
        enabled: takes(row) && moves(&row.key),
    };
    let recent: Vec<SubmenuItem> = recent
        .iter()
        .filter_map(|key| by_key.get(key.as_str()).copied())
        .filter(|row| takes(row))
        .take(RECENT_MOVES)
        .map(|row| SubmenuItem::RecentFolder(Box::new(entry(row))))
        .collect();
    let tree: Vec<SubmenuItem> = folders
        .iter()
        .filter(|row| shown.contains(row.key.as_str()))
        .map(|row| SubmenuItem::Folder(Box::new(entry(row))))
        .collect();
    RowSubmenu {
        sections: [recent, tree]
            .into_iter()
            .filter(|section| !section.is_empty())
            .collect(),
    }
}

/// The folders `row` sits inside, outermost first. A chain that loops ends where it would repeat.
fn path(row: &FolderRow, by_key: &HashMap<&str, &FolderRow>) -> Vec<FolderStep> {
    let mut seen = HashSet::from([row.key.as_str()]);
    let mut steps = Vec::new();
    let mut parent = row.parent.as_deref();
    while let Some(folder) = parent
        .filter(|key| seen.insert(key))
        .and_then(|key| by_key.get(key))
    {
        steps.push(FolderStep {
            name: folder.name.clone(),
            role: folder.role,
        });
        parent = folder.parent.as_deref();
    }
    steps.reverse();
    steps
}

/// The menu's Move to folder over `rows`, all of one account: its submenu is [`move_submenu`]
/// over that account's folders, and it responds where some folder in it does.
pub(crate) fn move_item(
    rows: &[&Found<'_>],
    offers: AccountOffers<'_>,
    target: Option<MenuMessage>,
) -> RowMenuItem {
    let first = rows[0];
    let folders = first
        .folders
        .map_or(&[][..], |tree| tree.folders.as_slice());
    let moves = |key: &str| {
        MailboxId::try_from(key)
            .is_ok_and(|folder| rows.iter().any(|row| !row.moving(Some(&folder)).is_empty()))
    };
    let recent = first
        .folders
        .map_or_else(Vec::new, |tree| (offers.recent_folders)(&tree.account_id));
    let submenu = move_submenu(folders, first.showing, &recent, &moves);
    let enabled = submenu
        .sections
        .iter()
        .flatten()
        .any(|item| matches!(item, SubmenuItem::Folder(folder) if folder.enabled));
    RowMenuItem {
        action: RowAction::MoveToFolder,
        enabled,
        target,
        submenu: Some(submenu),
    }
}

#[cfg(test)]
#[path = "move_submenu_tests.rs"]
mod tests;
