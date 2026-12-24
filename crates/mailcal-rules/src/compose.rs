//! What a composer is doing, and what a stored message was when it was written.

use engine_core::ids::MessageIdHeader;

/// What the composer is doing: its heading, and the signature slot it seeds from.
///
/// A reopened message is told apart by its own standard headers: one that answers a message
/// (`In-Reply-To`) is a reply, one that only continues a conversation (`References`) a forward.
/// Which reply a stored one was is not something any header says, so it reopens as a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeKind {
    /// A new message.
    New,
    /// A reply to the sender.
    Reply,
    /// A reply to everyone on the original.
    ReplyAll,
    /// A forward.
    Forward,
}

/// The headers that place a message in its conversation. A reply names the message it answers; a
/// forward carries only the chain, because it continues the conversation without answering anyone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Threading {
    /// The message it answers.
    pub in_reply_to: Option<MessageIdHeader>,
    /// The conversation before it, oldest first.
    pub references: Vec<MessageIdHeader>,
}

/// The conversation a stored message belongs to, read off its headers: its `In-Reply-To`, and
/// its `References`.
#[must_use]
pub fn threading_of(
    in_reply_to: Option<&MessageIdHeader>,
    references: &[MessageIdHeader],
) -> Option<Threading> {
    (in_reply_to.is_some() || !references.is_empty()).then(|| Threading {
        in_reply_to: in_reply_to.cloned(),
        references: references.to_vec(),
    })
}

/// What a stored message was. One in a conversation is a forward when its subject says so, or when
/// it only continues the conversation without answering a message; otherwise one that answers a
/// message is a reply. No header says which reply it was.
///
/// The subject is asked because the headers alone cannot tell: Thunderbird and Outlook both set
/// `In-Reply-To` on a forward, to the message forwarded. Only a message already in a conversation
/// is asked, so a new message whose subject happens to open with one of these words stays new.
#[must_use]
pub fn kind_of(threading: Option<&Threading>, subject: &str) -> ComposeKind {
    match threading {
        Some(_) if opens_as_forward(subject) => ComposeKind::Forward,
        Some(Threading {
            in_reply_to: Some(_),
            ..
        }) => ComposeKind::Reply,
        Some(_) => ComposeKind::Forward,
        None => ComposeKind::New,
    }
}

/// The prefixes a forward's subject opens with in the clients a draft may come from: `Fwd:` from
/// this app and Thunderbird, `FW:` from Outlook, and Outlook's own translations of it.
const FORWARD_PREFIXES: [&str; 7] = ["fwd", "fw", "wg", "tr", "rv", "enc", "doorst"];

fn opens_as_forward(subject: &str) -> bool {
    subject.split_once(':').is_some_and(|(prefix, _)| {
        FORWARD_PREFIXES.contains(&prefix.trim().to_ascii_lowercase().as_str())
    })
}

#[cfg(test)]
mod tests {
    use engine_core::ids::MessageIdHeader;

    use super::{ComposeKind, Threading, kind_of};

    fn threading(answers: bool) -> Threading {
        let parent = MessageIdHeader::new("parent@remote").unwrap();
        Threading {
            in_reply_to: answers.then(|| parent.clone()),
            references: vec![parent],
        }
    }

    #[test]
    fn a_stored_message_is_the_kind_its_headers_and_subject_say() {
        assert_eq!(
            kind_of(Some(&threading(true)), "Re: Plans"),
            ComposeKind::Reply
        );
        assert_eq!(
            kind_of(Some(&threading(false)), "Plans"),
            ComposeKind::Forward
        );
        assert_eq!(kind_of(None, "Plans"), ComposeKind::New);
    }

    /// Thunderbird and Outlook both answer the forwarded message in `In-Reply-To`.
    #[test]
    fn a_forward_another_client_stored_is_a_forward() {
        assert_eq!(
            kind_of(Some(&threading(true)), "Fwd: Plans"),
            ComposeKind::Forward
        );
        assert_eq!(
            kind_of(Some(&threading(true)), "FW: Plans"),
            ComposeKind::Forward
        );
        assert_eq!(
            kind_of(Some(&threading(true)), "WG: Pläne"),
            ComposeKind::Forward
        );
    }

    #[test]
    fn only_a_message_in_a_conversation_is_asked_its_subject() {
        assert_eq!(kind_of(None, "TR: quarterly numbers"), ComposeKind::New);
        assert_eq!(
            kind_of(Some(&threading(true)), "Re: Fwd: Plans"),
            ComposeKind::Reply
        );
    }
}
