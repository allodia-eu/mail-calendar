//! Which of an account's folders a rule files into: the two questions every folder in the editor
//! and in a rule's summary goes through, so that how an account names a folder in a rule (IMAP
//! by path, JMAP and Gmail by id, any of them by role) is decided in one place and never guessed
//! here.

use engine_api::{Mailbox, RuleMailbox, RuleVocabulary};
use mailcal_rules::{
    FolderRole, folder_paths, folder_role, mail_rules::RuleFolder, mailbox_role_to_folder_role,
    sorted_folder_rows,
};

/// The folder a rule written to this account files into `mailbox`, one of the account's
/// `folders`, by; `None` where no rule on it can (a level that holds no mail, a virtual
/// collection, a role the account does not file into and no other way to name it).
fn rule_mailbox_for(
    mailbox: &Mailbox,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<RuleMailbox> {
    RuleMailbox::for_folder(mailbox, folders, vocabulary)
}

/// Which of `folders` the folder a read rule names is, or `None` where it is none of them: a role
/// several folders hold, or no folder holds, and a folder the account no longer has.
fn folder_of_rule_mailbox<'a>(
    named: &RuleMailbox,
    folders: &'a [Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<&'a Mailbox> {
    named.folder_in(folders, vocabulary)
}

/// The account's folders in the folder pane's order, each as a rule shows it.
fn listed(folders: &[Mailbox]) -> impl Iterator<Item = RuleFolder> {
    let rows = sorted_folder_rows(folders);
    let paths = folder_paths(&rows);
    rows.into_iter().zip(paths).map(|(row, path)| RuleFolder {
        key: row.key,
        name: row.name,
        path,
        role: row.role,
        depth: row.depth,
    })
}

/// The folders a rule on this account may file into, in the folder pane's order.
pub(super) fn offered(folders: &[Mailbox], vocabulary: &RuleVocabulary) -> Vec<RuleFolder> {
    listed(folders)
        .filter(|folder| named_by(&folder.key, folders, vocabulary).is_some())
        .collect()
}

/// The folder a read rule names, as a summary or an editor row shows it.
pub(super) fn shown(
    named: &RuleMailbox,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<RuleFolder> {
    let mailbox = folder_of_rule_mailbox(named, folders, vocabulary)?;
    // The pane leaves some folders out (a JMAP all-mail mailbox); a rule naming one still names
    // it.
    listed(folders)
        .find(|folder| folder.key == mailbox.id.as_str())
        .or_else(|| {
            Some(RuleFolder {
                key: mailbox.id.as_str().to_owned(),
                name: mailbox.name.clone(),
                path: mailbox.name.clone(),
                role: folder_role(mailbox).filter(|role| *role != FolderRole::Other),
                depth: 0,
            })
        })
}

/// The folder `key` names, as a rule written to this account files into it.
pub(super) fn named_by(
    key: &str,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<RuleMailbox> {
    let mailbox = folders.iter().find(|mailbox| mailbox.id.as_str() == key)?;
    rule_mailbox_for(mailbox, folders, vocabulary)
}

/// How a folder a rule names and the account does not list is shown: the path the rule names it
/// by, or a role a client can name, as it names that role's folder. Neither: a folder the account
/// no longer has.
pub(super) fn unlisted(named: &RuleMailbox) -> (Option<String>, Option<FolderRole>) {
    match named {
        RuleMailbox::Path(path) => (Some(path.as_str().to_owned()), None),
        RuleMailbox::Role(role) => {
            let role = mailbox_role_to_folder_role(role);
            (None, (role != FolderRole::Other).then_some(role))
        }
        _ => (None, None),
    }
}

/// The folder an editor action row shows: its key only where the editor offers that folder, else
/// whatever names it for a client (the folder's own name where the account has it, the path the
/// rule names it by, or a role a client can name).
#[derive(Debug, Default)]
pub(super) struct RowFolder {
    pub(super) key: Option<String>,
    pub(super) name: Option<String>,
    pub(super) path: Option<String>,
    pub(super) role: Option<FolderRole>,
    /// The row was read from the server and names a folder nothing here names: one the account
    /// no longer has, or one that resolves to no folder.
    pub(super) gone: bool,
}

/// How `row` shows its folder, against the account's `folders`.
pub(super) fn row_folder(
    row: &super::draft::ActionRow,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> RowFolder {
    if !row.kind.names_folder() {
        return RowFolder::default();
    }
    let offered = |key: &str| named_by(key, folders, vocabulary).is_some();
    if let Some(key) = row.folder.as_deref().filter(|key| offered(key)) {
        return RowFolder {
            key: Some(key.to_owned()),
            ..RowFolder::default()
        };
    }
    let Some(engine_api::Action::FileInto { mailbox, .. }) = &row.original else {
        return RowFolder::default();
    };
    if let Some(folder) = shown(mailbox, folders, vocabulary) {
        return RowFolder {
            name: Some(folder.path),
            role: folder.role,
            ..RowFolder::default()
        };
    }
    let (path, role) = unlisted(mailbox);
    RowFolder {
        gone: path.is_none() && role.is_none(),
        path,
        role,
        ..RowFolder::default()
    }
}
