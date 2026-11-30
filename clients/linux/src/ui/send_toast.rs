//! The send status as a toast over the window's bottom edge (`docs/sending.md`). A toast floats
//! over the content, so a send moves nothing on screen; a banner would take its height from the
//! panes below it and give it back, twice per send.
//!
//! The model holds what the core last said, and the window shows it once per change however
//! often it redraws.

use mailcal_bindings::SendStatus;

use super::AppInput;
use crate::l10n;

/// What one send status says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Say {
    pub(super) text: &'static str,
    /// Stays until the outcome replaces it, instead of timing out.
    pub(super) lingers: bool,
    /// Points the person at the Outbox, where the message waits.
    pub(super) offers_outbox: bool,
}

/// What `status` says, if anything. `SentNotFiled` says nothing here: its standing notice has
/// answers a toast cannot hold.
pub(super) fn say(status: SendStatus) -> Option<Say> {
    let said = |text, lingers, offers_outbox| {
        Some(Say {
            text,
            lingers,
            offers_outbox,
        })
    };
    match status {
        SendStatus::Sending => said(l10n::send_status_sending(), true, false),
        SendStatus::Sent => said(l10n::send_status_sent(), false, false),
        // Not a failure: the message waits in the Outbox and goes out by itself.
        SendStatus::Queued => said(l10n::send_status_queued(), false, true),
        // Not a failure either: it may have been delivered, and the Outbox row asks whether it was.
        SendStatus::Unconfirmed => said(l10n::send_status_unconfirmed(), false, true),
        // Refused, and kept in the Outbox.
        SendStatus::NotSent => said(l10n::send_status_not_sent(), false, true),
        SendStatus::Failed => said(l10n::send_status_failed(), false, false),
        SendStatus::Idle | SendStatus::SentNotFiled => None,
    }
}

/// The last send status the core reported, numbered so a redraw shows it once.
#[derive(Debug, Default)]
pub(super) struct SendToast {
    id: u64,
    status: SendStatus,
}

impl SendToast {
    /// Records `status`; a repeat of the last one is not a new toast.
    pub(super) fn raise(&mut self, status: SendStatus) {
        if status != self.status {
            self.status = status;
            self.id += 1;
        }
    }
}

/// The overlay the toasts float in, and what it last showed.
pub(super) struct SendToasts {
    overlay: adw::ToastOverlay,
    shown: u64,
    lingering: Option<adw::Toast>,
}

impl SendToasts {
    pub(super) fn new() -> Self {
        Self {
            overlay: adw::ToastOverlay::new(),
            shown: 0,
            lingering: None,
        }
    }

    pub(super) fn overlay(&self) -> &adw::ToastOverlay {
        &self.overlay
    }

    /// Shows the toast `raised` calls for, once. Any later status takes the place of "Sending…";
    /// the idle status after an outcome leaves that outcome to time out.
    pub(super) fn show_due(&mut self, raised: &SendToast, sender: &relm4::Sender<AppInput>) {
        if raised.id == self.shown {
            return;
        }
        self.shown = raised.id;
        let said = say(raised.status);
        if let Some(waiting) = self.lingering.take() {
            waiting.dismiss();
        }
        let Some(said) = said else {
            return;
        };
        let toast = adw::Toast::builder()
            .title(said.text)
            .use_markup(false)
            .timeout(if said.lingers { 0 } else { 5 })
            .build();
        if said.offers_outbox {
            toast.set_button_label(Some(l10n::folder_outbox()));
            let sender = sender.clone();
            toast.connect_button_clicked(move |_| sender.emit(AppInput::ShowOutbox));
        }
        if said.lingers {
            self.lingering = Some(toast.clone());
        }
        self.overlay.add_toast(toast);
    }

    /// The text of the toast "Sending…" left showing, if one is.
    #[cfg(test)]
    pub(super) fn lingering_title(&self) -> Option<String> {
        self.lingering.as_ref().map(|toast| {
            toast
                .title()
                .map_or_else(String::new, |title| title.to_string())
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use mailcal_bindings::SendStatus;

    use super::{SendToast, SendToasts, say};

    #[test]
    fn every_status_that_ends_a_send_says_so_and_the_ones_that_point_somewhere_offer_the_outbox() {
        assert!(say(SendStatus::Idle).is_none());
        assert!(say(SendStatus::SentNotFiled).is_none());
        assert!(say(SendStatus::Sending).unwrap().lingers);
        for done in [SendStatus::Sent, SendStatus::Failed] {
            let said = say(done).unwrap();
            assert!(!said.lingers && !said.offers_outbox, "{done:?}");
        }
        for kept in [
            SendStatus::Queued,
            SendStatus::Unconfirmed,
            SendStatus::NotSent,
        ] {
            let said = say(kept).unwrap();
            assert!(!said.lingers && said.offers_outbox, "{kept:?}");
        }
    }

    #[test]
    fn a_repeated_status_is_not_a_new_toast() {
        let mut raised = SendToast::default();
        raised.raise(SendStatus::Sending);
        let first = raised.id;
        raised.raise(SendStatus::Sending);
        assert_eq!(raised.id, first);
        raised.raise(SendStatus::Sent);
        assert_eq!(raised.id, first + 1);
    }

    /// Needs a display: run from the crate's one GTK test.
    pub(crate) fn an_outcome_replaces_sending_and_a_redraw_shows_nothing_twice() {
        let (sender, _receiver) = relm4::channel::<crate::ui::AppInput>();
        let mut toasts = SendToasts::new();
        let mut raised = SendToast::default();
        raised.raise(SendStatus::Sending);
        toasts.show_due(&raised, &sender);
        assert_eq!(
            toasts.lingering_title().as_deref(),
            Some(crate::l10n::send_status_sending())
        );
        toasts.show_due(&raised, &sender);
        raised.raise(SendStatus::Sent);
        toasts.show_due(&raised, &sender);
        assert_eq!(toasts.lingering_title(), None);
        // The idle status after an outcome leaves the outcome to time out.
        raised.raise(SendStatus::Idle);
        toasts.show_due(&raised, &sender);
        assert_eq!(toasts.lingering_title(), None);
    }
}
