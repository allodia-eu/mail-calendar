//! Quick work draws nothing disabled (`docs/waiting.md` rule 8): while work runs, the controls it
//! holds under a page are refused at once, but keep their look until it has run longer than
//! `held_look_after_ms()`. It is decided per control: only one that was free before the work
//! began keeps its look; one already held then (Save with nothing to save), or held when the page
//! was first drawn, is drawn held at once. A page opts in by following its records with
//! [`QuietHold`], after each draw, naming its controls with one prefix.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    sync::Once,
    time::Duration,
};

use adw::prelude::*;
use gtk::glib;

/// On a held control, its free look: Adwaita draws every disabled look through this one property,
/// which the control's own parts inherit.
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

/// One page's held look, followed after each of its draws.
pub(in crate::ui) struct QuietHold {
    /// What every control's widget name on the page starts with.
    prefix: &'static str,
    /// The controls free when the page was last drawn with no work running.
    free: RefCell<HashSet<String>>,
    /// Work runs, and since its start the page has been followed.
    running: Cell<bool>,
    /// The work has not yet run longer than the threshold.
    quiet: Rc<Cell<bool>>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
}

impl QuietHold {
    pub(in crate::ui) fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            free: RefCell::default(),
            running: Cell::new(false),
            quiet: Rc::default(),
            timer: Rc::default(),
        }
    }

    /// Follows `root`'s page as just drawn: `running` says work runs on it. A control the work
    /// holds keeps its free look until the work has run longer than the core's threshold, and
    /// every look is the drawn one once it ends.
    pub(in crate::ui) fn follow(&self, root: &gtk::Widget, running: bool) {
        let controls = named(root, self.prefix);
        if !running {
            self.running.set(false);
            self.quiet.set(false);
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            for (_, control) in &controls {
                control.remove_css_class(QUIET);
            }
            *self.free.borrow_mut() = controls
                .into_iter()
                .filter(|(_, control)| control.is_sensitive())
                .map(|(name, _)| name)
                .collect();
            return;
        }
        if !self.running.replace(true) {
            self.start(root);
        }
        let free = self.free.borrow();
        for (name, control) in &controls {
            if self.quiet.get() && !control.is_sensitive() && free.contains(name) {
                control.add_css_class(QUIET);
            } else {
                control.remove_css_class(QUIET);
            }
        }
    }

    /// The work began: quiet until the threshold, then every control under `root` takes its
    /// drawn look.
    fn start(&self, root: &gtk::Widget) {
        if let Some(display) = gtk::gdk::Display::default() {
            install(&display);
        }
        self.quiet.set(true);
        let (weak, timer, quiet, prefix) = (
            root.downgrade(),
            Rc::clone(&self.timer),
            Rc::clone(&self.quiet),
            self.prefix,
        );
        let after = Duration::from_millis(u64::from(mailcal_bindings::held_look_after_ms()));
        let id = glib::timeout_add_local_once(after, move || {
            timer.take();
            quiet.set(false);
            if let Some(root) = weak.upgrade() {
                for (_, control) in named(&root, prefix) {
                    control.remove_css_class(QUIET);
                }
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

/// Every widget under `root` whose name starts with `prefix`, by name.
fn named(root: &gtk::Widget, prefix: &str) -> Vec<(String, gtk::Widget)> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        let name = widget.widget_name();
        if name.starts_with(prefix) {
            found.push((name.to_string(), widget.clone()));
        }
        found.extend(named(&widget, prefix));
        child = widget.next_sibling();
    }
    found
}
