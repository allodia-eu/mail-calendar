//! Answering a request another app made: a launch's command line (a mail link, a share, a message
//! file, a second launch from the dock) and a click on a new-mail notification.
//!
//! Each brings the mailbox window to the front while the request is being answered. On Wayland a
//! window comes forward only with an activation token from the app the person acted in, and on X11
//! with its startup id. GLib hands the token over in the request's platform data and GTK keeps it
//! for the next window presented, so presenting here spends it.
//!
//! A launch that hands over message files and nothing else is the exception once the mailbox is on
//! screen: the window the person asked for is the message's, which opens only once the core has
//! read the file. So the mailbox is left where it is and the token kept for that window, or for the
//! mailbox when it has to say why a file was refused.
//!
//! ⚠️ Never activate the application on the way. `g_application_activate` called inside the app
//! hands over this process's own platform data the same way, which carries no token, so the one
//! the request brought is replaced before anything presents. GNOME then announces the window
//! ("is ready") instead of raising it, and nothing fails anywhere a test or a log would see.

use adw::prelude::*;
use gtk::{gio, glib};

use crate::{mail_link, message_file, share, ui::AppInput};

/// Answers a launch's command line: this process's own, or one a later launch forwarded to it.
pub(crate) fn answer_command_line(
    application: &impl IsA<gtk::Application>,
    command_line: &gio::ApplicationCommandLine,
    deliver: impl Fn(AppInput),
) -> glib::ExitCode {
    let arguments = command_line.arguments();
    let mut only_message_files = false;
    // A mail link first: it is the narrower question, and a `mailto:` argument is not a file,
    // so asking the other way round would let a link fall through to the share parser.
    if let Some(prefill) = mail_link::prefill_arguments(&arguments) {
        log::info!("mail link received");
        deliver(AppInput::OpenMailto(Box::new(prefill)));
    } else {
        // A message file opens rather than being attached; what is left is the share it came
        // with, if any (`docs/os-integration.md`, "Opening a message file").
        let (files, rest) = message_file::take_arguments(&arguments);
        if !files.is_empty() {
            log::info!("message file(s) received: {}", files.len());
        }
        let opens_files = !files.is_empty();
        for file in files {
            deliver(AppInput::OpenMessageFile(file));
        }
        if let Some(prefill) = share::prefill_arguments(&rest) {
            log::info!(
                "share received: {} file(s), {} refused",
                prefill.attachments.len(),
                prefill.rejected.len()
            );
            deliver(AppInput::OpenShare(Box::new(prefill)));
        } else {
            only_message_files = opens_files;
        }
    }
    if !carries_activation_token(command_line.platform_data().as_ref()) {
        log::info!(
            "launched without permission to bring the window to the front; the desktop may only \
             announce it"
        );
    }
    if !(only_message_files && window_shown(application)) {
        bring_forward(application);
    }
    glib::ExitCode::SUCCESS
}

/// Whether the app already has a window on screen; a launch that starts the app has none yet, and
/// shows the mailbox whatever it carries.
fn window_shown(application: &impl IsA<gtk::Application>) -> bool {
    application
        .active_window()
        .is_some_and(|window| window.is_visible())
}

/// Shows the mailbox window and brings it to the front, spending the activation token of the
/// request being answered. Showing is part of it: a request that starts the app arrives before
/// anything has shown the window.
pub(crate) fn bring_forward(application: &impl IsA<gtk::Application>) {
    if let Some(window) = application.active_window() {
        window.present();
    }
}

/// Whether the launching app passed a token along, under either of the names GTK reads.
fn carries_activation_token(platform_data: Option<&glib::Variant>) -> bool {
    let platform_data = glib::VariantDict::new(platform_data);
    ["activation-token", "desktop-startup-id"]
        .iter()
        .any(|key| {
            platform_data
                .lookup::<String>(key)
                .ok()
                .flatten()
                .is_some_and(|token| !token.is_empty())
        })
}

#[cfg(test)]
#[path = "outside_request_tests.rs"]
pub(crate) mod tests;
