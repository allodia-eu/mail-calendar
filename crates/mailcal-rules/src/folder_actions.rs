//! What each folder row lets the user do, how a folder is worded when it is deleted, whether a
//! name can be given to a folder, and what the pane says when a change is refused.
//!
//! The queued changes the engine's outbox holds are in `mailcal-viewmodel`'s `folder_changes`.

use std::collections::{BTreeMap, BTreeSet};

use engine_core::{
    ids::MailboxId,
    mail::{Mailbox, MailboxKind, MailboxNameError, validate_mailbox_name},
};

use crate::{FolderDelete, FolderRole, FolderRow};

/// Marks the folders of an account whose folders are labels (Gmail's): deleting one removes the
/// label and its sublabels from every message and keeps the mail, so a client words it so
/// (`FolderDelete::Label`). Only a label the person made counts (`MailboxKind::Label`): the
/// account refuses to delete any other, so it keeps its wording. A folder with a role is the
/// app's own to place and is left as it is. Call after [`stamp_folder_actions`].
pub fn mark_label_folders(rows: &mut [FolderRow], mailboxes: &[Mailbox]) {
    let labels: BTreeSet<&str> = mailboxes
        .iter()
        .filter(|mailbox| mailbox.kind == MailboxKind::Label)
        .map(|mailbox| mailbox.id.as_str())
        .collect();
    for row in rows
        .iter_mut()
        .filter(|row| row.role.is_none() && labels.contains(row.key.as_str()))
    {
        row.delete = FolderDelete::Label;
    }
}

/// Fills in what each row lets the user do, walking the rows in the depth-first order
/// [`sorted_folder_rows`](crate::sorted_folder_rows) gives them, so every folder is stamped
/// after the one it is drawn inside.
///
/// `manages_folders` is the account's: whether its provider can change the tree at all.
/// Dropping mail needs no such capability; every provider that syncs mail can move it.
/// `accepts_folders` and `accepts_messages` arrive holding what the server allows
/// (`Mailbox::accepts_children` and `Mailbox::selectable`, set by
/// [`sorted_folder_rows`](crate::sorted_folder_rows)), so a folder the server will not build in
/// or file mail in is never offered as one, whatever its role.
pub fn stamp_folder_actions(
    rows: &mut [FolderRow],
    manages_folders: bool,
    pending: &BTreeSet<String>,
) {
    // Per key already stamped: whether it is pending, and whether a folder inside it is in
    // Trash (it is Trash, or sits in it).
    let mut seen: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for row in rows.iter_mut() {
        let (parent_pending, parent_in_trash) = row
            .parent
            .as_ref()
            .and_then(|parent| seen.get(parent))
            .copied()
            .unwrap_or_default();
        row.pending = parent_pending || pending.contains(&row.key);
        row.in_trash = parent_in_trash;
        row.delete = if row.in_trash {
            FolderDelete::Permanent
        } else {
            FolderDelete::Trash
        };
        let own_trash = row.role == Some(FolderRole::Trash);
        seen.insert(row.key.clone(), (row.pending, row.in_trash || own_trash));

        row.editable = manages_folders && row.role.is_none() && !row.pending;
        row.accepts_folders = row.accepts_folders
            && manages_folders
            && !row.pending
            && !row.in_trash
            && !matches!(
                row.role,
                Some(
                    FolderRole::Trash
                        | FolderRole::Junk
                        | FolderRole::Drafts
                        | FolderRole::Important
                        | FolderRole::Other
                )
            );
        // Junk takes mail through a report, never a move (`docs/reporting.md`), and Drafts and
        // the virtual folders are not somewhere mail is filed.
        row.accepts_messages = row.accepts_messages
            && !row.pending
            && !matches!(
                row.role,
                Some(
                    FolderRole::Junk
                        | FolderRole::Drafts
                        | FolderRole::Important
                        | FolderRole::Other
                )
            );
    }
}

/// Whether a name can be given to a folder, answered while the user is still typing
/// (`MailcalApp::check_folder_name`). Enable the dialog's confirm button only on `Valid`, and
/// say why otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify))]
pub enum FolderNameCheck {
    /// The name can be used.
    Valid,
    /// The name is empty.
    Empty,
    /// The name starts or ends with a space.
    Surrounded,
    /// The name carries a control character.
    Control,
    /// The name carries `/`, which most servers read as a level of the tree.
    Separator,
    /// A folder beside it already has that name, compared without case.
    Taken,
}

/// Checks `name` for a folder inside `parent` (`None`: the top of the account's tree),
/// against the rules every transport shares and the folders already there. `renaming` is the
/// folder being renamed, which may keep its own name.
///
/// Compared without case because a server that folds case refuses the collision, and two
/// folders a user cannot tell apart are a mistake either way.
#[must_use]
pub fn check_folder_name(
    folders: &[Mailbox],
    parent: Option<&str>,
    name: &str,
    renaming: Option<&str>,
) -> FolderNameCheck {
    if let Err(err) = validate_mailbox_name(name) {
        return match err {
            MailboxNameError::Empty => FolderNameCheck::Empty,
            MailboxNameError::Surrounded => FolderNameCheck::Surrounded,
            MailboxNameError::Control => FolderNameCheck::Control,
            MailboxNameError::Separator => FolderNameCheck::Separator,
        };
    }
    let wanted = name.to_lowercase();
    let taken = folders.iter().any(|folder| {
        folder.parent.as_ref().map(MailboxId::as_str) == parent
            && Some(folder.id.as_str()) != renaming
            && folder.name.to_lowercase() == wanted
    });
    if taken {
        FolderNameCheck::Taken
    } else {
        FolderNameCheck::Valid
    }
}

/// A folder change the server refused or never confirmed, held until the user dismisses it or
/// makes another change. It reaches a client as the `FolderChangeRefused` notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderNotice {
    /// The account whose folder it was.
    pub account: String,
    /// The folder's name as the user last saw it, or the name they asked for on a create.
    pub folder: String,
    /// What the user asked for.
    pub action: FolderAction,
    /// Why it did not happen, or that nobody knows whether it did.
    pub problem: FolderProblem,
}

/// A change to the folder tree, as the user thinks of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum FolderAction {
    /// Making a folder.
    Create,
    /// Renaming one.
    Rename,
    /// Moving one inside another, or to the top.
    Move,
    /// Deleting one: into Trash, or for good from inside it.
    Delete,
}

/// Why a folder change did not happen, or is not known to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum FolderProblem {
    /// The folder was changed, moved or removed elsewhere since this device last saw it, so
    /// the change was not applied over it.
    ChangedElsewhere,
    /// The server refused it.
    Refused,
    /// The server may have made it, and did not say so. It is not repeated; the folder list, read
    /// again, shows what became of it.
    Unconfirmed,
}

#[cfg(test)]
#[path = "folder_actions_tests.rs"]
mod tests;
