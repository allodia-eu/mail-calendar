//! Which fields send what was typed themselves, and which of them hold text they have not sent:
//! what a redraw of a page waits on. Split from [`super`], the control components, which mark the
//! fields they draw.

use adw::prelude::*;

/// Marks a field that sends what was typed itself, so a redraw of the page does not wait on it
/// once it has.
pub(super) const SENDS_ITSELF: &str = "sends-itself";
/// Marks such a field while it holds text it has not sent.
pub(super) const UNSENT: &str = "unsent";

/// Marks `form`, whose fields are sent together by a button, as holding edits it has not sent
/// (`unsent`) or not. A redraw waits while it does, wherever the caret is: the fields are the
/// person's until the button sends them.
pub(in crate::ui) fn form_unsent(form: &impl IsA<gtk::Widget>, unsent: bool) {
    form.add_css_class(SENDS_ITSELF);
    if unsent {
        form.add_css_class(UNSENT);
    } else {
        form.remove_css_class(UNSENT);
    }
}

/// Whether anything under `root` holds edits it has not sent.
pub(in crate::ui) fn holds_unsent(root: &gtk::Widget) -> bool {
    root.has_css_class(UNSENT)
        || std::iter::successors(root.first_child(), gtk::Widget::next_sibling)
            .any(|child| holds_unsent(&child))
}

/// Whether `widget` sits in a field that sends what was typed itself, and if so, whether that
/// field holds text it has not sent yet.
pub(in crate::ui) fn unsent(widget: &gtk::Widget) -> Option<bool> {
    std::iter::successors(Some(widget.clone()), gtk::Widget::parent)
        .find(|widget| widget.has_css_class(SENDS_ITSELF))
        .map(|field| field.has_css_class(UNSENT))
}
