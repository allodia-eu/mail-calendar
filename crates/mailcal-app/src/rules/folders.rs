//! Which of an account's folders a rule files into: the two questions every folder in the editor
//! and in a rule's summary goes through, so that how an account names a folder in a rule (IMAP
//! by path, JMAP and Gmail by id, any of them by role) is decided in one place and never guessed
//! here.

use engine_api::{Mailbox, RuleMailbox, RuleVocabulary};
use mailcal_viewmodel::{
    FolderRole, folder_role, mailbox_role_to_folder_role, rules::RuleFolder, sorted_folder_rows,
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
    sorted_folder_rows(folders)
        .into_iter()
        .map(|row| RuleFolder {
            key: row.key,
            name: row.name,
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
