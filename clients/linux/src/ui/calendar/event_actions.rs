//! The editor window's action bar (`docs/event-editor.md`, section 2): one row under the header
//! bar, drawn from the core's `EventDraftView::actions`. Items leave from the end into a ⋯ menu
//! when the window is too narrow, as the mail command bar's do; this file gives each item its words
//! and glyph and says which of the window's own closures it runs. It decides nothing.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gio};
use mailcal_bindings::{
    EventDraftAction, EventDraftActionBar, EventDraftActionBlock, EventDraftActionItem,
    EventDraftProblem, SchedulingNotOffered,
};

use super::{
    super::command_overflow::{OverflowEntry, OverflowRow},
    editor::EventEditor,
};
use crate::{l10n, ui::icons};

/// The prefix the bar's items are inserted under, for its ⋯ menu.
const GROUP: &str = "event-bar";

/// What each item runs; the window owns them.
pub(super) struct Handlers {
    pub(super) save: Rc<dyn Fn()>,
    pub(super) discard: Rc<dyn Fn()>,
    pub(super) delete: Rc<dyn Fn()>,
    pub(super) assistant: Rc<dyn Fn()>,
}

struct Slot {
    button: gtk::Button,
    action: gio::SimpleAction,
}

/// The bar, following `editor`: a change to the draft that enables or blocks an item redraws it.
pub(super) fn action_bar(editor: &EventEditor, handlers: Handlers) -> gtk::Box {
    let row = OverflowRow::new();
    row.widget().set_margin_start(6);
    row.widget().set_margin_end(6);
    let group = gio::SimpleActionGroup::new();
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .accessible_role(gtk::AccessibleRole::Toolbar)
        .build();
    root.set_margin_top(4);
    root.set_margin_bottom(4);
    root.append(row.widget());
    root.insert_action_group(GROUP, Some(&group));

    let handlers = Rc::new(handlers);
    let slots: Rc<RefCell<Vec<Slot>>> = Rc::default();
    let shape: RefCell<Vec<Vec<EventDraftAction>>> = RefCell::default();
    let draw = move |bar: &EventDraftActionBar| {
        let wanted = actions_of(bar);
        if *shape.borrow() != wanted {
            rebuild(&row, &group, &slots, bar, &handlers);
            shape.replace(wanted);
        }
        let items = bar.sections.iter().flat_map(|section| &section.items);
        for (slot, item) in slots.borrow().iter().zip(items) {
            update(slot, item);
        }
        row.refit();
    };
    draw(&editor.view().actions);
    editor.follow(move |view| draw(&view.actions));
    root
}

fn actions_of(bar: &EventDraftActionBar) -> Vec<Vec<EventDraftAction>> {
    bar.sections
        .iter()
        .map(|section| section.items.iter().map(|item| item.action).collect())
        .collect()
}

fn rebuild(
    row: &OverflowRow,
    group: &gio::SimpleActionGroup,
    slots: &RefCell<Vec<Slot>>,
    bar: &EventDraftActionBar,
    handlers: &Rc<Handlers>,
) {
    for name in group.list_actions() {
        group.remove_action(&name);
    }
    let mut entries = Vec::new();
    let mut built = Vec::new();
    for (section, items) in bar.sections.iter().enumerate() {
        for item in &items.items {
            let name = format!("item-{}", built.len());
            let content = adw::ButtonContent::new();
            content.set_icon_name(icon(item.action));
            content.set_label(label(item.action));
            let button = gtk::Button::new();
            button.set_child(Some(&content));
            button.add_css_class("flat");
            button.set_valign(gtk::Align::Center);
            button.set_widget_name(widget_name(item.action));
            button.update_property(&[AccessibleProperty::Label(label(item.action))]);
            let run = runner(item.action, handlers);
            let on_click = Rc::clone(&run);
            button.connect_clicked(move |_| on_click());
            let action = gio::SimpleAction::new(&name, None);
            action.connect_activate(move |_, _| run());
            group.add_action(&action);
            entries.push(OverflowEntry {
                widget: button.clone().upcast(),
                section,
                label: label(item.action).to_owned(),
                action: format!("{GROUP}.{name}"),
                submenu: None,
            });
            built.push(Slot { button, action });
        }
    }
    row.set_entries(entries, Vec::new());
    slots.replace(built);
}

fn runner(action: EventDraftAction, handlers: &Rc<Handlers>) -> Rc<dyn Fn()> {
    let handlers = Rc::clone(handlers);
    Rc::new(move || match action {
        EventDraftAction::Save => (handlers.save)(),
        EventDraftAction::Discard => (handlers.discard)(),
        EventDraftAction::Delete => (handlers.delete)(),
        EventDraftAction::SchedulingAssistant => (handlers.assistant)(),
    })
}

fn update(slot: &Slot, item: &EventDraftActionItem) {
    slot.button.set_sensitive(item.enabled);
    slot.action.set_enabled(item.enabled);
    // A disabled item says why where the pointer finds it.
    slot.button.set_tooltip_text(item.blocked.map(reason));
    if item.action == EventDraftAction::Delete {
        slot.button.add_css_class("destructive-action");
    }
}

fn label(action: EventDraftAction) -> &'static str {
    match action {
        EventDraftAction::Save => l10n::action_save(),
        EventDraftAction::Discard => l10n::action_discard(),
        EventDraftAction::Delete => l10n::action_delete(),
        EventDraftAction::SchedulingAssistant => l10n::scheduling_title(),
    }
}

fn icon(action: EventDraftAction) -> &'static str {
    match action {
        EventDraftAction::Save => icons::EVENT_SAVE,
        EventDraftAction::Discard => icons::EVENT_DISCARD,
        EventDraftAction::Delete => icons::EVENT_DELETE,
        EventDraftAction::SchedulingAssistant => icons::SCHEDULING,
    }
}

/// The names the test agent and the UI legs find each item by.
fn widget_name(action: EventDraftAction) -> &'static str {
    match action {
        EventDraftAction::Save => "event-save",
        EventDraftAction::Discard => "event-discard",
        EventDraftAction::Delete => "event-window-delete",
        EventDraftAction::SchedulingAssistant => "scheduling-assistant",
    }
}

fn reason(block: EventDraftActionBlock) -> &'static str {
    match block {
        EventDraftActionBlock::Problem {
            problem: EventDraftProblem::Title,
        } => l10n::event_title_missing(),
        EventDraftActionBlock::Problem {
            problem: EventDraftProblem::Range,
        } => l10n::event_editor_invalid(),
        EventDraftActionBlock::Scheduling {
            reason: SchedulingNotOffered::ServerCannot,
        } => l10n::scheduling_not_offered_server(),
        EventDraftActionBlock::Scheduling {
            reason: SchedulingNotOffered::AccountCannot,
        } => l10n::scheduling_not_offered_account(),
    }
}

#[cfg(test)]
#[path = "event_actions_tests.rs"]
pub(crate) mod tests;
