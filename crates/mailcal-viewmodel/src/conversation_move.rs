//! Which of a conversation's messages a move takes, and where they go (`docs/row-actions.md`,
//! rule 4).
//!
//! Archive and Delete on a conversation row move the conversation, except what stays put: Sent
//! copies, drafts, and anything already in the destination. Pure over `engine-core` types, so a
//! host without the engine facade decides it exactly as the native batch write does.

use engine_core::{
    ids::{MailboxId, ProviderKey},
    mail::{Mailbox, MailboxRole},
};

use crate::{
    places::{move_target, sent_keys},
    row_reach::stays_put,
};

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

/// The messages of a conversation a move takes: all of them except those that stay put
/// ([`stays_put`]: drafts and anything filed in one of the `kept` folders, the account's Sent),
/// and those already in `destination`. A permanent delete has no destination (`None`), so only
/// the first rule applies. Keeps the order of `messages`.
#[must_use]
pub fn conversation_moves(
    messages: &[ConversationMessage],
    kept: &[String],
    destination: Option<&MailboxId>,
) -> Vec<ProviderKey> {
    messages
        .iter()
        .filter(|message| {
            let folders = message.mailboxes.iter().map(|id| id.key().as_str());
            !stays_put(message.draft, folders, kept)
        })
        .filter(|message| {
            destination.is_none_or(|destination| {
                !message
                    .mailboxes
                    .iter()
                    .any(|id| id.key() == destination.key())
            })
        })
        .map(|message| message.key.clone())
        .collect()
}

/// A conversation's move to the account's folder with `role` (Archive for Archive, Trash for
/// Delete): the folder [`move_target`] resolves from `mailboxes`, and the messages
/// [`conversation_moves`] takes there, the account's Sent folders kept.
///
/// # Errors
///
/// [`NoMove::NoFolder`] when the account has no such folder, and [`NoMove::NothingQualifies`]
/// when every message stays put.
pub fn conversation_move_to_role(
    messages: &[ConversationMessage],
    mailboxes: &[Mailbox],
    role: &MailboxRole,
) -> Result<ConversationMove, NoMove> {
    let target = move_target(mailboxes, role).ok_or(NoMove::NoFolder)?;
    let moving = conversation_moves(messages, &sent_keys(mailboxes), Some(&target.id));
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
