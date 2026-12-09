//! Calendar detail, editor, and delete-confirmation windows.

use std::{cell::Cell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::MailcalApp;

use super::{
    super::AppInput,
    date::{clock, date_from_wall, long_date, parse_wall},
    detail::{DetailView, present_detail},
    dialogs_series,
    editor::{EventEditor, EventForm},
    editor_fields::{append_fields, append_notes},
    invitees_editor, meeting_row,
    model::{CalendarDialog, DeleteRequest},
    repeat_editor, scheduling,
};
use crate::l10n;

/// Presents `dialog`, and hands back the detail window for the pane to keep current.
pub(super) fn present(
    parent: &adw::ApplicationWindow,
    dialog: &CalendarDialog,
    sender: relm4::Sender<AppInput>,
    app: Option<&Arc<MailcalApp>>,
    use_24_hour: bool,
) -> Option<DetailView> {
    match dialog {
        CalendarDialog::Detail(detail) => {
            return Some(present_detail(parent, detail, &sender, use_24_hour));
        }
        CalendarDialog::Editor(editor) => {
            present_editor(parent, editor, sender, app, use_24_hour);
        }
        CalendarDialog::ConfirmDelete(request) => {
            present_delete(parent, request, sender);
        }
    }
    None
}

fn present_editor(
    parent: &adw::ApplicationWindow,
    editor: &EventEditor,
    sender: relm4::Sender<AppInput>,
    app: Option<&Arc<MailcalApp>>,
    use_24_hour: bool,
) {
    let app = app.cloned();
    let window_title = if editor.editing.is_some() {
        l10n::event_edit_title()
    } else {
        l10n::event_new_title()
    };
    let (window, header) = modal(parent, window_title, 560, 680);
    let replacing = Rc::new(Cell::new(false));
    connect_dismiss(&window, &replacing, sender.clone());
    let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let cancel = gtk::Button::with_label(l10n::action_cancel());
    cancel.update_property(&[AccessibleProperty::Label(l10n::action_cancel())]);
    let closing = Rc::clone(&replacing);
    let dialog = window.clone();
    let input = sender.clone();
    cancel.connect_clicked(move |_| {
        closing.set(true);
        input.emit(AppInput::DismissCalendarDialog);
        dialog.close();
    });
    header.pack_start(&cancel);
    let save = gtk::Button::with_label(l10n::action_save());
    save.add_css_class("suggested-action");
    save.update_property(&[AccessibleProperty::Label(l10n::action_save())]);
    header.pack_end(&save);

    let form = gtk::Box::new(gtk::Orientation::Vertical, 12);
    form.set_margin_start(24);
    form.set_margin_end(24);
    form.set_margin_top(18);
    form.set_margin_bottom(24);
    let fields = append_fields(&form, editor, use_24_hour);
    let calendar = fields.calendar.clone();
    let meeting = meeting_row::append_meeting_row(&form, editor, &calendar);
    let notes = append_notes(&form, editor);
    let repeat_draft = repeat_editor::append_repeat_section(&form, editor);
    // Only when the answer is settled. An editor opened on one occurrence asks at Save which
    // occurrences were meant, so stating the answer up here would tell the user something the
    // next dialog contradicts.
    if editor
        .editing
        .as_ref()
        .is_some_and(|detail| detail.is_recurring)
        && !editor.asks_about_the_series()
    {
        let note = gtk::Label::new(Some(l10n::event_series_note()));
        note.set_wrap(true);
        note.set_xalign(0.0);
        form.append(&note);
    }
    let (invitees, take_typed, redraw_invitees) = invitees_editor::append_invitee_section(
        &form,
        editor,
        &calendar,
        app.clone(),
        Rc::clone(&meeting.invited),
    );
    let stack = gtk::Stack::new();
    let assistant_hooks = scheduling::entry::install(
        &window,
        &header,
        &stack,
        &form,
        &scheduling::entry::Form {
            editor,
            calendar: &calendar,
            when: fields.when.clone(),
            all_day: &fields.all_day,
            invitees: &invitees,
            redraw_invitees: &redraw_invitees,
            app: app.clone(),
            use_24_hour,
        },
    );
    let error = gtk::Label::new(Some(l10n::event_editor_invalid()));
    error.add_css_class("error");
    error.set_xalign(0.0);
    error.set_visible(false);
    form.append(&error);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&form));
    scroll.set_vexpand(true);
    stack.add_named(&scroll, Some("form"));
    stack.set_vexpand(true);
    shell.append(&stack);
    window.set_child(Some(&shell));

    let editor = editor.clone();
    let closing = Rc::clone(&replacing);
    let dialog = window.clone();
    let host = parent.clone();
    save.connect_clicked(move |_| {
        // An address typed but not yet added is meant to be on the list; one that cannot be
        // invited stops the save, with the field saying why.
        if !assistant_hooks.take_typed.as_ref()() {
            return;
        }
        if !take_typed() {
            assistant_hooks.show_form.as_ref()();
            return;
        }
        let buffer = notes.buffer();
        let form = EventForm {
            title: fields.title.text().to_string(),
            start: fields.start(),
            end: fields.end(),
            all_day: fields.all_day.is_active(),
            location: fields.location.text().to_string(),
            notes: buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .to_string(),
            calendar_index: calendar.selected(),
            repeat: repeat_draft.borrow().clone(),
            invitees: invitees.borrow().clone(),
            meeting: meeting.pick.borrow().clone(),
            meeting_chosen: meeting.chosen.get(),
        };
        if editor.intent(&form, false).is_err() {
            // Said on the form, so Save on the assistant goes back to it.
            assistant_hooks.show_form.as_ref()();
            error.set_visible(true);
            if form.title.trim().is_empty() {
                fields.title.grab_focus();
            }
            return;
        }
        let submit: Rc<dyn Fn(EventForm, bool)> = {
            let closing = Rc::clone(&closing);
            let dialog = dialog.clone();
            let sender = sender.clone();
            Rc::new(move |form: EventForm, this_occurrence_only: bool| {
                closing.set(true);
                sender.emit(AppInput::SubmitEventForm(
                    Box::new(form),
                    this_occurrence_only,
                ));
                dialog.close();
            })
        };
        // A whole-series save: what it costs the occurrences the user changed on their own goes
        // first when there is anything to say. Straight through when there is not; a server that
        // keeps them, a series holding none, or an edit that touches nothing they would lose.
        // Cancelling the question leaves this form exactly as it is.
        let commit_series: Rc<dyn Fn(EventForm)> = {
            let submit = Rc::clone(&submit);
            let host = host.clone();
            let app = app.clone();
            let editor = editor.clone();
            Rc::new(move |form: EventForm| {
                match dialogs_series::series_warning_for(app.as_ref(), &editor, &form) {
                    Some(warning) => {
                        let submit = Rc::clone(&submit);
                        dialogs_series::present_series_warning(&host, &warning, move || {
                            submit(form.clone(), false);
                        });
                    }
                    None => submit(form, false),
                }
            })
        };
        // Which occurrences the save meant. Only an editor opened on one occurrence has a
        // question to ask; anything else can only mean the series, and so does a changed repeat,
        // because a rule belongs to the series rather than to one instance of it.
        if editor.save_asks_about_the_series(&form) {
            let this_event = {
                let submit = Rc::clone(&submit);
                let form = form.clone();
                move || submit(form.clone(), true)
            };
            let all_events = {
                let commit = Rc::clone(&commit_series);
                let form = form.clone();
                move || commit(form.clone())
            };
            dialogs_series::present_edit_scope(&host, this_event, all_events);
            return;
        }
        commit_series(form);
    });
    window.present();
}

fn present_delete(
    parent: &adw::ApplicationWindow,
    request: &DeleteRequest,
    sender: relm4::Sender<AppInput>,
) {
    // Opened from one occurrence of a series: which occurrences the delete meant is the question
    // to put, and it replaces this confirmation rather than following it.
    if request.identity.asks_about_the_series() {
        dialogs_series::present_delete_scope(parent, request, sender);
        return;
    }
    let height = if request.is_recurring { 250 } else { 190 };
    let (window, _) = modal(parent, l10n::action_delete_event(), 420, height);
    let replacing = Rc::new(Cell::new(false));
    connect_dismiss(&window, &replacing, sender.clone());
    let shell = gtk::Box::new(gtk::Orientation::Vertical, 18);
    shell.set_margin_start(24);
    shell.set_margin_end(24);
    shell.set_margin_top(24);
    shell.set_margin_bottom(24);
    let question = gtk::Label::new(Some(l10n::event_delete_confirm()));
    question.add_css_class("title-2");
    question.set_wrap(true);
    shell.append(&question);
    if request.is_recurring {
        let note = gtk::Label::new(Some(l10n::event_series_note()));
        note.set_wrap(true);
        note.set_xalign(0.0);
        shell.append(&note);
    }
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(l10n::action_cancel());
    cancel.update_property(&[AccessibleProperty::Label(l10n::action_cancel())]);
    let closing = Rc::clone(&replacing);
    let dialog = window.clone();
    let input = sender.clone();
    cancel.connect_clicked(move |_| {
        closing.set(true);
        input.emit(AppInput::DismissCalendarDialog);
        dialog.close();
    });
    actions.append(&cancel);
    let delete = gtk::Button::with_label(l10n::action_delete());
    delete.add_css_class("destructive-action");
    delete.update_property(&[AccessibleProperty::Label(l10n::action_delete())]);
    let closing = Rc::clone(&replacing);
    let dialog = window.clone();
    let identity = request.identity.clone();
    delete.connect_clicked(move |_| {
        closing.set(true);
        sender.emit(AppInput::DeleteCalendarEvent(identity.clone()));
        dialog.close();
    });
    actions.append(&delete);
    shell.append(&actions);
    window.set_child(Some(&shell));
    window.present();
}

pub(super) fn modal(
    parent: &adw::ApplicationWindow,
    title: &str,
    width: i32,
    height: i32,
) -> (gtk::Window, adw::HeaderBar) {
    crate::ui::modal::new(parent, title, width, Some(height))
}

pub(super) fn connect_dismiss(
    window: &gtk::Window,
    replacing: &Rc<Cell<bool>>,
    sender: relm4::Sender<AppInput>,
) {
    let replacing = Rc::clone(replacing);
    window.connect_close_request(move |_| {
        if !replacing.get() {
            sender.emit(AppInput::DismissCalendarDialog);
        }
        gtk::glib::Propagation::Proceed
    });
}

pub(super) fn detail_row(label: &str, value: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(label)
        .subtitle(value)
        .use_markup(false)
        .build()
}

pub(super) fn title(value: &str) -> String {
    if value.trim().is_empty() {
        l10n::event_no_title().to_owned()
    } else {
        value.to_owned()
    }
}

/// An event's start and end as a person reads them: "Thursday 3 December 2026, 14:30", and an
/// end on the start's day as its time alone. An all-day event says its first and last day, where
/// the stored end is the exclusive day after. A value that will not parse is drawn as it came.
pub(super) fn detail_times(
    start: &str,
    end: &str,
    all_day: bool,
    use_24_hour: bool,
) -> (String, String) {
    if all_day {
        let first = date_from_wall(start).map_or_else(|| start.to_owned(), long_date);
        let last = date_from_wall(end)
            .and_then(time::Date::previous_day)
            .map_or_else(|| end.to_owned(), long_date);
        return (first, last);
    }
    let (from, to) = (parse_wall(start), parse_wall(end));
    let said = |at: Option<time::PrimitiveDateTime>, raw: &str, with_day: bool| {
        let Some(at) = at else {
            return raw.to_owned();
        };
        let time = clock(
            u32::from(at.hour()) * 60 + u32::from(at.minute()),
            use_24_hour,
        );
        if with_day {
            format!("{}, {time}", long_date(at.date()))
        } else {
            time
        }
    };
    let same_day = from
        .zip(to)
        .is_some_and(|(from, to)| from.date() == to.date());
    (said(from, start, true), said(to, end, !same_day))
}

pub(super) fn reminder(minutes: Option<i32>) -> String {
    match minutes {
        None => l10n::event_reminder_none().to_owned(),
        Some(value) if value <= 0 => l10n::event_reminder_at_start().to_owned(),
        Some(value) if value % 1440 == 0 => l10n::event_reminder_days(i64::from(value / 1440)),
        Some(value) if value % 60 == 0 => l10n::event_reminder_hours(i64::from(value / 60)),
        Some(value) => l10n::event_reminder_minutes(i64::from(value)),
    }
}

// Only the showcase hooks ask, so only their builds have it.
#[cfg(any(debug_assertions, feature = "dev-harness"))]
impl super::model::CalendarModel {
    /// Whether an event's detail is open.
    pub(crate) const fn shows_detail(&self) -> bool {
        matches!(self.dialog, Some(CalendarDialog::Detail(_)))
    }
}

#[cfg(test)]
mod tests {
    use super::{detail_times, reminder};
    use crate::ui::calendar::date::{long_date, parse_date};

    fn day(value: &str) -> String {
        long_date(parse_date(value).unwrap())
    }

    #[test]
    fn detail_times_are_words_not_wall_clock_strings() {
        let monday = day("2026-11-30");
        assert_eq!(
            detail_times("2026-11-30T16:00:00", "2026-11-30T16:45:00", false, true),
            (format!("{monday}, 16:00"), "16:45".to_owned())
        );
        assert_eq!(
            detail_times("2026-11-30T23:00:00", "2026-12-01T01:00:00", false, false),
            (
                format!("{monday}, 11 PM"),
                format!("{}, 1 AM", day("2026-12-01"))
            )
        );
        // The stored all-day end is the day after the last.
        assert_eq!(
            detail_times("2026-11-30", "2026-12-01", true, true),
            (monday.clone(), monday)
        );
    }

    #[test]
    fn reminder_uses_the_coarsest_exact_unit() {
        assert_eq!(reminder(Some(90)), "90 minutes before");
        assert_eq!(reminder(Some(120)), "2 hours before");
        assert_eq!(reminder(Some(2880)), "2 days before");
    }
}
