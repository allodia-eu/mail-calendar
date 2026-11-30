//! Where the focus goes when Settings → Automatic replies draws a part again: back to the control
//! that held it, found by its name, once that control is drawn and free.

use adw::prelude::*;

use super::{NAMED, View};

impl View {
    /// Notes the named control holding the focus before a part is drawn again. While the focus is
    /// owed, the focus nowhere or outside the page is not the person's choice and changes nothing.
    pub(super) fn remember_focus(&self) {
        let now = GtkWindowExt::focus(&self.window);
        let under = now.filter(|focus| focus.is_ancestor(&self.body));
        if under.is_none() && self.owed.borrow().is_some() {
            return;
        }
        self.owed
            .replace(under.and_then(|focus| named_from(&focus)));
    }

    /// Puts the focus back on the control it is owed to, once that control is drawn and free.
    /// Where it stays held after the work ended (Save once the reply is saved), the switch takes
    /// it.
    pub(super) fn put_focus_back(&self, runs: bool) {
        let Some(name) = self.owed.borrow().clone() else {
            return;
        };
        let root = self.body.upcast_ref::<gtk::Widget>();
        let target = named(root, &name).filter(gtk::Widget::is_sensitive);
        let now = GtkWindowExt::focus(&self.window);
        let target = match target {
            Some(found) => found,
            None if runs => return,
            None => match named(root, "automatic-replies-switch") {
                Some(switch) if switch.is_sensitive() => switch,
                _ => {
                    self.owed.replace(None);
                    return;
                }
            },
        };
        self.owed.replace(None);
        if now.is_some_and(|focus| focus == target || focus.is_ancestor(&target)) {
            return;
        }
        match target.downcast_ref::<adw::EntryRow>() {
            Some(row) => {
                row.grab_focus_without_selecting();
            }
            None => {
                target.grab_focus();
            }
        }
    }
}

/// The name of the page's control `focus` is in.
fn named_from(focus: &gtk::Widget) -> Option<String> {
    std::iter::successors(Some(focus.clone()), gtk::Widget::parent)
        .map(|widget| widget.widget_name().to_string())
        .find(|name| name.starts_with(NAMED))
}

/// The widget named `name` under `root`.
pub(super) fn named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return Some(widget);
        }
        if let Some(found) = named(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}
