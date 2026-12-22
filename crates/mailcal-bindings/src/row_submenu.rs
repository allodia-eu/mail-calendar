//! What a row menu item or a command bar item opens beside it (`docs/row-actions.md`, rule 11):
//! drawn as a submenu under the item's own label. Mirrors `mailcal_viewmodel::RowSubmenu`.

use mailcal_viewmodel::{RowSubmenu as AppSubmenu, SubmenuItem as AppItem};

use crate::records::labels::PickerLabel;

/// One item of a submenu.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
#[expect(
    clippy::large_enum_variant,
    reason = "a UniFFI enum carries its records by value: a box has no foreign form"
)]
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
        }
    }
}
