//! The quick-create flyout (`docs/event-editor.md`): a popover beside the slot drawn on the grid,
//! or under the New event button, holding what most events need. "More options" and the expand
//! button hand the draft as it stands to the editor window; Discard and a click outside drop it.

use std::{cell::Cell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{EventDraft, EventDraftChange, EventDraftProblem, MailcalApp};

use super::{
    super::AppInput,
    anchor,
    draft_fields::{calendar_header, icon_row, location_entry, time_row, title_entry},
    editor::EventEditor,
    invitees_editor, meeting_row,
};
use crate::{l10n, ui::icons};

/// The flyout's width: room for the start and end with their durations.
const WIDTH: i32 = 440;

/// Opens the flyout over `draft`, pointing at `rect` in `parent`.
pub(super) fn present_flyout(
    parent: &gtk::Widget,
    rect: &gtk::gdk::Rectangle,
    draft: &EventDraft,
    sender: relm4::Sender<AppInput>,
    app: Option<&Arc<MailcalApp>>,
    use_24_hour: bool,
) {
    let editor = EventEditor::new(draft.clone());
    let popover = gtk::Popover::new();
    popover.set_widget_name("event-flyout");
    popover.set_parent(parent);
    popover.set_pointing_to(Some(rect));
    popover.set_position(gtk::PositionType::Right);
    // Set when the flyout closes for a reason that has told the model already.
    let handled = Rc::new(Cell::new(false));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_size_request(WIDTH, -1);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(12);
    content.set_margin_bottom(12);

    let expand = gtk::Button::from_icon_name(icons::EXPAND);
    expand.add_css_class("flat");
    expand.set_valign(gtk::Align::Start);
    expand.set_tooltip_text(Some(l10n::event_more_options()));
    expand.update_property(&[AccessibleProperty::Label(l10n::event_more_options())]);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let header = calendar_header(&editor);
    header.set_hexpand(true);
    top.append(&header);
    top.append(&expand);
    content.append(&top);

    let title = title_entry(&editor, false);
    content.append(&icon_row(icons::DRAFTS, &title));

    // The people, behind a link until asked for, and only where the draft can invite. Shown at
    // once rather than revealed: each frame of a reveal would resize the popover again.
    let people = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let (_, take_typed, _) =
        invitees_editor::append_invitee_section(&people, &editor, app.cloned());
    people.set_visible(false);
    let add = gtk::Button::with_label(l10n::event_add_attendees());
    add.add_css_class("flat");
    add.set_halign(gtk::Align::Start);
    let people_row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    people_row.append(&add);
    people_row.append(&people);
    let people_row = icon_row(icons::EVENT_PEOPLE, &people_row);
    {
        let people = people.clone();
        add.connect_clicked(move |add| {
            people.set_visible(true);
            add.set_visible(false);
        });
    }
    {
        let people_row = people_row.clone();
        editor.follow(move |view| people_row.set_visible(view.offers_invitees));
    }
    content.append(&people_row);

    let time = time_row(&editor, use_24_hour, true);
    content.append(&time.row);
    let meeting = icon_row(icons::VIDEO_MEETING, &meeting_row::meeting_row(&editor));
    {
        let meeting = meeting.clone();
        editor.follow(move |view| meeting.set_visible(view.meeting.is_some()));
    }
    content.append(&meeting);
    content.append(&icon_row(icons::EVENT_LOCATION, &location_entry(&editor)));
    content.append(&icon_row(icons::EVENT_NOTES, &notes_field(&editor)));

    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_xalign(0.0);
    error.set_wrap(true);
    error.set_visible(false);
    content.append(&error);

    let more = gtk::Button::with_label(l10n::event_more_options());
    more.add_css_class("flat");
    let discard = gtk::Button::with_label(l10n::action_discard());
    let save = gtk::Button::with_label(l10n::action_save());
    save.add_css_class("suggested-action");
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    more.set_hexpand(true);
    more.set_halign(gtk::Align::Start);
    footer.append(&more);
    footer.append(&discard);
    footer.append(&save);
    content.append(&footer);
    popover.set_child(Some(&content));

    let to_window: Rc<dyn Fn()> = {
        let (editor, popover, handled, sender, take_typed) = (
            editor.clone(),
            popover.clone(),
            Rc::clone(&handled),
            sender.clone(),
            Rc::clone(&take_typed),
        );
        Rc::new(move || {
            // An address typed but not yet added goes with the draft, as Save would take it.
            if !take_typed() {
                return;
            }
            handled.set(true);
            sender.emit(AppInput::ExpandEventDraft(Box::new(editor.draft())));
            popover.popdown();
        })
    };
    {
        let to_window = Rc::clone(&to_window);
        expand.connect_clicked(move |_| to_window());
    }
    more.connect_clicked(move |_| to_window());
    {
        let popover = popover.clone();
        discard.connect_clicked(move |_| popover.popdown());
    }
    {
        let (editor, popover, handled, sender) = (
            editor.clone(),
            popover.clone(),
            Rc::clone(&handled),
            sender.clone(),
        );
        save.connect_clicked(move |_| {
            if !take_typed() {
                return;
            }
            let view = editor.view();
            if let Some(problem) = view.problems.first() {
                error.set_text(match problem {
                    EventDraftProblem::Title => l10n::event_title_missing(),
                    EventDraftProblem::Range => l10n::event_editor_invalid(),
                });
                error.set_visible(true);
                if *problem == EventDraftProblem::Title {
                    title.grab_focus();
                }
                return;
            }
            handled.set(true);
            sender.emit(AppInput::SaveEventDraft(Box::new(editor.draft())));
            popover.popdown();
        });
    }
    popover.connect_closed(move |popover| {
        if !handled.get() {
            sender.emit(AppInput::DismissCalendarDialog);
        }
        // After the close has finished: unparenting inside it would tear the popover down
        // under GTK's own handler.
        let popover = popover.clone();
        gtk::glib::idle_add_local_once(move || popover.unparent());
    });
    anchor::follow_content_size(&popover);
    popover.popup();
}

/// A few lines of notes; the window's editor takes longer ones.
fn notes_field(editor: &EventEditor) -> gtk::Widget {
    let view = gtk::TextView::new();
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_top_margin(6);
    view.set_bottom_margin(6);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_widget_name("event-notes");
    view.update_property(&[AccessibleProperty::Label(l10n::event_notes())]);
    view.buffer().set_text(&editor.view().notes);
    let editor = editor.clone();
    view.buffer().connect_changed(move |buffer| {
        let notes = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .to_string();
        editor.apply(EventDraftChange::Notes { notes });
    });
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&view));
    scroll.set_min_content_height(56);
    scroll.set_max_content_height(120);
    scroll.set_propagate_natural_height(true);
    scroll.add_css_class("card");
    scroll.upcast()
}
