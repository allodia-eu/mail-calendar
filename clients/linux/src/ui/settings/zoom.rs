//! Settings → Videoconferencing's Zoom section (`docs/conferencing.md` rule 17): each Zoom account
//! connected for meetings alone with its Disconnect, then Connect Zoom, and while a sign-in waits
//! on the browser, a line saying so with its Cancel. What runs and what a sign-in or disconnect
//! came to are the core's (`ZoomSection`).

use adw::prelude::*;
use mailcal_bindings::{
    BrowserSignInStage, Intent, MeetingServiceIntent, ZoomFailure, ZoomSection,
};

use super::group;
use crate::{
    l10n,
    ui::{AppInput, account_settings::AccountsInput, controls, core_error::refusal_said},
};

/// The section as `section` has it. `send` hands the core a Disconnect or a Cancel; Connect Zoom
/// goes to the window, which knows the loopback the browser returns to.
pub(super) fn zoom_group(
    section: &ZoomSection,
    send: impl Fn(MeetingServiceIntent) + Clone + 'static,
    sender: &relm4::Sender<AppInput>,
) -> adw::PreferencesGroup {
    let group = group(l10n::settings_zoom_heading(), l10n::settings_zoom_hint());
    for account in &section.accounts {
        let row = adw::ActionRow::new();
        // An address is not ours to mark up.
        row.set_use_markup(false);
        row.set_title(&account.address);
        let (send, id) = (send.clone(), account.account.clone());
        let disconnect = controls::button(
            l10n::settings_zoom_disconnect(),
            account.disconnect,
            false,
            move || {
                send(MeetingServiceIntent::Disconnect {
                    account: id.clone(),
                });
            },
        );
        disconnect.update_property(&[gtk::accessible::Property::Label(
            &l10n::settings_zoom_disconnect_label(&account.address),
        )]);
        row.add_suffix(&disconnect);
        group.add(&row);
    }
    if let Some(row) = waiting_row(section, send) {
        group.add(&row);
    } else if let Some(connect) = section.connect {
        let sender = sender.clone();
        group.add(&controls::work_row(
            l10n::settings_zoom_connect(),
            connect,
            move || sender.emit(AppInput::Accounts(AccountsInput::ConnectZoom)),
        ));
    }
    if let Some(said) = failure_said(section.failure.as_ref()) {
        let label = gtk::Label::new(Some(&said));
        label.add_css_class("error");
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_margin_top(6);
        group.add(&label);
    }
    group
}

/// The sign-in waiting on the browser, with the Cancel that drops it; nothing while none waits
/// there, when Connect Zoom's own spinner says the sign-in starts or completes.
fn waiting_row(
    section: &ZoomSection,
    send: impl Fn(MeetingServiceIntent) + 'static,
) -> Option<adw::ActionRow> {
    let browser = section.browser.as_ref()?;
    if !matches!(browser.stage, BrowserSignInStage::InBrowser { .. }) {
        return None;
    }
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(l10n::settings_zoom_waiting());
    let attempt = browser.attempt;
    row.add_suffix(&controls::button(
        l10n::action_cancel(),
        browser.cancel,
        false,
        move || send(MeetingServiceIntent::CancelSignIn { attempt }),
    ));
    Some(row)
}

/// What the last sign-in or disconnect came to when it did not work.
pub(super) fn failure_said(failure: Option<&ZoomFailure>) -> Option<String> {
    Some(match failure? {
        ZoomFailure::SignIn { refusal } => refusal_said(refusal),
        ZoomFailure::Disconnect { address } => l10n::settings_zoom_disconnect_failed(address),
    })
}

/// Sends `intent` to the core, which answers at once and says on the section what runs.
pub(super) fn dispatch(app: &mailcal_bindings::MailcalApp, intent: MeetingServiceIntent) {
    app.dispatch(Intent::MeetingServices { intent });
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
pub(crate) mod tests;
