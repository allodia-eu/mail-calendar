//! The buttons a row shows while a pointer rests on it (`docs/row-actions.md`, rule 10).
//!
//! They are two of the row menu's own items, never decided beside it: which half of the flag
//! toggle is on offer, whether Delete is Delete permanently and whether either responds are the
//! menu's answers, so the buttons and the menu under a right click cannot disagree.

use crate::{
    row_menu::{RowMenu, RowMenuItem},
    row_reach::RowAction,
};

/// What a row's hover buttons do, in the order they stand: the flag toggle, then Delete.
const HOVER: [&[RowAction]; 2] = [
    &[RowAction::Flag, RowAction::Unflag],
    &[RowAction::Delete, RowAction::PermanentlyDelete],
];

/// The items a row shows as buttons while a pointer rests on it, taken from its `menu` in the
/// order they stand: the flag toggle, then Delete (Delete permanently in Trash, which asks
/// first, as it does from the menu). An item the menu does not hold is left out, so a row with
/// an empty menu shows none.
#[must_use]
pub fn row_hover(menu: &RowMenu) -> Vec<RowMenuItem> {
    HOVER
        .iter()
        .filter_map(|actions| {
            menu.sections
                .iter()
                .flatten()
                .find(|item| actions.contains(&item.action))
                .cloned()
        })
        .collect()
}
