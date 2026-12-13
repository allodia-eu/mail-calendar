//! What opens over the calendar: the peek, the quick-create flyout, the editor window, the detail
//! window and the delete confirmation.

use std::{cell::Cell, rc::Rc, sync::Arc};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::MailcalApp;

use super::{
    super::AppInput,
    anchor,
    date::{clock, date_from_wall, long_date, parse_wall},
    detail::{DetailView, present_detail},
    dialogs_series,
    event_window::present_event_window,
    flyout::present_flyout,
    model::{CalendarDialog, DeleteRequest},
    peek::present_peek,
};
use crate::l10n;

/// Presents `dialog`, and hands back the detail window for the pane to keep current. A popover
/// hangs off `fallback`, the pane's surfaces, and points where the grid said it should (`anchor`).
pub(super) fn present(
    parent: &adw::ApplicationWindow,
    fallback: &gtk::Widget,
    dialog: &CalendarDialog,
    sender: relm4::Sender<AppInput>,
    app: Option<&Arc<MailcalApp>>,
    use_24_hour: bool,
) -> Option<DetailView> {
    let pointing = || anchor::take(fallback);
    match dialog {
        CalendarDialog::Peek(detail) => {
            let (widget, rect) = pointing();
            present_peek(&widget, &rect, detail, sender, use_24_hour);
        }
        CalendarDialog::Detail(detail) => {
            return Some(present_detail(parent, detail, &sender, use_24_hour));
        }
        CalendarDialog::QuickCreate(draft) => {
            let (widget, rect) = pointing();
            present_flyout(&widget, &rect, draft, sender, app, use_24_hour);
        }
        CalendarDialog::Editor(draft) => {
            present_event_window(parent, draft, sender, app, use_24_hour);
        }
        CalendarDialog::ConfirmDelete(request) => {
            present_delete(parent, request, sender);
        }
    }
    None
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
    /// Opens `event` as a click on its block would, beside the block, once the grid has drawn
    /// it: an open no pointer made otherwise points at no block at all.
    pub(crate) fn open_when_drawn(&mut self, event: super::EventIdentity) {
        self.open_when_drawn = Some(event);
    }

    /// Whether the editor window is open.
    pub(crate) const fn shows_editor(&self) -> bool {
        matches!(self.dialog, Some(CalendarDialog::Editor(_)))
    }

    /// The editor window over a whole event, as Edit opens it from the peek.
    pub(crate) fn edit_event(&mut self, app: &MailcalApp, event: super::EventIdentity) {
        if let Some(draft) = app.event_draft_edit(
            event.account,
            event.key,
            None,
            mailcal_bindings::EventEditScope::AllEvents,
        ) {
            self.open_dialog(CalendarDialog::Editor(draft));
        }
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
