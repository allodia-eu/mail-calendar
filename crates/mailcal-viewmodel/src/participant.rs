//! What a person named in the reading header offers: the menu behind a sender or a recipient
//! (`docs/reading-actions.md`, "People in the header").

/// One entry in the menu on a person in the reading header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticipantAction {
    /// Put the address on the clipboard.
    CopyAddress,
    /// Open the composer addressed to this person alone.
    NewMessage,
}

/// The entries of the menu on a person's address, in the order a client draws them. Empty when
/// the address cannot be acted on: blank, or holding a character that would break out of a
/// recipient field (a separator, a bracket, whitespace or a control character), so no client
/// offers an entry whose result the composer would have to repair.
#[must_use]
pub fn participant_actions(address: &str) -> Vec<ParticipantAction> {
    let address = address.trim();
    let usable = !address.is_empty()
        && !address
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, ',' | ';' | '<' | '>'));
    if usable {
        vec![
            ParticipantAction::CopyAddress,
            ParticipantAction::NewMessage,
        ]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_address_offers_copy_then_new_message() {
        assert_eq!(
            participant_actions("ada@example.test"),
            vec![
                ParticipantAction::CopyAddress,
                ParticipantAction::NewMessage
            ]
        );
    }

    #[test]
    fn an_address_that_cannot_be_acted_on_offers_nothing() {
        for address in [
            "",
            "   ",
            "a@b.test, c@d.test",
            "a b@c.test",
            "<a@b.test>",
            "a@b\n.test",
        ] {
            assert!(participant_actions(address).is_empty(), "{address:?}");
        }
    }
}
