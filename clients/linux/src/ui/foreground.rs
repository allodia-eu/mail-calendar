//! The app returning to the foreground: each time one of its windows becomes active while none
//! was, the core is told (`app_returned_to_foreground`), and it decides whether to read every
//! account's automatic reply again (`docs/automatic-replies.md` rule 4); it limits how often it
//! reads, so every return is passed on.
//!
//! Every toplevel counts, the main window and the ones that open over it (Settings), so moving
//! from one of them to another is no return, and coming back to Settings from elsewhere is one.
//! Whether any is active is decided once the toolkit has moved the focus, in an idle: one window
//! giving the focus to another is two changes, and between them none is active.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Weak},
};

use gtk::{gio, glib, prelude::*};
use mailcal_bindings::MailcalApp;

/// Tells `app` each time one of the app's windows becomes active while none was. Holds the core
/// weakly: this never keeps it.
pub(super) fn follow(app: &Arc<MailcalApp>) {
    let app: Weak<MailcalApp> = Arc::downgrade(app);
    watch(
        &gtk::Window::toplevels(),
        GtkWindowExt::is_active,
        move || {
            if let Some(app) = app.upgrade() {
                app.app_returned_to_foreground();
            }
        },
    );
}

/// The windows followed and what they last said.
struct Watch {
    windows: gio::ListModel,
    active: Box<dyn Fn(&gtk::Window) -> bool>,
    returned: Box<dyn Fn()>,
    /// Whether some window was active when last decided.
    was: Cell<bool>,
    /// An idle is due to decide again.
    due: Cell<bool>,
    followed: RefCell<Vec<glib::WeakRef<gtk::Window>>>,
}

/// Calls `returned` each time some window of `windows` becomes active, as `active` reads it, while
/// none was. A window added to `windows` later is followed too.
fn watch(
    windows: &gio::ListModel,
    active: impl Fn(&gtk::Window) -> bool + 'static,
    returned: impl Fn() + 'static,
) {
    let watch = Rc::new(Watch {
        windows: windows.clone(),
        active: Box::new(active),
        returned: Box::new(returned),
        was: Cell::new(false),
        due: Cell::new(false),
        followed: RefCell::new(Vec::new()),
    });
    watch.was.set(watch.any_active());
    watch.follow_new();
    // Held by the model's handler: the toplevels live as long as the app, and so does this.
    windows.connect_items_changed(move |_, _, _, _| {
        watch.follow_new();
        watch.decide_soon();
    });
}

impl Watch {
    fn windows(&self) -> impl Iterator<Item = gtk::Window> + '_ {
        (0..self.windows.n_items()).filter_map(|at| self.windows.item(at).and_downcast())
    }

    fn any_active(&self) -> bool {
        self.windows().any(|window| (self.active)(&window))
    }

    /// Follows each window not followed yet.
    fn follow_new(self: &Rc<Self>) {
        let mut followed = self.followed.borrow_mut();
        followed.retain(|window| window.upgrade().is_some());
        for window in self.windows().collect::<Vec<_>>() {
            if followed
                .iter()
                .any(|known| known.upgrade().as_ref() == Some(&window))
            {
                continue;
            }
            let weak = Rc::downgrade(self);
            window.connect_is_active_notify(move |_| {
                if let Some(watch) = weak.upgrade() {
                    watch.decide_soon();
                }
            });
            followed.push(window.downgrade());
        }
    }

    fn decide_soon(self: &Rc<Self>) {
        if self.due.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(watch) = weak.upgrade() {
                watch.due.set(false);
                let now = watch.any_active();
                if now && !watch.was.get() {
                    (watch.returned)();
                }
                watch.was.set(now);
            }
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        cell::{Cell, RefCell},
        collections::HashSet,
        rc::Rc,
    };

    use gtk::{gio, prelude::*};

    fn settle() {
        while gtk::glib::MainContext::default().iteration(false) {}
    }

    /// A return is some window becoming active while none was; moving between the app's windows is
    /// none, and a window opened later counts too. Which window is active is read through a
    /// stand-in, since only the window manager moves the real state.
    ///
    /// Called from the crate's single `gtk::init` test.
    pub(crate) fn a_return_to_any_window_tells_the_core_once() {
        let windows = gio::ListStore::new::<gtk::Window>();
        let window = |title: &str| {
            let window = gtk::Window::new();
            window.set_title(Some(title));
            window
        };
        let (main, settings) = (window("main"), window("settings"));
        windows.append(&main);
        let active: Rc<RefCell<HashSet<String>>> = Rc::default();
        let returned = Rc::new(Cell::new(0));
        let (reads, counts) = (active.clone(), returned.clone());
        super::watch(
            windows.upcast_ref(),
            move |window| {
                window
                    .title()
                    .is_some_and(|title| reads.borrow().contains(title.as_str()))
            },
            move || counts.set(counts.get() + 1),
        );
        let set = |window: &gtk::Window, on: bool| {
            let title = window.title().expect("a title").to_string();
            if on {
                active.borrow_mut().insert(title);
            } else {
                active.borrow_mut().remove(&title);
            }
            window.notify("is-active");
        };

        set(&main, true);
        settle();
        assert_eq!(returned.get(), 1, "coming back to the main window");
        windows.append(&settings);
        set(&main, false);
        set(&settings, true);
        settle();
        assert_eq!(returned.get(), 1, "moving to Settings is no return");
        set(&settings, false);
        settle();
        assert_eq!(returned.get(), 1, "leaving tells nothing");
        set(&settings, true);
        settle();
        assert_eq!(returned.get(), 2, "coming back to Settings is a return");
    }
}
