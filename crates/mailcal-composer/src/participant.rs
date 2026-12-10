//! What a person named in the reading header offers: the menu behind a sender or a recipient
//! (`docs/reading-actions.md`, "People in the header").
//!
//! It lives beside the `mailto:` decode because the one predicate that decides whether an address
//! can be acted on is the decode's own: "New message" opens the composer through that decode, so a
//! menu that offered an address the decode drops would open a composer with no recipient.

use std::fmt::Write as _;

use crate::mailto::{MailtoPrefill, is_addr_spec, parse_mailto};

/// One entry in the menu on a person in the reading header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticipantAction {
    /// Put the address on the clipboard.
    CopyAddress,
    /// Open the composer addressed to this person alone.
    NewMessage,
}

/// The entries of the menu on an address, in the order a client draws them. Empty when the
/// composer would not take the address as a recipient, and then a client draws the person as
/// plain text.
#[must_use]
pub fn participant_actions(address: &str) -> Vec<ParticipantAction> {
    if is_addr_spec(address.trim()) {
        vec![
            ParticipantAction::CopyAddress,
            ParticipantAction::NewMessage,
        ]
    } else {
        Vec::new()
    }
}

/// The composer pre-fill for "New message" to `address`: what a `mailto:` link to it decodes to.
/// `None` unless the result names a recipient.
#[must_use]
pub fn participant_new_message(address: &str) -> Option<MailtoPrefill> {
    let address = address.trim();
    if !is_addr_spec(address) {
        return None;
    }
    let mut uri = String::from("mailto:");
    for byte in address.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'@' | b'.' | b'-' | b'_' | b'+') {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    parse_mailto(&uri).filter(|prefill| !prefill.to.is_empty())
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
    fn an_address_the_composer_refuses_offers_nothing_and_opens_nothing() {
        for address in [
            "",
            "   ",
            "foo",
            "a@b@c",
            "\"x\"@y.test",
            "a\\b@c.test",
            "a@b.test, c@d.test",
            "a b@c.test",
            "<a@b.test>",
            "a@b\n.test",
            "a@b.test;c@d.test",
            "ada\u{202E}@example.test",
            "ada@example.test\u{2066}",
            "\u{200E}ada@example.test",
        ] {
            assert!(participant_actions(address).is_empty(), "{address:?}");
            assert!(participant_new_message(address).is_none(), "{address:?}");
        }
    }

    #[test]
    fn new_message_addresses_the_person_alone() {
        let prefill = participant_new_message(" ada+news@example.test ").expect("offered");
        assert_eq!(prefill.to, "ada+news@example.test");
        assert!(prefill.cc.is_empty() && prefill.bcc.is_empty() && prefill.subject.is_empty());
    }

    #[test]
    fn a_query_character_stays_inside_the_one_address() {
        let prefill = participant_new_message("a&b?c@example.test").expect("offered");
        assert_eq!(prefill.to, "a&b?c@example.test");
    }

    #[test]
    fn whatever_the_menu_offers_the_prefill_names_a_recipient() {
        for address in [
            "ada@example.test",
            "o'neil@example.test",
            "a%b@example.test",
            "ü@example.test",
        ] {
            if participant_actions(address).contains(&ParticipantAction::NewMessage) {
                assert_eq!(participant_new_message(address).expect(address).to, address);
            }
        }
    }
}
