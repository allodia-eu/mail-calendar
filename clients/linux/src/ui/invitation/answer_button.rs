//! One of the three answer buttons, on the invitation card and in an event's detail.
//!
//! The core says which answer was already given (`chosen_answer`, `docs/invitations.md`); that
//! button is drawn in the accent colour with a check mark and is exposed as pressed. It stays
//! sensitive: answering again with the same answer is how a note reaches the organiser.

use adw::prelude::*;
use gtk::{
    AccessibleTristate as Tristate,
    accessible::{Property as AccessibleProperty, State as AccessibleState},
};
use mailcal_bindings::{InvitationResponse, ResponseStatus, chosen_answer};

use crate::ui::icons;

/// Whether `answer` is the one `status` says was already given.
pub(in crate::ui) fn is_chosen(status: ResponseStatus, answer: InvitationResponse) -> bool {
    chosen_answer(status) == Some(answer)
}

/// A button for `answer`. The name is the verb; `spoken` says what it acts on, as a `Description`
/// and not a `Label`: a labelled `GtkButton` is `labelled-by` its own label, and a relation beats
/// an explicit label, so a `Label` here would be ignored.
pub(in crate::ui) fn answer_button(label: &str, spoken: &str, chosen: bool) -> gtk::Button {
    let button = gtk::Button::new();
    if chosen {
        let content = adw::ButtonContent::new();
        content.set_label(label);
        content.set_icon_name(icons::ANSWER_CHOSEN);
        button.set_child(Some(&content));
        button.add_css_class("suggested-action");
        button.update_state(&[AccessibleState::Pressed(Tristate::True)]);
    } else {
        button.set_label(label);
    }
    button.update_property(&[AccessibleProperty::Description(spoken)]);
    button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_answer_already_given_is_chosen() {
        assert!(is_chosen(
            ResponseStatus::Accepted,
            InvitationResponse::Accept
        ));
        assert!(!is_chosen(
            ResponseStatus::Accepted,
            InvitationResponse::Decline
        ));
        for status in [ResponseStatus::NeedsAction, ResponseStatus::Delegated] {
            for answer in [
                InvitationResponse::Accept,
                InvitationResponse::Tentative,
                InvitationResponse::Decline,
            ] {
                assert!(
                    !is_chosen(status, answer),
                    "{status:?} offers three plain buttons"
                );
            }
        }
    }
}
