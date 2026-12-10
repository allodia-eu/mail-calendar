//! FFI surface for the menu on a person in the reading header (`docs/reading-actions.md`).

use std::fmt::Write as _;

use mailcal_viewmodel::{ParticipantAction as CoreAction, participant_actions as core_actions};

use crate::{MailtoPrefill, parse_mailto_uri};

/// One entry of the menu on a person in the reading header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ParticipantAction {
    /// Put the address on the clipboard.
    CopyAddress,
    /// Open the composer addressed to this person alone (see [`participant_new_message`]).
    NewMessage,
}

/// The entries of the menu on `address`, in the order to draw them; empty when the address
/// cannot be acted on, and then a client draws no menu. No client builds its own list.
#[must_use]
#[uniffi::export]
pub fn participant_actions(address: String) -> Vec<ParticipantAction> {
    core_actions(&address)
        .into_iter()
        .map(|action| match action {
            CoreAction::CopyAddress => ParticipantAction::CopyAddress,
            CoreAction::NewMessage => ParticipantAction::NewMessage,
        })
        .collect()
}

/// What the composer opens with for "New message" to `address`: the same pre-fill a `mailto:`
/// link to that address gives, through the same decode. `None` when the address offers no
/// [`ParticipantAction::NewMessage`].
#[must_use]
#[uniffi::export]
pub fn participant_new_message(address: String) -> Option<MailtoPrefill> {
    if !core_actions(&address).contains(&CoreAction::NewMessage) {
        return None;
    }
    let mut uri = String::from("mailto:");
    for byte in address.trim().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'@' | b'.' | b'-' | b'_' | b'+') {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    parse_mailto_uri(uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_message_addresses_the_person_alone() {
        let prefill = participant_new_message("ada+news@example.test".to_owned()).expect("offered");
        assert_eq!(prefill.to, "ada+news@example.test");
        assert!(prefill.cc.is_empty() && prefill.bcc.is_empty() && prefill.subject.is_empty());
    }

    #[test]
    fn an_address_with_a_query_character_stays_one_address() {
        let prefill = participant_new_message("a&b?c@example.test".to_owned()).expect("offered");
        assert_eq!(prefill.to, "a&b?c@example.test");
    }

    #[test]
    fn a_blank_address_offers_no_menu() {
        assert!(participant_actions(String::new()).is_empty());
        assert!(participant_new_message(String::new()).is_none());
    }
}
