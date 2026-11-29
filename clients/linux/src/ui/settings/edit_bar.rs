//! The one title bar of an editor drawn in place of the Settings window's detail (a rule, a
//! signature): while the editor is shown, its own header bar, with Cancel at the start, its title
//! and Save at the end, is the window's title bar, as GNOME draws an edit view; the window's own,
//! with its close button, comes back when the editor goes. Cancel is the way out meanwhile, and the
//! window's close request still does what it did.

use adw::prelude::*;
use gtk::glib;

/// An editor's header bar standing in for its window's own.
pub(super) struct EditBar {
    window: glib::WeakRef<gtk::Window>,
    bar: adw::HeaderBar,
    /// The window's own title bar, given back when the editor goes; `None` where the window had
    /// none, and the bar is drawn in the editor's content instead.
    own: Option<gtk::Widget>,
}

impl EditBar {
    /// Makes `bar` the title bar of `window` in place of its own. Where the window has none, it is
    /// drawn at the top of `view` instead, as a window that never had a title bar cannot take
    /// one once it is on screen.
    pub(super) fn take(
        window: &gtk::Window,
        bar: &adw::HeaderBar,
        view: &adw::ToolbarView,
    ) -> Self {
        // The window's controls are its own bar's, and Cancel stands in for its close button.
        bar.set_show_start_title_buttons(false);
        bar.set_show_end_title_buttons(false);
        let own = window.titlebar();
        if own.is_some() {
            window.set_titlebar(Some(bar));
        } else {
            view.add_top_bar(bar);
        }
        Self {
            window: window.downgrade(),
            bar: bar.clone(),
            own,
        }
    }

    /// Gives the window its own title bar back, while it still shows this editor's.
    pub(super) fn give_back(&self) {
        let Some(window) = self
            .window
            .upgrade()
            .filter(|window| !window.in_destruction())
        else {
            return;
        };
        if self.own.is_some()
            && window.titlebar().as_ref() == Some(self.bar.upcast_ref::<gtk::Widget>())
        {
            window.set_titlebar(self.own.as_ref());
        }
    }
}

impl Drop for EditBar {
    /// An editor dropped without closing, as when the window draws its pages again, leaves no
    /// bar of its own behind.
    fn drop(&mut self) {
        self.give_back();
    }
}
