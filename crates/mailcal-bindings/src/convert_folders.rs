//! The folder-tree changes: the FFI [`FolderIntent`] into the core's. Split from `convert` to keep
//! each file under the 500-line limit.

use engine_api::AccountId;
use mailcal_app::{FolderIntent as AppFolderIntent, FolderRef, MessageRef, RowRef, ThreadRef};

use crate::{FolderIntent, SelectedRow};

/// Binds every folder action's account and key into one [`FolderRef`] at the boundary, as
/// `Intent::SelectFolder` does, so no change can name a key without its account. A malformed
/// reference drops the whole intent: moving three of four dropped rows is worse than none.
pub(crate) fn folder_intent(intent: FolderIntent) -> Result<AppFolderIntent, String> {
    let folder = |account: &str, key: String| {
        FolderRef::from_parts(account, key).ok_or_else(|| "invalid folder reference".to_owned())
    };
    Ok(match intent {
        FolderIntent::Create {
            account,
            parent,
            name,
        } => AppFolderIntent::Create {
            account: AccountId::try_from(account.as_str())
                .map_err(|_| "invalid account id".to_owned())?,
            parent,
            name,
        },
        FolderIntent::Rename { account, key, name } => AppFolderIntent::Rename {
            folder: folder(&account, key)?,
            name,
        },
        FolderIntent::Move {
            account,
            key,
            parent,
        } => AppFolderIntent::Move {
            folder: folder(&account, key)?,
            parent,
        },
        FolderIntent::Delete { account, key } => AppFolderIntent::Delete(folder(&account, key)?),
        FolderIntent::MoveMessages { rows, account, key } => AppFolderIntent::MoveMessages {
            rows: rows
                .into_iter()
                .map(row_ref)
                .collect::<Result<Vec<_>, _>>()?,
            folder: folder(&account, key)?,
        },
    })
}

fn row_ref(row: SelectedRow) -> Result<RowRef, String> {
    match row {
        SelectedRow::Message { account, key } => MessageRef::from_parts(&account, key)
            .map(RowRef::Message)
            .ok_or_else(|| "invalid message reference".to_owned()),
        SelectedRow::Thread { account, thread_id } => ThreadRef::from_parts(&account, thread_id)
            .map(RowRef::Thread)
            .ok_or_else(|| "invalid thread reference".to_owned()),
    }
}

#[cfg(test)]
#[path = "convert_folders_tests.rs"]
mod tests;
