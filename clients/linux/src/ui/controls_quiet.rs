//! Quick work draws nothing disabled (`docs/waiting.md` rule 8): while work runs, the controls it
//! holds under a page are refused at once, but keep their look until it has run longer than
//! `held_look_after_ms()`. A page opts in by following its records with [`QuietHold`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Once,
    time::Duration,
};

use adw::prelude::*;
use gtk::glib;

/// Under it, a held control draws as it does when free: Adwaita draws every disabled look through
/// this one property.
const QUIET: &str = "held-quietly";

fn install(display: &gtk::gdk::Display) {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let css = gtk::CssProvider::new();
        css.load_from_string(&format!(".{QUIET} {{ --disabled-opacity: 100%; }}"));
        gtk::style_context_add_provider_for_display(
            display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

/// One page's held look, followed on each of its draws.
#[derive(Default)]
pub(in crate::ui) struct QuietHold {
    /// Work runs, and since its start the page has been followed.
    running: Cell<bool>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
}

impl QuietHold {
    /// Follows `root`'s page: `running` says work runs on it. The held look waits until the work
    /// has run longer than the core's threshold, and goes when it ends.
    pub(in crate::ui) fn follow(&self, root: &gtk::Widget, running: bool) {
        if !running {
            self.running.set(false);
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            root.remove_css_class(QUIET);
            return;
        }
        if self.running.replace(true) {
            return;
        }
        if let Some(display) = gtk::gdk::Display::default() {
            install(&display);
        }
        root.add_css_class(QUIET);
        let (weak, timer) = (root.downgrade(), Rc::clone(&self.timer));
        let after = Duration::from_millis(u64::from(mailcal_bindings::held_look_after_ms()));
        let id = glib::timeout_add_local_once(after, move || {
            timer.take();
            if let Some(root) = weak.upgrade() {
                root.remove_css_class(QUIET);
            }
        });
        if let Some(earlier) = self.timer.replace(Some(id)) {
            earlier.remove();
        }
    }

    #[cfg(test)]
    pub(in crate::ui) const fn class() -> &'static str {
        QUIET
    }
}
