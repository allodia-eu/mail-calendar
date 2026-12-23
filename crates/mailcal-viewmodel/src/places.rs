//! Which of an account's folders a move lands in, and which hold its Sent mail
//! (`docs/row-actions.md`).
//!
//! Pure over `engine-core` mailboxes, so a host without the engine facade (a browser) resolves
//! a move exactly as the native app's writes do. The conventional names are a table that grows
//! with each locale the product ships in, which is why they sit apart from the move rules.

use engine_core::{
    ids::{AccountId, MailboxId},
    mail::{Mailbox, MailboxKind, MailboxRole},
};

use crate::row_reach::AccountPlaces;

/// The folder a move to `role` (Trash, Archive, Junk, Inbox) lands in: the one with that RFC 6154
/// SPECIAL-USE role, else one with a conventional name for it, else, **for Archive only**, the
/// account's `\All` mailbox. `None` when none resolves.
///
/// The `\All` fallback is for a server with no Archive folder that lists an all-mail mailbox
/// (IMAP on Gmail): archiving there is leaving the Inbox, and the archived message's home is All
/// Mail. Without it both earlier lookups miss and archive does nothing. (The engine's own Gmail
/// adapter presents that home as an Archive, which the role lookup finds.) It comes last, so a
/// server that tags or names a real Archive still wins: it can only turn a no-op into a move,
/// never redirect one.
#[must_use]
pub fn move_target<'a>(mailboxes: &'a [Mailbox], role: &MailboxRole) -> Option<&'a Mailbox> {
    mailboxes
        .iter()
        .find(|mailbox| mailbox.role.as_ref() == Some(role))
        .or_else(|| {
            mailboxes
                .iter()
                .find(|mailbox| folder_name_matches_role(&mailbox.name, role))
        })
        .or_else(|| {
            (role == &MailboxRole::Archive)
                .then(|| {
                    mailboxes
                        .iter()
                        .find(|mailbox| mailbox.role.as_ref() == Some(&MailboxRole::All))
                })
                .flatten()
        })
}

/// Whether `name` is a conventional folder name for `role`, for a server that does not advertise
/// the SPECIAL-USE role (common for Archive). Matches the leaf of a hierarchical name
/// (`INBOX.Archive`) case-insensitively, across the locales the product ships in. Only the move
/// targets (Trash, Archive, Junk) and Sent are matched; it is asked only after the role lookup
/// misses, so it never overrides a folder the server tagged.
fn folder_name_matches_role(name: &str, role: &MailboxRole) -> bool {
    let leaf = name.rsplit(['/', '.', '\\']).next().unwrap_or(name).trim();
    let candidates: &[&str] = match role {
        MailboxRole::Archive => &[
            "archive",
            "archives",
            "archief",
            "archieven",
            "archiv",
            "archivio",
            "archivo",
            "arkiv",
        ],
        MailboxRole::Trash => &[
            "trash",
            "deleted",
            "deleted items",
            "deleted messages",
            "bin",
            "prullenbak",
            "papierkorb",
            "corbeille",
            "cestino",
            "papelera",
        ],
        MailboxRole::Sent => &[
            "sent",
            "sent items",
            "sent messages",
            "sent mail",
            "verzonden",
            "verzonden items",
            "gesendet",
            "gesendete",
            "envoyés",
            "inviata",
            "enviados",
        ],
        MailboxRole::Junk => &[
            "junk",
            "junk email",
            "spam",
            "ongewenste mail",
            "ongewenste e-mail",
            "spamordner",
            "courrier indésirable",
            "posta indesiderata",
            "correo no deseado",
        ],
        _ => return false,
    };
    candidates
        .iter()
        .any(|candidate| leaf.eq_ignore_ascii_case(candidate))
}

/// The account's Sent folders: every one with the role, and every one with a name that says Sent.
pub fn sent_mailboxes(mailboxes: &[Mailbox]) -> impl Iterator<Item = &Mailbox> {
    mailboxes.iter().filter(|mailbox| {
        mailbox.role.as_ref() == Some(&MailboxRole::Sent)
            || folder_name_matches_role(&mailbox.name, &MailboxRole::Sent)
    })
}

/// The account's Sent folders ([`sent_mailboxes`]): a conversation's move takes nothing out of
/// any of them.
#[must_use]
pub fn sent_ids(mailboxes: &[Mailbox]) -> Vec<MailboxId> {
    sent_mailboxes(mailboxes)
        .map(|mailbox| mailbox.id.clone())
        .collect()
}

/// Where `account`'s moves land, resolved by [`move_target`] as the writes resolve them, for the
/// row menu to ask whether a move would take anything. `folders_are_labels` is whether the
/// account's folders are its labels (Gmail's), which a message in Trash keeps; `None` when it is
/// not known, as for an account that is not connected.
#[must_use]
pub fn account_places(
    account: &AccountId,
    mailboxes: &[Mailbox],
    folders_are_labels: Option<bool>,
) -> AccountPlaces {
    let key = |role: MailboxRole| move_target(mailboxes, &role).map(|mailbox| mailbox.id.clone());
    let trash = key(MailboxRole::Trash);
    let purge_leaves = mailboxes
        .iter()
        .find(|mailbox| mailbox.role == Some(MailboxRole::Trash))
        .filter(|_| folders_are_labels == Some(false))
        .map(|mailbox| mailbox.id.clone());
    let beside_trash = places(mailboxes)
        .filter(|mailbox| folders_are_labels != Some(true) && Some(&mailbox.id) != trash.as_ref())
        .map(|mailbox| mailbox.id.clone())
        .collect();
    AccountPlaces {
        account: account.as_str().to_owned(),
        inbox: key(MailboxRole::Inbox),
        archive: key(MailboxRole::Archive),
        trash,
        junk: key(MailboxRole::Junk),
        kept: sent_ids(mailboxes),
        beside_trash,
        purge_leaves,
    }
}

/// The folders that are places: neither a label nor a view over mail filed elsewhere (Important,
/// Flagged, All), which a message is never moved out of.
fn places(mailboxes: &[Mailbox]) -> impl Iterator<Item = &Mailbox> {
    mailboxes.iter().filter(|mailbox| {
        mailbox.kind == MailboxKind::Folder
            && !matches!(
                mailbox.role,
                Some(MailboxRole::Important | MailboxRole::Flagged | MailboxRole::All)
            )
    })
}

/// The folder a message is moved **out of**, so that a move takes it out of the place it is shown
/// in and leaves everything else it carries alone, its labels above all (`docs/labels.md`,
/// "Moves keep labels").
///
/// `filed` is where the store has the message. The source is always a place, never a label or a
/// view over mail filed elsewhere (Important, Flagged, All):
///
/// 1. `shown`, the folder the list is showing (a key), when the message is filed there;
/// 2. else the account's Inbox, when it is filed there;
/// 3. else the first place it is filed in, in the order of `mailboxes`.
///
/// `None` when it is filed in no place (a Gmail message with only labels), where the move cannot
/// say what it leaves, and for a move to Trash: either way the message leaves every folder.
#[must_use]
pub fn move_source(
    mailboxes: &[Mailbox],
    filed: &[MailboxId],
    shown: Option<&str>,
    destination: &MailboxId,
) -> Option<MailboxId> {
    if move_target(mailboxes, &MailboxRole::Trash).is_some_and(|trash| trash.id == *destination) {
        return None;
    }
    let places: Vec<&Mailbox> = places(mailboxes)
        .filter(|mailbox| filed.iter().any(|id| id.key() == mailbox.id.key()))
        .collect();
    let in_view = shown.and_then(|key| places.iter().find(|m| m.id.key().as_str() == key));
    let inbox = || {
        places
            .iter()
            .find(|mailbox| mailbox.role.as_ref() == Some(&MailboxRole::Inbox))
    };
    in_view
        .or_else(inbox)
        .or_else(|| places.first())
        .map(|mailbox| mailbox.id.clone())
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
