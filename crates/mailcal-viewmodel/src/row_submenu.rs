//! What a row menu item opens beside it rather than in a dialog (`docs/row-actions.md`, rule 11):
//! its submenu, decided here with the menu so every client draws the same one.
//!
//! Labels carries one: each of the account's labels with whether the rows carry it, then New
//! label… and Manage labels… (`docs/labels.md`, "Applying"). So does Move to folder: the recent
//! folders, then the account's tree ([`move_submenu`](crate::move_submenu)).

use crate::{
    label_picker::{PickerLabel, label_picker},
    label_rows::RowLabels,
    labels::LabelLook,
    move_submenu::MoveFolder,
    row_menu::{MenuMessage, RowMenuItem},
    row_reach::RowAction,
};

/// One item of a submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum SubmenuItem {
    /// A label of the rows' account with whether the rows carry it, drawn checked, unchecked or
    /// mixed. Pressed, it does what the picker's row does ([`PickerLabel::adds_on_press`]).
    Label(Box<PickerLabel>),
    /// Make a label and put it on the rows: a client asks for its name.
    NewLabel,
    /// Open Settings → Labels on the rows' account.
    ManageLabels,
    /// A folder the rows were last moved to, drawn by its name with its path as its accessible
    /// name. Pressed, it moves the rows there.
    RecentFolder(Box<MoveFolder>),
    /// A folder of the account's tree, drawn inside its parent's submenu. Pressed, it moves the
    /// rows there.
    Folder(Box<MoveFolder>),
}

/// A submenu: its items in order, grouped into the sections a client separates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RowSubmenu {
    /// The sections, in order; never an empty one.
    pub sections: Vec<Vec<SubmenuItem>>,
}

/// The Labels submenu over messages of `account` that carry `carried`, one entry per message:
/// `listed` in the account's order, then any label a message carries that the list lacks, each
/// with its state over the messages; then New label… and Manage labels….
#[must_use]
pub fn labels_submenu(account: &str, listed: &[LabelLook], carried: &[&RowLabels]) -> RowSubmenu {
    let ids: Vec<Vec<String>> = carried
        .iter()
        .map(|labels| labels.all.iter().map(|look| look.id.clone()).collect())
        .collect();
    let mut unlisted: Vec<LabelLook> = Vec::new();
    for look in carried.iter().flat_map(|labels| &labels.all) {
        if !unlisted.iter().any(|seen| seen.id == look.id) {
            unlisted.push(look.clone());
        }
    }
    let labels: Vec<SubmenuItem> = label_picker(account, listed, &unlisted, &ids, None)
        .labels
        .into_iter()
        .map(|label| SubmenuItem::Label(Box::new(label)))
        .collect();
    let mut sections = Vec::new();
    if !labels.is_empty() {
        sections.push(labels);
    }
    sections.push(vec![SubmenuItem::NewLabel, SubmenuItem::ManageLabels]);
    RowSubmenu { sections }
}

/// The row menu's Labels item over messages of `account` that carry `carried`, acting on
/// `target` where it is about one message: its submenu is [`labels_submenu`].
pub(crate) fn labels_item<'a>(
    account: &str,
    listed: &[LabelLook],
    carried: impl Iterator<Item = &'a RowLabels>,
    target: Option<MenuMessage>,
) -> RowMenuItem {
    let carried: Vec<&RowLabels> = carried.collect();
    RowMenuItem {
        action: RowAction::Labels,
        enabled: true,
        target,
        submenu: Some(labels_submenu(account, listed, &carried)),
    }
}

#[cfg(test)]
#[path = "row_submenu_tests.rs"]
mod tests;
