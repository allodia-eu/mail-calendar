//! The editor window's action bar as drawn: the core's items in its order, each enabled as the
//! core says and saying why where it is not, and redrawn as the draft changes. Which items the bar
//! holds is the core's rule and is tested there.
//!
//! Called from the crate's single `gtk::init` test.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{EventDraftChange, EventDraftScope};

use super::{Handlers, action_bar};
use crate::{
    l10n,
    ui::calendar::editor::{
        EventEditor,
        tests::{edit_editor, new_editor},
    },
};

/// Every item's button on the bar, in order.
fn buttons(bar: &gtk::Box) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    let mut stack = vec![bar.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = stack.pop() {
        if let Ok(button) = widget.clone().downcast::<gtk::Button>()
            && (button.widget_name().starts_with("event-")
                || button.widget_name() == "scheduling-assistant")
        {
            found.push(button);
            continue;
        }
        let mut children = Vec::new();
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            children.push(next);
        }
        stack.extend(children.into_iter().rev());
    }
    found
}

fn names(bar: &gtk::Box) -> Vec<String> {
    buttons(bar)
        .iter()
        .map(|button| button.widget_name().to_string())
        .collect()
}

fn named(bar: &gtk::Box, name: &str) -> gtk::Button {
    buttons(bar)
        .into_iter()
        .find(|button| button.widget_name() == name)
        .unwrap_or_else(|| panic!("no {name} on the bar"))
}

fn bar_over(editor: &EventEditor, picked: &Rc<RefCell<Vec<&'static str>>>) -> gtk::Box {
    let pick = |name: &'static str| -> Rc<dyn Fn()> {
        let picked = Rc::clone(picked);
        Rc::new(move || picked.borrow_mut().push(name))
    };
    action_bar(
        editor,
        Handlers {
            save: pick("save"),
            discard: pick("discard"),
            delete: pick("delete"),
            assistant: pick("assistant"),
        },
    )
}

pub(crate) fn a_new_event_draws_save_and_discard_then_the_assistant() {
    let editor = new_editor();
    let picked = Rc::default();
    let bar = bar_over(&editor, &picked);
    assert_eq!(
        names(&bar),
        ["event-save", "event-discard", "scheduling-assistant"]
    );
    named(&bar, "event-discard").emit_clicked();
    named(&bar, "scheduling-assistant").emit_clicked();
    assert_eq!(*picked.borrow(), ["discard", "assistant"]);
}

pub(crate) fn save_waits_on_a_title_and_says_so() {
    let editor = new_editor();
    let bar = bar_over(&editor, &Rc::default());
    let save = named(&bar, "event-save");
    assert!(!save.is_sensitive());
    assert_eq!(
        save.tooltip_text().as_deref(),
        Some(l10n::event_title_missing())
    );
    editor.apply(EventDraftChange::Title {
        title: "Standup".into(),
    });
    let save = named(&bar, "event-save");
    assert!(save.is_sensitive());
    assert_eq!(save.tooltip_text(), None);
}

pub(crate) fn an_edit_adds_delete_and_a_calendar_without_invitations_drops_the_assistant() {
    let editor = edit_editor(EventDraftScope::Occurrence);
    let picked = Rc::default();
    let bar = bar_over(&editor, &picked);
    assert_eq!(
        names(&bar),
        ["event-save", "event-discard", "event-window-delete"]
    );
    named(&bar, "event-window-delete").emit_clicked();
    assert_eq!(*picked.borrow(), ["delete"]);

    let editor = new_editor();
    let bar = bar_over(&editor, &Rc::default());
    editor.apply(EventDraftChange::Calendar { index: 0 });
    assert_eq!(names(&bar), ["event-save", "event-discard"]);
}
