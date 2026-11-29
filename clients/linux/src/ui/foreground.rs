//! The app returning to the foreground: each time the main window becomes active again, the core
//! is told (`app_returned_to_foreground`), and it decides whether to read every account's
//! automatic reply again (`docs/automatic-replies.md` rule 4). It limits how often it reads, so
//! every activation is passed on.

use std::sync::{Arc, Weak};

use gtk::prelude::*;
use mailcal_bindings::MailcalApp;

/// Tells `app` each time `window` becomes active. Holds the core weakly: the main window lives
/// as long as the core, and this never keeps it.
pub(super) fn follow(window: &impl IsA<gtk::Window>, app: &Arc<MailcalApp>) {
    let app: Weak<MailcalApp> = Arc::downgrade(app);
    on_activation(window.upcast_ref(), GtkWindowExt::is_active, move || {
        if let Some(app) = app.upgrade() {
            app.app_returned_to_foreground();
        }
    });
}

/// Calls `returned` each time `window`'s active state moves and `active` reads it as active.
fn on_activation(
    window: &gtk::Window,
    active: impl Fn(&gtk::Window) -> bool + 'static,
    returned: impl Fn() + 'static,
) {
    window.connect_is_active_notify(move |window| {
        if active(window) {
            returned();
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{cell::Cell, rc::Rc};

    use gtk::prelude::*;

    /// Every activation reaches the core, and a window going inactive does not. The active state
    /// is read through a stand-in, since only the window manager moves the real one.
    ///
    /// Called from the crate's single `gtk::init` test.
    pub(crate) fn each_activation_tells_the_core() {
        let window = gtk::Window::new();
        let active = Rc::new(Cell::new(false));
        let returned = Rc::new(Cell::new(0));
        let (reads, counts) = (active.clone(), returned.clone());
        super::on_activation(
            &window,
            move |_| reads.get(),
            move || {
                counts.set(counts.get() + 1);
            },
        );
        window.notify("is-active");
        assert_eq!(returned.get(), 0, "going inactive tells nothing");
        for _ in 0..2 {
            active.set(true);
            window.notify("is-active");
            active.set(false);
            window.notify("is-active");
        }
        assert_eq!(returned.get(), 2, "each activation, not throttled here");
    }
}
