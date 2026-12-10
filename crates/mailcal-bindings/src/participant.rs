//! FFI surface for the menu on a person in the reading header (`docs/reading-actions.md`).

use mailcal_composer::{
    ParticipantAction as CoreAction, participant_actions as core_actions,
    participant_new_message as core_new_message,
};

use crate::MailtoPrefill;

/// One entry of the menu on a person in the reading header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ParticipantAction {
    /// Put the address on the clipboard.
    CopyAddress,
    /// Open the composer addressed to this person alone (see [`participant_new_message`]).
    NewMessage,
}

/// The entries of the menu on `address`, in the order to draw them; empty when the composer would
/// not take the address, and then a client draws the person as plain text. No client builds its
/// own list.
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

/// What the composer opens with for "New message" to `address`: what a `mailto:` link to that
/// address decodes to, through the same function. `None` when the result names no recipient.
#[must_use]
#[uniffi::export]
pub fn participant_new_message(address: String) -> Option<MailtoPrefill> {
    core_new_message(&address).map(|prefill| MailtoPrefill {
        to: prefill.to,
        cc: prefill.cc,
        bcc: prefill.bcc,
        subject: prefill.subject,
        body: prefill.body,
    })
}

/// How a header line of `count` people is drawn: `shown` of them, then, when `hidden` is more
/// than nothing, one "+N more" target that expands the line in place (`docs/reading-actions.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PeopleFold {
    /// How many people are drawn, from the start of the line.
    pub shown: u32,
    /// How many fold into the "+N more" target; zero draws no target.
    pub hidden: u32,
}

/// Decides, once for every client, how many people of a To, Cc or Bcc line are shown before the
/// rest fold.
#[must_use]
#[uniffi::export]
pub fn people_fold(count: u32) -> PeopleFold {
    let (shown, hidden) = mailcal_viewmodel::people_fold(count as usize);
    PeopleFold {
        shown: u32::try_from(shown).unwrap_or(u32::MAX),
        hidden: u32::try_from(hidden).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bindings_carry_the_cores_menu_and_prefill() {
        assert_eq!(
            participant_actions("ada@example.test".to_owned()),
            vec![
                ParticipantAction::CopyAddress,
                ParticipantAction::NewMessage
            ]
        );
        assert_eq!(
            participant_new_message("ada@example.test".to_owned()).map(|p| p.to),
            Some("ada@example.test".to_owned())
        );
        assert!(participant_actions("foo".to_owned()).is_empty());
        assert!(participant_new_message("foo".to_owned()).is_none());
    }

    #[test]
    fn the_fold_is_the_cores() {
        assert_eq!(
            people_fold(3),
            PeopleFold {
                shown: 3,
                hidden: 0
            }
        );
        assert_eq!(
            people_fold(40),
            PeopleFold {
                shown: 10,
                hidden: 30
            }
        );
    }
}
