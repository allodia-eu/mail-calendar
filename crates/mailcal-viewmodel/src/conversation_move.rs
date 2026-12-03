//! Which of a conversation's messages a move takes, and where they go (`docs/row-actions.md`,
//! rule 4).
//!
//! Archive and Delete on a conversation row move the conversation, except what stays put: Sent
//! copies, drafts, and anything already in the destination. The row menu, which enables a move
//! from the snapshot, and the batch write, which makes it from the store, both ask `moves`.
//! Pure over `engine-core` types, so a host without the engine facade decides it exactly as the
//! native app does.

use engine_core::{
    ids::{MailboxId, ProviderKey},
    mail::{Mailbox, MailboxRole},
};

use crate::places::{move_target, sent_ids};

/// One message of a conversation, as much of it as deciding its move needs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConversationMessage {
    /// The message's provider key.
    pub key: ProviderKey,
    /// The folders it is filed in.
    pub mailboxes: Vec<MailboxId>,
    /// Whether it carries the engine's draft keyword, which every transport's own tell is
    /// normalised onto. Never told by a folder's name.
    pub draft: bool,
}

#[cfg(feature = "engine")]
impl ConversationMessage {
    /// The facts of a stored message.
    #[must_use]
    pub fn of(row: &engine_api::MailListRow) -> Self {
        Self {
            key: row.mail.key.clone(),
            mailboxes: row.mailboxes.clone(),
            draft: crate::row_reach::is_draft(row),
        }
    }
}

/// The folders a conversation's move is made to: the roles a move has a meaning for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MoveRole {
    /// Archive: the account's Archive.
    Archive,
    /// Delete: the account's Trash.
    Trash,
}

impl MoveRole {
    /// The SPECIAL-USE role of the folder the move lands in.
    #[must_use]
    pub fn mailbox_role(self) -> MailboxRole {
        match self {
            Self::Archive => MailboxRole::Archive,
            Self::Trash => MailboxRole::Trash,
        }
    }
}

/// A conversation's move: the messages it takes and the folder they go to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConversationMove {
    /// The folder the messages go to.
    pub target: MailboxId,
    /// The messages that move, in the order the conversation listed them.
    pub messages: Vec<ProviderKey>,
}

/// Why a conversation's move takes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum NoMove {
    /// The account has no folder for the role ([`move_target`] finds none).
    NoFolder,
    /// Every message stays put: a Sent copy, a draft, or already in the folder.
    NothingQualifies,
}

/// Whether a conversation's move leaves this member where it is.
///
/// Two kinds of message never leave with the conversation. A copy filed in Sent stays in Sent,
/// so reopening the conversation from wherever it went still shows both sides; and a draft stays
/// a draft where its composer will look for it, so deleting a conversation never throws away
/// unfinished writing. `draft` is whether the member is a draft, `folders` the folders it is
/// filed in, `kept` the account's Sent folders ([`sent_ids`](crate::sent_ids)).
///
/// Only a **conversation's** members are judged here. A message row the user picked out by
/// itself moves wherever they sent it: they named that one message.
#[must_use]
pub fn stays_put(draft: bool, folders: &[MailboxId], kept: &[MailboxId]) -> bool {
    stays_put_by_key(draft, folders.iter().map(|id| id.key().as_str()), kept)
}

/// [`stays_put`] over the keys of the folders a message is filed in, as a snapshot row lists
/// them.
fn stays_put_by_key<'a>(
    draft: bool,
    mut folders: impl Iterator<Item = &'a str>,
    kept: &[MailboxId],
) -> bool {
    draft || folders.any(|folder| kept.iter().any(|kept| kept.key().as_str() == folder))
}

/// Whether a move to `destination` takes one message, filed in the folders keyed `folders`.
///
/// A conversation's member that stays put ([`stays_put`]) does not move; a message row the user
/// named does, wherever it is. Either way a message already in `destination` has nowhere to go.
/// A permanent delete has no destination (`None`). The one rule the row menu and the write share.
pub(crate) fn moves<'a>(
    conversation: bool,
    draft: bool,
    mut folders: impl Iterator<Item = &'a str> + Clone,
    kept: &[MailboxId],
    destination: Option<&MailboxId>,
) -> bool {
    !(conversation && stays_put_by_key(draft, folders.clone(), kept))
        && destination
            .is_none_or(|destination| !folders.any(|folder| folder == destination.key().as_str()))
}

/// The messages of a conversation a move to `destination` takes: all of them except drafts,
/// anything filed in one of the `kept` folders (the account's Sent), and anything already in
/// `destination`. The row menu enables a move by the same rule. Keeps the order of `messages`.
#[must_use]
pub fn conversation_moves(
    messages: &[ConversationMessage],
    kept: &[MailboxId],
    destination: Option<&MailboxId>,
) -> Vec<ProviderKey> {
    messages
        .iter()
        .filter(|message| {
            let folders = message.mailboxes.iter().map(|id| id.key().as_str());
            moves(true, message.draft, folders, kept, destination)
        })
        .map(|message| message.key.clone())
        .collect()
}

/// A conversation's Archive or Delete: the folder [`move_target`] resolves for `role` from
/// `mailboxes`, and the messages [`conversation_moves`] takes there, the account's Sent folders
/// ([`sent_ids`](crate::sent_ids)) kept.
///
/// # Errors
///
/// [`NoMove::NoFolder`] when the account has no such folder, and [`NoMove::NothingQualifies`]
/// when every message stays put.
pub fn conversation_move_to_role(
    messages: &[ConversationMessage],
    mailboxes: &[Mailbox],
    role: MoveRole,
) -> Result<ConversationMove, NoMove> {
    let target = move_target(mailboxes, &role.mailbox_role()).ok_or(NoMove::NoFolder)?;
    let moving = conversation_moves(messages, &sent_ids(mailboxes), Some(&target.id));
    if moving.is_empty() {
        return Err(NoMove::NothingQualifies);
    }
    Ok(ConversationMove {
        target: target.id.clone(),
        messages: moving,
    })
}

#[cfg(test)]
#[path = "conversation_move_tests.rs"]
mod tests;
