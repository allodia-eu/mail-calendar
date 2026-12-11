//! The peek (`docs/event-editor.md`): a popover beside the event a click opened, saying when it is,
//! how it repeats and where, with Join, the answer to an invitation, and Edit and Delete. On one
//! occurrence of a series, Edit and Delete each ask *This event · All events* as a menu, so the
//! editor opens already scoped and a delete needs no second question (`docs/calendar.md`).
//! The expand button opens the detail window, which says everything.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{EventEditScope, InvitationResponse};

use super::{
    super::AppInput,
    anchor, answer,
    conference::conference_group,
    dialogs::{detail_times, title},
    draft_fields::icon_row,
    editor::EventDetails,
    model::EventIdentity,
    repeat,
};
use crate::{l10n, ui::icons};

const WIDTH: i32 = 380;

/// Opens the peek over `detail`, pointing at `rect` in `parent`.
pub(super) fn present_peek(
    parent: &gtk::Widget,
    rect: &gtk::gdk::Rectangle,
    detail: &EventDetails,
    sender: relm4::Sender<AppInput>,
    use_24_hour: bool,
) {
    let popover = gtk::Popover::new();
    popover.set_widget_name("event-peek");
    popover.set_parent(parent);
    popover.set_pointing_to(Some(rect));
    popover.set_position(gtk::PositionType::Right);
    let handled = Rc::new(Cell::new(false));
    let close: Rc<dyn Fn()> = {
        let (popover, handled) = (popover.clone(), Rc::clone(&handled));
        Rc::new(move || {
            handled.set(true);
            popover.popdown();
        })
    };

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_size_request(WIDTH, -1);
    content.set_margin_start(14);
    content.set_margin_end(14);
    content.set_margin_top(12);
    content.set_margin_bottom(12);

    let heading = gtk::Label::new(Some(&title(&detail.title)));
    heading.add_css_class("title-3");
    heading.set_xalign(0.0);
    heading.set_wrap(true);
    heading.set_hexpand(true);
    let expand = gtk::Button::from_icon_name(icons::EXPAND);
    expand.add_css_class("flat");
    expand.set_valign(gtk::Align::Start);
    expand.set_tooltip_text(Some(l10n::event_open_details()));
    expand.update_property(&[AccessibleProperty::Label(l10n::event_open_details())]);
    {
        let (close, sender) = (Rc::clone(&close), sender.clone());
        expand.connect_clicked(move |_| {
            close();
            sender.emit(AppInput::ExpandEventDetail);
        });
    }
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    top.append(&heading);
    top.append(&expand);
    content.append(&top);

    content.append(&icon_row(
        icons::EVENT_TIME,
        &when_lines(detail, use_24_hour),
    ));
    if let Some(place) = detail
        .display_location
        .as_deref()
        .filter(|place| !place.is_empty())
    {
        content.append(&icon_row(icons::EVENT_LOCATION, &dim_wrapped(place, false)));
    }
    if let Some(conference) = detail.conferences.first() {
        content.append(&conference_group(conference, 0));
    }
    if let Some(current) = detail.my_answer {
        let event = EventIdentity {
            account: detail.account.clone(),
            key: detail.key.clone(),
            occurrence: String::new(),
        };
        let on_answer: answer::OnAnswer = {
            let (close, sender) = (Rc::clone(&close), sender.clone());
            Rc::new(move |response, subject| {
                let declined = matches!(response, InvitationResponse::Decline);
                sender.emit(AppInput::RespondToEvent(event.clone(), response, subject));
                if declined {
                    close();
                }
            })
        };
        content.append(&answer::answer_group(
            current,
            &title(&detail.title),
            false,
            &on_answer,
        ));
    }
    if detail.can_write {
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&write_controls(detail, &sender, &close));
    }
    popover.set_child(Some(&content));
    popover.connect_closed(move |popover| {
        if !handled.get() {
            sender.emit(AppInput::DismissCalendarDialog);
        }
        let popover = popover.clone();
        gtk::glib::idle_add_local_once(move || popover.unparent());
    });
    anchor::follow_content_size(&popover);
    popover.popup();
}

/// The day, the hours and, for a series, how it repeats.
fn when_lines(detail: &EventDetails, use_24_hour: bool) -> gtk::Box {
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let (start, end) = detail_times(&detail.start, &detail.end, detail.all_day, use_24_hour);
    let said = if start == end {
        start
    } else {
        l10n::event_time_span(&start, &end)
    };
    lines.append(&dim_wrapped(&said, false));
    if detail.is_recurring {
        lines.append(&dim_wrapped(
            &repeat::sentence(detail.repeat_summary.as_ref(), true),
            true,
        ));
    }
    lines
}

fn dim_wrapped(text: &str, dim: bool) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    if dim {
        label.add_css_class("dim-label");
    }
    label
}

/// Edit and Delete. On one occurrence of a series each is a menu of *This event · All events*;
/// otherwise Edit opens the editor and Delete asks first, as every one-off delete does.
pub(super) fn write_controls(
    detail: &EventDetails,
    sender: &relm4::Sender<AppInput>,
    close: &Rc<dyn Fn()>,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let scoped = detail.is_recurring && !detail.occurrence.is_empty();
    let identity = EventIdentity {
        account: detail.account.clone(),
        key: detail.key.clone(),
        occurrence: detail.occurrence.clone(),
    };
    if scoped {
        let edit = scope_menu(
            l10n::action_edit(),
            "event-edit",
            AppInput::BeginEditEvent,
            sender,
            close,
        );
        edit.add_css_class("suggested-action");
        row.append(&edit);
        let delete = scope_menu(
            l10n::action_delete(),
            "event-delete",
            move |scope| {
                let mut identity = identity.clone();
                // An empty token is what the dispatch reads as the whole series.
                if scope == EventEditScope::AllEvents {
                    identity.occurrence.clear();
                }
                AppInput::DeleteCalendarEvent(identity)
            },
            sender,
            close,
        );
        delete.add_css_class("destructive-action");
        row.append(&delete);
        return row;
    }
    let edit = gtk::Button::with_label(l10n::action_edit());
    edit.set_widget_name("event-edit");
    edit.add_css_class("suggested-action");
    {
        let (sender, close) = (sender.clone(), Rc::clone(close));
        edit.connect_clicked(move |_| {
            close();
            sender.emit(AppInput::BeginEditEvent(EventEditScope::AllEvents));
        });
    }
    row.append(&edit);
    let delete = gtk::Button::with_label(l10n::action_delete());
    delete.set_widget_name("event-delete");
    delete.add_css_class("destructive-action");
    {
        let (sender, close) = (sender.clone(), Rc::clone(close));
        delete.connect_clicked(move |_| {
            close();
            sender.emit(AppInput::RequestDeleteCurrentEvent);
        });
    }
    row.append(&delete);
    row
}

/// A button whose menu offers *This event* and *All events*, each sending `input` for its scope.
fn scope_menu(
    label: &str,
    name: &str,
    input: impl Fn(EventEditScope) -> AppInput + 'static,
    sender: &relm4::Sender<AppInput>,
    close: &Rc<dyn Fn()>,
) -> gtk::MenuButton {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::new();
    let input = Rc::new(input);
    for (words, scope) in [
        (l10n::event_series_scope_this(), EventEditScope::ThisEvent),
        (l10n::event_series_scope_all(), EventEditScope::AllEvents),
    ] {
        let choice = gtk::Button::with_label(words);
        choice.add_css_class("flat");
        let (sender, close, input, popover) = (
            sender.clone(),
            Rc::clone(close),
            Rc::clone(&input),
            popover.clone(),
        );
        choice.connect_clicked(move |_| {
            popover.popdown();
            close();
            sender.emit(input(scope));
        });
        list.append(&choice);
    }
    popover.set_child(Some(&list));
    let button = gtk::MenuButton::new();
    button.set_label(label);
    button.set_widget_name(name);
    button.set_always_show_arrow(true);
    button.update_property(&[AccessibleProperty::Label(label)]);
    button.set_popover(Some(&popover));
    button
}
