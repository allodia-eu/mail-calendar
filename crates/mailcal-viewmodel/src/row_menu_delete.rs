//! What Delete is on a row menu: the move to Trash, or in its place the delete for good.
//!
//! It moves to Trash. Only what is thrown away already, or is on an account with no Trash, it
//! deletes for good, so nothing is lost by one click outside Trash, and Trash itself can still be
//! emptied. A message in Trash and in another folder too is thrown away in the list of Trash and
//! nowhere else: in the other folder's list, Delete takes it out of that folder.

use engine_core::ids::MailboxId;

use super::{Fact, Found, RowMenuItem, item};
use crate::row_reach::RowAction;

/// Delete's item over one row, acting on `own` when the row is one message.
pub(super) fn delete_item(row: &Found<'_>, own: Option<&Fact<'_>>) -> RowMenuItem {
    let (action, enabled) = row.delete();
    RowMenuItem {
        stays_elsewhere: action == RowAction::PermanentlyDelete && row.stays_elsewhere(),
        ..item(action, enabled, own)
    }
}

/// Delete's item over several rows. It goes to Trash while anything selected can; only a
/// selection that is all thrown away already (or on accounts with no Trash) is deleted for good.
pub(super) fn delete_item_over(rows: &[Found<'_>]) -> RowMenuItem {
    let deletes: Vec<(RowAction, bool)> = rows.iter().map(Found::delete).collect();
    let for_good = deletes
        .iter()
        .all(|(action, _)| *action == RowAction::PermanentlyDelete);
    let delete = if for_good {
        RowAction::PermanentlyDelete
    } else {
        RowAction::Delete
    };
    let enabled = deletes
        .iter()
        .any(|&(action, enabled)| action == delete && enabled);
    RowMenuItem {
        stays_elsewhere: for_good && rows.iter().any(Found::stays_elsewhere),
        ..item(delete, enabled, None)
    }
}

impl Found<'_> {
    /// What Delete does here, and whether it takes anything.
    fn delete(&self) -> (RowAction, bool) {
        // Folders not known yet (no Inbox found) say nothing about a Trash being absent.
        let Some(places) = self.places.filter(|p| p.inbox.is_some()) else {
            return (RowAction::Delete, false);
        };
        let taken = !self.moving(None).is_empty();
        match places.trash.as_ref() {
            None => (RowAction::PermanentlyDelete, taken),
            Some(trash) if self.leaves_for(trash) => (RowAction::Delete, true),
            Some(_) if taken => (RowAction::PermanentlyDelete, true),
            Some(_) => (RowAction::Delete, false),
        }
    }

    /// Whether anything here is still to be thrown away.
    fn leaves_for(&self, trash: &MailboxId) -> bool {
        if self.in_trash_list {
            self.moving(None).iter().any(|m| !m.filed_in(trash))
        } else {
            !self.moving(Some(trash)).is_empty()
        }
    }

    /// Whether something a delete for good takes is in a folder beside Trash too.
    fn stays_elsewhere(&self) -> bool {
        let Some((places, trash)) = self.places.and_then(|p| Some((p, p.trash.as_ref()?))) else {
            return false;
        };
        self.moving(None).iter().any(|m| {
            m.filed_in(trash) && places.any_beside_trash(&mut m.folders.iter().map(String::as_str))
        })
    }
}

#[cfg(all(test, feature = "engine"))]
#[path = "row_menu_delete_tests.rs"]
mod tests;
