//! What a row menu item or a command bar item opens beside it (`docs/row-actions.md`, rule 11):
//! drawn as a submenu under the item's own label. Mirrors `mailcal_viewmodel::RowSubmenu`.

use mailcal_viewmodel::{
    FolderStep as AppStep, MoveFolder as AppFolder, RowSubmenu as AppSubmenu,
    SubmenuItem as AppItem,
};

use crate::{records::labels::PickerLabel, records_folders::FolderRole};

/// One item of a submenu.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SubmenuItem {
    /// A label of the rows' account, drawn checked, unchecked or mixed by its `state`. A pick
    /// dispatches `Intent::MessageLabels` with `Set` over the rows the menu was asked about, as
    /// the picker's row does (`adds_on_press`).
    Label {
        /// The label, its look and its state over the rows.
        label: PickerLabel,
    },
    /// New label…: ask for a name, then dispatch `MessageLabelsIntent::NewOn` over the rows.
    NewLabel,
    /// Manage labels…: open Settings → Labels on the rows' account.
    ManageLabels,
    /// A folder the account's mail was last moved to, drawn by its name with its path as its
    /// accessible name. A pick dispatches `FolderIntent::MoveMessages` over the rows.
    RecentFolder {
        /// The folder. Not `folder`: C# names a field after it, beside the `Folder` variant.
        recent: MoveFolder,
    },
    /// A folder of the account's tree, drawn inside its `parent`'s submenu: a folder that holds
    /// others opens them, itself first where it is a `destination`. A pick dispatches
    /// `FolderIntent::MoveMessages` over the rows.
    Folder {
        /// The folder.
        folder: MoveFolder,
    },
}

/// A folder on a folder's path.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FolderStep {
    /// Its own name.
    pub name: String,
    /// Its role, worded in place of the name.
    pub role: Option<FolderRole>,
}

/// A folder the Move submenu offers. Mirrors `mailcal_viewmodel::MoveFolder`.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MoveFolder {
    /// Its key in its account, which `FolderIntent::MoveMessages` names.
    pub key: String,
    /// Its own name.
    pub name: String,
    /// Its role: its icon, and worded in place of the name.
    pub role: Option<FolderRole>,
    /// The folders it sits inside, outermost first.
    pub path: Vec<FolderStep>,
    /// The folder the tree draws it inside, by key; `None` at the top.
    pub parent: Option<String>,
    /// Whether mail may be moved here; one that may not only opens its submenu.
    pub destination: bool,
    /// Whether choosing it moves anything.
    pub enabled: bool,
}

/// One section of a submenu: the items between two separators.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SubmenuSection {
    /// The items, in order; never empty.
    pub items: Vec<SubmenuItem>,
}

/// A submenu, drawn in place of a dialog the item would otherwise open.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct RowSubmenu {
    /// The sections, in order.
    pub sections: Vec<SubmenuSection>,
}

impl From<AppSubmenu> for RowSubmenu {
    fn from(submenu: AppSubmenu) -> Self {
        Self {
            sections: submenu
                .sections
                .into_iter()
                .map(|items| SubmenuSection {
                    items: items.into_iter().map(SubmenuItem::from).collect(),
                })
                .collect(),
        }
    }
}

impl From<AppItem> for SubmenuItem {
    fn from(item: AppItem) -> Self {
        match item {
            AppItem::Label(label) => Self::Label {
                label: (*label).into(),
            },
            AppItem::NewLabel => Self::NewLabel,
            AppItem::ManageLabels => Self::ManageLabels,
            AppItem::RecentFolder(folder) => Self::RecentFolder {
                recent: (*folder).into(),
            },
            AppItem::Folder(folder) => Self::Folder {
                folder: (*folder).into(),
            },
        }
    }
}

impl From<AppFolder> for MoveFolder {
    fn from(folder: AppFolder) -> Self {
        Self {
            key: folder.key,
            name: folder.name,
            role: folder.role.map(Into::into),
            path: folder.path.into_iter().map(FolderStep::from).collect(),
            parent: folder.parent,
            destination: folder.destination,
            enabled: folder.enabled,
        }
    }
}

impl From<AppStep> for FolderStep {
    fn from(step: AppStep) -> Self {
        Self {
            name: step.name,
            role: step.role.map(Into::into),
        }
    }
}
