//! The controls the quick-create flyout and the editor window share, each a view of the editor's
//! draft: the calendar it goes on, the title, the time, the place, and the scope banner. A control
//! sends its change to the core and draws what the core's view says.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{CalendarRow, EventDraftChange, EventDraftScope};

use super::{editor::EventEditor, when::WhenRows};
use crate::{l10n, ui::icons};

/// A row of the form: a dim glyph in a fixed column, then `content`, as Outlook lays its fields.
pub(super) fn icon_row(icon: &str, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let glyph = gtk::Image::from_icon_name(icon);
    glyph.add_css_class("dim-label");
    glyph.set_valign(gtk::Align::Center);
    glyph.set_size_request(20, -1);
    row.append(&glyph);
    content.set_hexpand(true);
    row.append(content);
    row
}

/// A calendar as a picker names it: its account's address while the core names the accounts.
pub(super) fn calendar_label(calendar: &CalendarRow, named: bool) -> String {
    if named {
        format!("{} · {}", calendar.account_address, calendar.name)
    } else {
        calendar.name.clone()
    }
}

/// The calendar the event goes on: a dot in its colour, the account's address over the
/// calendar's name, and on a new event a menu of the others.
pub(super) fn calendar_header(editor: &EventEditor) -> gtk::Widget {
    let dot = gtk::DrawingArea::new();
    dot.set_content_width(12);
    dot.set_content_height(12);
    dot.set_valign(gtk::Align::Center);
    let address = gtk::Label::new(None);
    address.set_xalign(0.0);
    address.add_css_class("heading");
    let name = gtk::Label::new(None);
    name.set_xalign(0.0);
    name.add_css_class("caption");
    name.add_css_class("dim-label");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.append(&address);
    words.append(&name);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&dot);
    content.append(&words);
    {
        let (dot, address, name) = (dot.clone(), address.clone(), name.clone());
        editor.follow(move |view| {
            let Some(calendar) = &view.calendar else {
                return;
            };
            address.set_text(&calendar.account_address);
            name.set_text(&calendar.name);
            let hex = calendar.color.hex.clone();
            dot.set_draw_func(move |_, context, width, height| {
                if let Ok(colour) = gtk::gdk::RGBA::parse(hex.as_str()) {
                    context.set_source_rgba(
                        f64::from(colour.red()),
                        f64::from(colour.green()),
                        f64::from(colour.blue()),
                        1.0,
                    );
                }
                let radius = f64::from(width.min(height)) / 2.0;
                context.arc(radius, radius, radius, 0.0, std::f64::consts::TAU);
                let _ = context.fill();
            });
            dot.queue_draw();
        });
    }
    let draft = editor.draft();
    if !editor.view().can_change_calendar {
        return content.upcast();
    }
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("navigation-sidebar");
    for calendar in &draft.calendars {
        let label = gtk::Label::new(Some(&calendar_label(calendar, draft.named)));
        label.set_xalign(0.0);
        list.append(&label);
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&list));
    let button = gtk::MenuButton::new();
    button.set_child(Some(&content));
    button.set_always_show_arrow(true);
    button.add_css_class("flat");
    button.set_halign(gtk::Align::Start);
    button.set_widget_name("event-calendar");
    button.update_property(&[AccessibleProperty::Label(l10n::event_pick_calendar())]);
    button.set_popover(Some(&popover));
    let picker = editor.clone();
    list.connect_row_activated(move |_, row| {
        popover.popdown();
        if let Ok(index) = u32::try_from(row.index()) {
            picker.apply(EventDraftChange::Calendar { index });
        }
    });
    button.upcast()
}

/// The title, focused when the form opens. `large` is the window's, which reads as a heading.
pub(super) fn title_entry(editor: &EventEditor, large: bool) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_text(&editor.view().title);
    entry.set_placeholder_text(Some(l10n::event_title_placeholder()));
    entry.update_property(&[AccessibleProperty::Label(l10n::event_title_label())]);
    entry.set_widget_name("event-title");
    if large {
        entry.add_css_class("title-3");
    }
    let editor = editor.clone();
    entry.connect_changed(move |entry| {
        editor.apply(EventDraftChange::Title {
            title: entry.text().to_string(),
        });
    });
    entry
}

/// A one-line text field over one value of the draft.
pub(super) fn text_entry(
    initial: &str,
    placeholder: &str,
    name: &str,
    editor: &EventEditor,
    change: fn(String) -> EventDraftChange,
) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.set_placeholder_text(Some(placeholder));
    entry.update_property(&[AccessibleProperty::Label(placeholder)]);
    entry.set_widget_name(name);
    let editor = editor.clone();
    entry.connect_changed(move |entry| editor.apply(change(entry.text().to_string())));
    entry
}

/// The place.
pub(super) fn location_entry(editor: &EventEditor) -> gtk::Entry {
    text_entry(
        &editor.view().location,
        l10n::event_location(),
        "event-location",
        editor,
        |location| EventDraftChange::Location { location },
    )
}

/// The time: the start's day and time, "to", the end's, and All day; the rows and the switch the
/// scheduling assistant also edits.
pub(super) struct TimeRow {
    pub(super) row: gtk::Box,
    pub(super) rows: WhenRows,
    pub(super) all_day: gtk::Switch,
}

pub(super) fn time_row(editor: &EventEditor, use_24_hour: bool, compact: bool) -> TimeRow {
    let changed = {
        let editor = editor.clone();
        std::rc::Rc::new(move || editor.changed())
    };
    let rows = WhenRows::with_end_day(editor.when(), use_24_hour, !compact, changed);
    let (start, end) = rows.boxes();
    let to = gtk::Label::new(Some(l10n::event_time_to()));
    to.add_css_class("dim-label");
    let all_day = gtk::Switch::new();
    all_day.set_active(editor.view().all_day);
    all_day.set_valign(gtk::Align::Center);
    all_day.update_property(&[AccessibleProperty::Label(l10n::calendar_all_day())]);
    all_day.set_widget_name("event-all-day");
    let all_day_label = gtk::Label::new(Some(l10n::calendar_all_day()));
    let switch = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    switch.append(&all_day);
    switch.append(&all_day_label);
    // An edit keeps the event's form, so it offers no switch.
    switch.set_visible(editor.view().offers_all_day);
    {
        let (rows, editor) = (rows.clone(), editor.clone());
        all_day.connect_active_notify(move |switch| {
            if editor.view().all_day != switch.is_active() {
                rows.set_all_day(switch.is_active());
                editor.changed();
            }
        });
    }
    let span = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    span.append(start);
    span.append(&to);
    span.append(end);
    // A compact form puts the switch on its own line above the times, as Outlook's flyout does;
    // the window puts it after them, and wraps it under them when narrow.
    let content: gtk::Widget = if compact {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        column.append(&switch);
        column.append(&span);
        column.upcast()
    } else {
        let times = gtk::FlowBox::new();
        times.set_selection_mode(gtk::SelectionMode::None);
        times.set_max_children_per_line(2);
        times.set_column_spacing(12);
        times.set_row_spacing(6);
        times.append(&span);
        times.append(&switch);
        times.upcast()
    };
    TimeRow {
        row: icon_row(icons::EVENT_TIME, &content),
        rows,
        all_day,
    }
}

/// What the editor is about to change, where that is a series: one occurrence of it, or every
/// event in it. Nothing for an event that does not repeat.
pub(super) fn scope_banner(editor: &EventEditor) -> Option<gtk::Widget> {
    let text = match editor.scope() {
        EventDraftScope::Occurrence => l10n::event_scope_banner_occurrence(),
        EventDraftScope::Series => l10n::event_series_note(),
        EventDraftScope::New | EventDraftScope::Event => return None,
    };
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    let frame = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    frame.add_css_class("card");
    frame.set_widget_name("event-scope-banner");
    let glyph = gtk::Image::from_icon_name(icons::REPEATS);
    glyph.set_margin_start(10);
    frame.append(&glyph);
    label.set_margin_top(8);
    label.set_margin_bottom(8);
    label.set_margin_end(10);
    frame.append(&label);
    Some(frame.upcast())
}
