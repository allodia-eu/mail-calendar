//! Who a reply goes to and what it is called, decided once for every composer: the recipients a
//! reply and a reply-all open with, which of the two a message defaults to, the subject, and the
//! text form a recipient field holds.

use std::collections::HashSet;

use engine_core::mail::{EmailAddress, Envelope};

use crate::reading::DefaultReply;

/// Suggested recipients for a reply or reply-all, for a host to pre-fill the composer's
/// editable `To`/`Cc` fields (which the user may then edit before sending). Each is a
/// comma-separated address list. A plain reply has an empty `cc`. Made by [`reply_recipients`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipientSuggestion {
    /// The suggested `To` field: the original's `Reply-To`, else its `From`.
    pub to: String,
    /// The suggested `Cc` field: for a reply-all, the other original recipients; empty
    /// for a plain reply.
    pub cc: String,
}

/// The recipients of a reply (or reply-all) to `original`, written by the owner of `own`.
///
/// The `To` always leads with the original's `Reply-To` (else `From`). A **reply-all**
/// then **preserves the original structure**: the original's other `To` recipients stay
/// in `To`, and its `Cc` recipients stay in `Cc`; matching Outlook/Thunderbird; a plain
/// reply leaves `Cc` empty. The user's own identity is removed from both, and addresses
/// are de-duplicated case-insensitively (an address already in `To` never repeats in
/// `Cc`). `Bcc` is never derived (it is always the user's own addition), so it is not suggested.
#[must_use]
pub fn reply_recipients(
    original: &Envelope,
    own: Option<&EmailAddress>,
    reply_all: bool,
) -> RecipientSuggestion {
    let mut seen: HashSet<String> = HashSet::new();
    // The To leads with ALL the primary recipients: the original's Reply-To if it has any,
    // else its From. They go in unconditionally (a reply must have a recipient) even when
    // the sender is the user themselves (e.g. replying to a message in their own Sent
    // folder), where self-exclusion would otherwise leave the To empty and unsendable.
    let primary = if original.reply_to.is_empty() {
        &original.from
    } else {
        &original.reply_to
    };
    let mut to: Vec<EmailAddress> = Vec::new();
    for addr in primary {
        push_unique(&mut seen, addr, &mut to);
    }
    // Beyond the primary, a reply never targets the user themselves: exclude their own
    // identity from the reply-all expansion below.
    if let Some(own) = own {
        seen.insert(own.email.to_ascii_lowercase());
    }
    let mut cc: Vec<EmailAddress> = Vec::new();
    if reply_all {
        // Keep the original layout: its other To recipients join To, its Cc stays Cc.
        for addr in &original.to {
            push_unique(&mut seen, addr, &mut to);
        }
        for addr in &original.cc {
            push_unique(&mut seen, addr, &mut cc);
        }
    }
    RecipientSuggestion {
        to: join_emails(&to),
        cc: join_emails(&cc),
    }
}

/// Reply-all when it would reach someone a plain reply does not, else reply. Read off the same
/// two suggestions a reply and a reply-all prefill their composers with, so the default never
/// claims more people than the reply-all composer then shows.
#[must_use]
pub fn default_reply(original: &Envelope, own: Option<&EmailAddress>) -> DefaultReply {
    if reply_recipients(original, own, true) == reply_recipients(original, own, false) {
        DefaultReply::Reply
    } else {
        DefaultReply::ReplyAll
    }
}

/// Splits a recipient field's comma-separated text into addresses, trimming whitespace and
/// dropping empties. These fields carry bare addresses (no display-name-with-comma parsing),
/// matching the plain composer; it is the inverse of [`join_emails`].
#[must_use]
pub fn parse_addresses(field: &str) -> Vec<EmailAddress> {
    field
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(EmailAddress::new)
        .collect()
}

/// Joins addresses into the comma-separated text a host shows in a recipient field; the
/// bare email of each (the composer's plain-text fields round-trip bare addresses).
#[must_use]
pub fn join_emails(addresses: &[EmailAddress]) -> String {
    addresses
        .iter()
        .map(|addr| addr.email.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Appends `addr` to `into` unless its (lowercased) email is already in `seen`; the
/// case-insensitive de-dup that keeps a reply-all from listing anyone twice (or in both `To`
/// and `Cc`), while preserving first-seen order.
fn push_unique(seen: &mut HashSet<String>, addr: &EmailAddress, into: &mut Vec<EmailAddress>) {
    if seen.insert(addr.email.to_ascii_lowercase()) {
        into.push(addr.clone());
    }
}

/// The reply subject for `original`: `Re: <subject>`, not doubled if it already is one.
///
/// Public because the composer's Subject field is editable on a reply, so a client must open it
/// with exactly the subject this would otherwise have sent; a client re-deriving it is how the
/// field and the wire come to disagree.
///
/// The prefix is **not** localised, deliberately: it is what threads the conversation in every
/// other mail client, and a translated one groups nothing.
#[must_use]
pub fn reply_subject(original: Option<&str>) -> String {
    prefixed_subject("Re:", original)
}

/// The forward subject for `original`: `Fwd: <subject>`, not doubled. Public on the same terms as
/// [`reply_subject`].
#[must_use]
pub fn forward_subject(original: Option<&str>) -> String {
    prefixed_subject("Fwd:", original)
}

/// Prefixes `original` with `prefix` (e.g. `Re:`/`Fwd:`) unless it already starts with
/// it (case-insensitively), so subjects don't accrete `Re: Re:`.
fn prefixed_subject(prefix: &str, original: Option<&str>) -> String {
    let subject = original.unwrap_or_default().trim();
    if subject
        .to_ascii_lowercase()
        .starts_with(&prefix.to_ascii_lowercase())
    {
        subject.to_owned()
    } else if subject.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix} {subject}")
    }
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
