//! Where the keyboard focus goes when Settings → Rules or its editor is drawn again. A control is
//! found again by its widget name. On the page that name follows the rule rather than its place
//! (`page::keys`), and the focus is remembered while its control is held, since GTK drops the
//! focus from a control that is held, so it lands back once the change that held it ends.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::glib;

/// A control the focus is to go back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pending {
    /// A control named on its own: New rule, the picker, Try again.
    Named(String),
    /// One of a rule's controls, and where the rule was, for when it is no longer listed.
    Row {
        key: String,
        index: usize,
        control: &'static str,
    },
}

/// Where the focus goes once the editor has closed: the Edit of the rule the core names, the one
/// the editor saved or was opened on, else New rule. `None` while the core says it is not settled
/// (`focus_pending`): the rules the editor saved are not listed yet, so neither is a choice.
pub(super) fn after_editor(page: &mailcal_bindings::RulesPage) -> Option<Pending> {
    if page.focus_pending {
        return None;
    }
    Some(match &page.focus_after_editor {
        Some(key) => Pending::Row {
            key: key.clone(),
            index: page
                .rules
                .iter()
                .position(|rule| &rule.key == key)
                .unwrap_or_default(),
            control: "edit",
        },
        None => Pending::Named("rules-new".to_owned()),
    })
}

/// The control a rule row names as `rule-{key}-{control}`.
fn row_name(key: &str, control: &str) -> String {
    format!("rule-{key}-{control}")
}

/// What `name`, a control's widget name, is found again by, with the page's row `keys` in order.
pub(super) fn pending_of(name: &str, keys: &[String]) -> Pending {
    let row = name
        .strip_prefix("rule-")
        .and_then(|rest| rest.rsplit_once('-'))
        .and_then(|(key, control)| {
            let index = keys.iter().position(|known| known == key)?;
            let control = ["toggle", "edit", "up", "down", "delete"]
                .into_iter()
                .find(|known| *known == control)?;
            Some(Pending::Row {
                key: key.to_owned(),
                index,
                control,
            })
        });
    row.unwrap_or_else(|| Pending::Named(name.to_owned()))
}

/// Where `window`'s focus is, as against the page under `root` whose rows are `keys`.
pub(super) fn under(window: &gtk::Window, root: &gtk::Widget, keys: &[String]) -> Remembered {
    let Some(focus) = GtkWindowExt::focus(window) else {
        return Remembered::Nowhere;
    };
    if !focus.is_ancestor(root) {
        return Remembered::Elsewhere;
    }
    std::iter::successors(Some(focus), gtk::Widget::parent)
        .map(|widget| widget.widget_name().to_string())
        .find(|name| name.starts_with("rule"))
        .map_or(Remembered::Elsewhere, |name| {
            Remembered::At(pending_of(&name, keys))
        })
}

/// What [`under`] found.
pub(super) enum Remembered {
    At(Pending),
    /// The focus is on something this page does not name, or outside it.
    Elsewhere,
    /// The window holds no focus.
    Nowhere,
}

/// The control `pending` names under `root`, drawn from the rows `keys`: the same control of the
/// same rule; else another of its controls; else the same control of the rule now in its place,
/// or the last rule; else New rule.
pub(super) fn target(
    root: &gtk::Widget,
    pending: &Pending,
    keys: &[String],
) -> Option<gtk::Widget> {
    match pending {
        Pending::Named(name) => named(root, name),
        Pending::Row {
            key,
            index,
            control,
        } => named(root, &row_name(key, control))
            .or_else(|| any_of(root, key))
            .or_else(|| {
                let near = keys.get(*index).or_else(|| keys.last())?;
                named(root, &row_name(near, control)).or_else(|| any_of(root, near))
            })
            .or_else(|| named(root, "rules-new")),
    }
}

fn any_of(root: &gtk::Widget, key: &str) -> Option<gtk::Widget> {
    ["edit", "toggle", "up", "down", "delete"]
        .into_iter()
        .find_map(|control| named(root, &row_name(key, control)))
}

/// Puts the focus on what `pending` names. Whether it is settled: `false` while that control is
/// held or not on screen, so the focus is put back once it is.
fn put_back(root: &gtk::Widget, pending: &Pending, keys: &[String]) -> bool {
    let Some(found) = target(root, pending, keys) else {
        return true;
    };
    found.is_sensitive() && focus(&found)
}

/// The control the focus is owed to, and where it was left meanwhile.
#[derive(Default)]
pub(super) struct Owed {
    pending: RefCell<Option<Pending>>,
    parked: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
}

impl Owed {
    /// Owes the focus to `pending`, as a closing editor does.
    pub(super) fn owe(&self, pending: Pending) {
        self.pending.replace(Some(pending));
        self.parked.replace(None);
    }

    /// Notes where the focus is before the page under `root`, whose rows are `keys`, is drawn
    /// again: on a named control of the page, it is owed there; on anything else, nowhere. While
    /// it is owed, the focus where it was parked, or none at all, is not the person's choice and
    /// changes nothing.
    pub(super) fn remember(&self, window: &gtk::Window, root: &gtk::Widget, keys: &[String]) {
        if self.pending.borrow().is_some() {
            let now = GtkWindowExt::focus(window);
            let parked = self
                .parked
                .borrow()
                .as_ref()
                .and_then(glib::WeakRef::upgrade);
            if now.is_none() || now == parked {
                return;
            }
        }
        let owed = match under(window, root, keys) {
            Remembered::At(pending) => Some(pending),
            Remembered::Elsewhere => None,
            Remembered::Nowhere => return,
        };
        self.pending.replace(owed);
        self.parked.replace(None);
    }

    /// Puts the focus where it is owed; while that control is held, on its rule's row, so the
    /// window never moves it somewhere of its own choosing.
    pub(super) fn put_back(&self, window: &gtk::Window, root: &gtk::Widget, keys: &[String]) {
        let Some(pending) = self.pending.borrow().clone() else {
            return;
        };
        if put_back(root, &pending, keys) {
            self.pending.replace(None);
            self.parked.replace(None);
            return;
        }
        hold_near(root, &pending, keys);
        let parked = GtkWindowExt::focus(window).map(|widget| widget.downgrade());
        self.parked.replace(parked);
    }

    #[cfg(test)]
    pub(super) fn owed(&self) -> Option<Pending> {
        self.pending.borrow().clone()
    }
}

/// While the control `pending` names is held, focuses the row it sits in, so the focus stays on
/// the rule rather than wherever the window would move it.
fn hold_near(root: &gtk::Widget, pending: &Pending, keys: &[String]) {
    if let Some(row) = target(root, pending, keys)
        .and_then(|found| found.ancestor(gtk::ListBoxRow::static_type()))
        .filter(gtk::Widget::is_sensitive)
    {
        row.grab_focus();
    }
}

/// The name of the control under `root` holding the window's focus, where it carries one: what
/// the editor's redraw puts the focus back on.
pub(super) fn key(window: &gtk::Window, root: &gtk::Widget) -> Option<String> {
    match under(window, root, &[]) {
        Remembered::At(Pending::Named(name)) => Some(name),
        _ => None,
    }
}

/// Puts the focus back on the control named `key` under `root`, when the redraw drew it again.
pub(super) fn restore(root: &gtk::Widget, key: Option<&str>) {
    if let Some(found) = key.and_then(|key| named(root, key)) {
        focus(&found);
    }
}

/// Focuses `widget`, saying whether it took the focus; a text field keeps what it holds
/// unselected, with the caret at its end.
fn focus(widget: &gtk::Widget) -> bool {
    if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
        let taken = entry.grab_focus_without_selecting();
        entry.set_position(-1);
        taken
    } else {
        widget.grab_focus()
    }
}

/// The widget named `key` under `root`.
pub(super) fn named(root: &gtk::Widget, key: &str) -> Option<gtk::Widget> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == key {
            return Some(widget);
        }
        if let Some(found) = named(&widget, key) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}
