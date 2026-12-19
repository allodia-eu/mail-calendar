//! Folder changes the server has not confirmed yet.
//!
//! A change to the folder tree goes through the engine's outbox and, offline, can wait there
//! for hours. The store holds only what the server has confirmed, so the pane draws the queued
//! changes over it ([`with_folder_changes`]) and marks each row they touch as
//! [`pending`](FolderRow::pending): the user sees the folder they made, and nothing lets them
//! build on a key that may still move.

use std::collections::BTreeSet;

use engine_api::{Mailbox, MailboxChange, MailboxId};

/// One folder change still in the account's outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedFolderChange {
    /// The outbox op carrying it.
    pub op: u64,
    /// What the user asked for.
    pub change: MailboxChange,
}

/// The key a folder that is still being made is drawn under, until the server gives it one.
#[must_use]
pub fn pending_folder_key(op: u64) -> String {
    format!("pending-folder:{op}")
}

/// The stored folders with every queued change drawn over them, and the keys those changes
/// touch.
///
/// A queued create becomes a folder under [`pending_folder_key`]; a rename, move or trash puts
/// the folder where the user put it; a permanent delete takes the folder and everything inside
/// it off the list. A change naming a folder the list does not hold draws nothing: the engine
/// will refuse it when it runs.
#[must_use]
pub fn with_folder_changes(
    stored: &[Mailbox],
    queued: &[QueuedFolderChange],
) -> (Vec<Mailbox>, BTreeSet<String>) {
    let mut folders = stored.to_vec();
    let mut pending = BTreeSet::new();
    for QueuedFolderChange { op, change } in queued {
        match change {
            MailboxChange::Create { name, parent } => {
                let key = pending_folder_key(*op);
                if let Ok(id) = MailboxId::try_from(key.as_str()) {
                    let mut made = Mailbox::new(id, name.clone());
                    made.parent.clone_from(parent);
                    folders.push(made);
                    pending.insert(key);
                }
            }
            MailboxChange::Update {
                target,
                name,
                parent,
                ..
            } => {
                if let Some(folder) = folders.iter_mut().find(|m| &m.id == target) {
                    folder.name.clone_from(name);
                    folder.parent.clone_from(parent);
                    pending.insert(target.as_str().to_owned());
                }
            }
            MailboxChange::Trash { target, trash, .. } => {
                if let Some(folder) = folders.iter_mut().find(|m| &m.id == target) {
                    folder.parent = Some(trash.clone());
                    pending.insert(target.as_str().to_owned());
                }
            }
            MailboxChange::Delete { target } => {
                let gone = subtree(&folders, target);
                folders.retain(|m| !gone.contains(m.id.as_str()));
            }
        }
    }
    (folders, pending)
}

/// `root` and every folder beneath it, by key.
fn subtree(folders: &[Mailbox], root: &MailboxId) -> BTreeSet<String> {
    let mut gone = BTreeSet::from([root.as_str().to_owned()]);
    // Each round adds the next level down; a list can be no deeper than it is long.
    for _ in 0..folders.len() {
        let before = gone.len();
        for folder in folders {
            if folder
                .parent
                .as_ref()
                .is_some_and(|parent| gone.contains(parent.as_str()))
            {
                gone.insert(folder.id.as_str().to_owned());
            }
        }
        if gone.len() == before {
            break;
        }
    }
    gone
}

#[cfg(test)]
#[path = "folder_changes_tests.rs"]
mod tests;
