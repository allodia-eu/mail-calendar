//! Which of an account's folders a rule files into: the two questions every folder in the editor
//! and in a rule's summary goes through, so that how an account names a folder in a rule (IMAP
//! by path, JMAP and Gmail by id, any of them by role) is decided in one place and never guessed
//! here.

use engine_core::{
    mail::Mailbox,
    rules::{RuleMailbox, RuleVocabulary},
};
use mailcal_viewmodel::{rules::RuleFolder, sorted_folder_rows};

/// The folder a rule written to this account files into `mailbox` by, one of the account's
/// `folders`, or `None` where no rule on it can: the engine's `RuleMailbox::for_folder`. The
/// whole list is asked because a role names a folder only where that folder alone holds it.
///
/// The engine at this pin does not answer it, so no folder is offered and every folder a rule
/// names reads as one the account does not list.
pub(super) fn rule_mailbox_for(
    _mailbox: &Mailbox,
    _folders: &[Mailbox],
    _vocabulary: &RuleVocabulary,
) -> Option<RuleMailbox> {
    None
}

/// Which of `folders` the folder a read rule names is, or `None` where it is none of them: the
/// engine's `RuleMailbox::folder_in`.
///
/// The engine at this pin does not answer it, so this finds none.
pub(super) fn folder_of_rule_mailbox<'a>(
    _named: &RuleMailbox,
    _folders: &'a [Mailbox],
    _vocabulary: &RuleVocabulary,
) -> Option<&'a Mailbox> {
    None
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
    listed(folders).find(|folder| folder.key == mailbox.id.as_str())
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
