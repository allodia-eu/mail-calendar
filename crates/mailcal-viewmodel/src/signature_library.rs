//! The signature library: the user's named, reusable signatures, and which one each account uses.
//!
//! Signatures are **standalone entities**, not a per-account string: one is authored once and
//! reused across every account, which is why the library is a store of its own rather than a field
//! on an account. Which signature an account uses (for new messages, and for replies and forwards)
//! is a small per-account [`AccountSignatureAssignment`]. See `docs/signatures.md`.
//!
//! **Privacy.** A signature body is user content: a name, a title, a phone number, a logo. It is
//! never logged (`docs/logging.md`), which is why [`StoredSignature`]'s `Debug` prints lengths
//! rather than text.

use std::{collections::BTreeMap, fmt};

/// The stable identity of one signature in the library.
///
/// Opaque and random (minted by the host), never derived from the name; renaming a signature must
/// not break the accounts that point at it. A newtype rather than a bare `String` so it cannot be
/// passed where an account id belongs, which is a live risk: the assignment API takes both at once.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct SignatureId(String);

impl SignatureId {
    /// Creates a signature id when the value is non-empty after trimming and carries no control
    /// characters. A store can be edited by hand, so a value read back from it is validated rather
    /// than trusted.
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            None
        } else {
            Some(Self(value))
        }
    }

    /// The id as stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SignatureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SignatureId").field(&self.0).finish()
    }
}

/// One authored signature: the name the user picks it by, plus the two body renderings.
#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StoredSignature {
    /// The user's name for it ("Work", "Personal"). Display-only; accounts point at the id.
    pub name: String,
    /// The signature's HTML, self-contained: any images are inline `data:` URIs, so the library
    /// has no side-car blobs to lose.
    pub body_html: String,
    /// The plain-text rendering, for an outgoing message's `text/plain` part.
    #[cfg_attr(feature = "serde", serde(default))]
    pub body_plain: String,
}

impl fmt::Debug for StoredSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Lengths, never content: a signature body is user content and must not reach a log.
        f.debug_struct("StoredSignature")
            .field("name_len", &self.name.len())
            .field("body_html_len", &self.body_html.len())
            .field("body_plain_len", &self.body_plain.len())
            .finish()
    }
}

/// The signature library: the signatures themselves, plus the order the user arranged them in.
///
/// The order is stored separately because [`BTreeMap`] sorts by the (random) id, which is no
/// order at all to a reader. The map keeps a serialised library stable across writes; `order` is
/// what a list renders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Signatures {
    /// Every signature, keyed by id.
    #[cfg_attr(feature = "serde", serde(default))]
    pub entries: BTreeMap<SignatureId, StoredSignature>,
    /// The display order. Ids here that are absent from `entries` are ignored, and entries
    /// missing from it still appear (see [`Signatures::ordered`]): a hand-edited store must not
    /// be able to hide a signature the user can no longer delete.
    #[cfg_attr(feature = "serde", serde(default))]
    pub order: Vec<SignatureId>,
}

impl Signatures {
    /// The signatures in display order: those named in `order` first, then any entry `order`
    /// forgot (appended by id order, so the result is deterministic).
    #[must_use]
    pub fn ordered(&self) -> Vec<(&SignatureId, &StoredSignature)> {
        let mut listed: Vec<(&SignatureId, &StoredSignature)> =
            Vec::with_capacity(self.entries.len());
        for id in &self.order {
            if let Some((id, signature)) = self.entries.get_key_value(id) {
                listed.push((id, signature));
            }
        }
        for (id, signature) in &self.entries {
            if !self.order.contains(id) {
                listed.push((id, signature));
            }
        }
        listed
    }

    /// One signature by id.
    #[must_use]
    pub fn get(&self, id: &SignatureId) -> Option<&StoredSignature> {
        self.entries.get(id)
    }

    /// Adds a signature at the end of the display order. A repeated id replaces the entry in
    /// place and leaves the order alone.
    pub fn insert(&mut self, id: SignatureId, signature: StoredSignature) {
        if !self.order.contains(&id) {
            self.order.push(id.clone());
        }
        self.entries.insert(id, signature);
    }

    /// Removes a signature and its place in the order. Returns whether it existed.
    pub fn remove(&mut self, id: &SignatureId) -> bool {
        self.order.retain(|entry| entry != id);
        self.entries.remove(id).is_some()
    }

    /// The signature `assignment` names in `slot`, when it is still in the library. A pointer to
    /// one that is gone reads as no signature rather than an error: a store can be edited by
    /// hand, and a composer must open either way. This is what a composer opens with, at its open
    /// and again when the From account changes.
    #[must_use]
    pub fn assigned(
        &self,
        assignment: &AccountSignatureAssignment,
        slot: SignatureSlot,
    ) -> Option<(&SignatureId, &StoredSignature)> {
        self.entries.get_key_value(assignment.slot(slot)?)
    }

    /// What assigning `signature` to a slot stores: the id when it names a signature in the
    /// library, and no signature otherwise, so no slot is left naming something that resolves to
    /// nothing.
    #[must_use]
    pub fn assignable(&self, signature: Option<SignatureId>) -> Option<SignatureId> {
        signature.filter(|id| self.entries.contains_key(id))
    }
}

/// Which of an account's two signature slots is meant. Reply and forward share one slot
/// deliberately (Outlook's grouping, and what people expect): a reply and a forward are both
/// "continuing an existing message", and splitting them produces a setting nobody sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureSlot {
    /// The signature a brand-new message opens with.
    NewMessage,
    /// The signature a reply or a forward opens with.
    ReplyForward,
}

/// Which signature an account uses in each slot. `None` in a slot means **no signature** there;
/// there is no separate "signatures on" flag, because "None for both" already says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AccountSignatureAssignment {
    /// The signature for a new message, or `None` for no signature.
    #[cfg_attr(feature = "serde", serde(default))]
    pub new_message: Option<SignatureId>,
    /// The signature for a reply or a forward, or `None` for no signature.
    #[cfg_attr(feature = "serde", serde(default))]
    pub reply_forward: Option<SignatureId>,
}

impl AccountSignatureAssignment {
    /// The signature assigned to one slot.
    #[must_use]
    pub fn slot(&self, slot: SignatureSlot) -> Option<&SignatureId> {
        match slot {
            SignatureSlot::NewMessage => self.new_message.as_ref(),
            SignatureSlot::ReplyForward => self.reply_forward.as_ref(),
        }
    }

    /// Assigns (or clears, with `None`) one slot.
    pub fn set_slot(&mut self, slot: SignatureSlot, signature: Option<SignatureId>) {
        match slot {
            SignatureSlot::NewMessage => self.new_message = signature,
            SignatureSlot::ReplyForward => self.reply_forward = signature,
        }
    }

    /// Whether both slots are empty: the state an account with nothing assigned is left in, and
    /// the cue to drop its entry rather than store an empty one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.new_message.is_none() && self.reply_forward.is_none()
    }
}

#[cfg(test)]
#[path = "signature_library_tests.rs"]
mod tests;
