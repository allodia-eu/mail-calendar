//! A request from another app brings the window forward without activating the application. The
//! GTK half is called from the crate's single `gtk::init` test (see
//! [`crate::ui::mailbox::tests`]).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::{gio, glib};

use super::{answer_command_line, carries_activation_token};
use crate::ui::AppInput;

/// A command line as GLib hands over one a later launch forwarded: its arguments as nul-terminated
/// byte strings, and the platform data the launching process sent.
fn forwarded(arguments: &[&str], token: Option<&str>) -> gio::ApplicationCommandLine {
    let arguments: Vec<Vec<u8>> = arguments
        .iter()
        .map(|argument| [argument.as_bytes(), b"\0"].concat())
        .collect();
    let platform_data = glib::VariantDict::new(None);
    if let Some(token) = token {
        platform_data.insert("activation-token", token);
    }
    glib::Object::builder()
        .property("arguments", arguments.to_variant())
        .property("platform-data", platform_data.end())
        .build()
}

/// Every way a request from another app reaches the running app shows the window while it is
/// being answered, and none of them activates the application: a local activation replaces the
/// activation token the request carried, and the desktop then only announces the window.
pub(crate) fn a_request_from_another_app_brings_the_window_forward_without_activating_the_app() {
    // `NON_UNIQUE` registers it without the session bus, so it needs none and claims no name.
    let application = adw::Application::builder()
        .application_id(format!("{}.outside-request-test", crate::l10n::APP_ID))
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    application
        .register(None::<&gio::Cancellable>)
        .expect("an application registers without a bus");
    let activations = Rc::new(Cell::new(0));
    application.connect_activate({
        let activations = Rc::clone(&activations);
        move |_| activations.set(activations.get() + 1)
    });
    let window = gtk::Window::new();
    application.add_window(&window);

    let delivered = RefCell::new(Vec::new());
    let line = forwarded(
        &["mailcal", "mailto:someone@test.local"],
        Some("token-from-the-browser"),
    );
    let status = answer_command_line(&application, &line, |input| {
        delivered.borrow_mut().push(input);
    });
    assert_eq!(status, glib::ExitCode::SUCCESS);
    assert!(
        matches!(delivered.borrow().as_slice(), [AppInput::OpenMailto(_)]),
        "the link reaches the mailbox"
    );
    assert!(window.is_visible(), "a mail link shows the window");
    assert_eq!(
        activations.get(),
        0,
        "answering a command line never activates the app"
    );

    // A launch with only a message file shows a window not yet on screen, as one that starts the
    // app does; with the mailbox up it leaves the mailbox, so the token is kept for the message's
    // own window.
    window.set_visible(false);
    let file = tempfile::Builder::new()
        .suffix(".eml")
        .tempfile()
        .expect("a message file");
    let path = file.path().to_string_lossy().into_owned();
    let line = forwarded(&["mailcal", &path], Some("token-from-the-file-manager"));
    answer_command_line(&application, &line, |_| {});
    assert!(
        window.is_visible(),
        "a launch that starts the app shows the mailbox"
    );

    window.set_visible(false);
    crate::ui::install_notification_actions(&application, |_| {});
    for action in ["open-app", "open-message"] {
        window.set_visible(false);
        let target = (action == "open-message").then(|| vec!["work", "m1"].to_variant());
        application.activate_action(action, target.as_ref());
        assert!(window.is_visible(), "a click on {action} shows the window");
    }
    assert_eq!(
        activations.get(),
        0,
        "a notification click never activates the app"
    );

    window.destroy();
}

#[test]
fn a_token_under_either_name_is_seen() {
    for key in ["activation-token", "desktop-startup-id"] {
        let platform_data = glib::VariantDict::new(None);
        platform_data.insert(key, "token");
        assert!(
            carries_activation_token(Some(&platform_data.end())),
            "{key}"
        );
    }
}

#[test]
fn a_launch_without_a_token_is_seen_as_one() {
    assert!(!carries_activation_token(None));
    assert!(!carries_activation_token(Some(
        &glib::VariantDict::new(None).end()
    )));
    let blank = glib::VariantDict::new(None);
    blank.insert("activation-token", "");
    assert!(!carries_activation_token(Some(&blank.end())));
    let cwd_only = glib::VariantDict::new(None);
    cwd_only.insert("cwd", b"/home\0".to_vec());
    assert!(!carries_activation_token(Some(&cwd_only.end())));
}
