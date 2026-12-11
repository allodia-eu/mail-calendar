//! Composed agenda and month surfaces (the pinch-sensitive time grid remains drawn).

use std::{cell::RefCell, collections::HashSet};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{CalendarSnapshot, MonthPage};

use super::{
    super::AppInput,
    date::{clock, local_date_time, parse_date},
    meeting,
    model::{CalendarModel, EventIdentity},
    paint,
};
use crate::{l10n, ui::icons};

const MONTH_CAPACITY: usize = 4;

/// What the agenda last drew. The pane renders on every input the app receives, the time-zone
/// poll included, and rebuilding replaces every row: a press on a button that is replaced before
/// GTK delivers it is lost, and keyboard focus on a row goes with the row.
pub(super) struct AgendaDrawn {
    agenda: CalendarSnapshot,
    materialized: bool,
    use_24_hour: bool,
}

/// What the month grid last drew, for the reason [`AgendaDrawn`] gives.
pub(super) struct MonthDrawn {
    month: MonthPage,
    use_24_hour: bool,
    dark: bool,
}

/// Draws the agenda, unless `drawn` says it already shows what `model` holds.
pub(super) fn render_agenda(
    list: &gtk::ListBox,
    model: &CalendarModel,
    sender: &relm4::Sender<AppInput>,
    drawn: &mut Option<AgendaDrawn>,
) {
    if drawn.as_ref().is_some_and(|drawn| {
        drawn.agenda == model.agenda
            && drawn.materialized == model.page.is_materialized
            && drawn.use_24_hour == model.use_24_hour
    }) {
        return;
    }
    *drawn = Some(AgendaDrawn {
        agenda: model.agenda.clone(),
        materialized: model.page.is_materialized,
        use_24_hour: model.use_24_hour,
    });
    clear_list(list);
    if !model.page.is_materialized {
        list.append(&message_row(l10n::calendar_loading_range()));
        return;
    }
    if model.agenda.events.is_empty() {
        list.append(&message_row(l10n::calendar_no_events()));
        return;
    }
    for event in &model.agenda.events {
        let title = title(&event.title);
        // An agenda row is a list item with no border to dash, so it *prints* the hold instead,
        // and says it in the spoken label too, which is the part that may not vary by surface
        // (`docs/calendar.md` §4).
        let awaiting = paint::is_awaiting(event.participation);
        let when = local_date_time(&event.start, &model.agenda.timezone, model.use_24_hour);
        let subtitle = if awaiting {
            format!("{when} · {}", l10n::a11y_invitation_awaiting_response())
        } else {
            when
        };
        let row = adw::ActionRow::builder()
            .title(&title)
            .subtitle(&subtitle)
            .use_markup(false)
            .build();
        if let Some(description) = spoken_description(awaiting, event.has_conference) {
            // `Description`, not `Label`: the row labels itself from its title through a
            // `labelled-by` relation, and a relation beats an explicit label. Reached through the
            // widget because libadwaita's wrapper does not list `gtk::Accessible` among the
            // interfaces `AdwActionRow` implements, so the extension trait is otherwise out of
            // reach.
            row.upcast_ref::<gtk::Widget>()
                .update_property(&[AccessibleProperty::Description(&description)]);
        }
        if event.has_conference {
            row.add_suffix(&camera(16));
        }
        let open = gtk::Button::from_icon_name(icons::NEXT);
        open.set_tooltip_text(Some(&title));
        open.update_property(&[AccessibleProperty::Label(&title)]);
        open.set_valign(gtk::Align::Center);
        let input = sender.clone();
        // An agenda row *is* the series; one row per event, not per occurrence; so it names
        // no occurrence and a write from it reaches the whole thing.
        let identity = EventIdentity {
            account: event.account.clone(),
            key: event.key.clone(),
            occurrence: String::new(),
        };
        open.connect_clicked(move |button| {
            super::anchor::set_widget(button);
            input.emit(AppInput::OpenCalendarEvent(identity.clone()));
        });
        row.add_suffix(&open);
        if event.can_write {
            let delete = gtk::Button::from_icon_name(icons::REMOVE);
            delete.set_tooltip_text(Some(l10n::action_delete_event()));
            delete.update_property(&[AccessibleProperty::Label(l10n::action_delete_event())]);
            delete.add_css_class("flat");
            delete.set_valign(gtk::Align::Center);
            let input = sender.clone();
            let identity = EventIdentity {
                account: event.account.clone(),
                key: event.key.clone(),
                occurrence: String::new(),
            };
            delete.connect_clicked(move |_| {
                input.emit(AppInput::RequestDeleteEvent(identity.clone()));
            });
            row.add_suffix(&delete);
        }
        list.append(&row);
    }
}

/// Draws the month grid, unless `drawn` says it already shows what `model` holds.
pub(super) fn render_month(
    grid: &gtk::Grid,
    model: &CalendarModel,
    sender: &relm4::Sender<AppInput>,
    drawn: &mut Option<MonthDrawn>,
) {
    let dark = adw::StyleManager::default().is_dark();
    if drawn.as_ref().is_some_and(|drawn| {
        drawn.month == model.month && drawn.use_24_hour == model.use_24_hour && drawn.dark == dark
    }) {
        return;
    }
    *drawn = Some(MonthDrawn {
        month: model.month.clone(),
        use_24_hour: model.use_24_hour,
        dark,
    });
    // A month still loading keeps its cells; the pane's pill over them says it is loading.
    install_month_css();
    clear_grid(grid);
    for (index, cell) in model.month.cells.iter().enumerate() {
        let Ok(column) = i32::try_from(index % 7) else {
            continue;
        };
        let Ok(row) = i32::try_from(index / 7) else {
            continue;
        };
        let day = gtk::Box::new(gtk::Orientation::Vertical, 3);
        day.set_margin_start(4);
        day.set_margin_end(4);
        day.set_margin_top(4);
        day.set_margin_bottom(4);
        day.set_size_request(96, 96);
        if !cell.in_month {
            day.set_opacity(0.55);
        }
        let date_button = gtk::Button::with_label(
            &parse_date(&cell.date)
                .map_or_else(|| cell.date.clone(), |date| date.day().to_string()),
        );
        date_button.add_css_class("flat");
        date_button.set_halign(gtk::Align::Start);
        let spoken = if cell.is_focus {
            format!("{}, {}", cell.date, l10n::a11y_calendar_focus_day())
        } else {
            cell.date.clone()
        };
        date_button.update_property(&[AccessibleProperty::Label(&spoken)]);
        let input = sender.clone();
        let date = cell.date.clone();
        date_button.connect_clicked(move |_| input.emit(AppInput::ShowCalendarDay(date.clone())));
        day.append(&date_button);

        let visible = month_visible_count(cell.chips.len(), MONTH_CAPACITY);
        for chip in cell.chips.iter().take(visible) {
            let title = title(&chip.title);
            let label = if chip.all_day {
                title.clone()
            } else {
                format!("{} {title}", clock(chip.start_minutes, model.use_24_hour))
            };
            let button = gtk::Button::new();
            // A title wider than the chip ends in an ellipsis (`docs/calendar.md` §4); with a video
            // meeting it ellipsises first, so the camera stays in sight.
            let text = gtk::Label::new(Some(&label));
            text.set_ellipsize(gtk::pango::EllipsizeMode::End);
            text.set_xalign(0.0);
            if chip.has_conference {
                text.set_hexpand(true);
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                content.append(&text);
                content.append(&camera(12));
                button.set_child(Some(&content));
            } else {
                button.set_child(Some(&text));
            }
            // `set_label` adds this class and `set_child` does not; without it the chip takes an
            // image button's narrower padding and stops lining up with its neighbours.
            button.add_css_class("text-button");
            button.update_property(&[AccessibleProperty::Label(&label)]);
            button.add_css_class("flat");
            button.set_halign(gtk::Align::Fill);
            button.set_tooltip_text(Some(&title));
            // A chip is a few points tall, so the hatch is what survives and the dashes ride
            // beside it: and the disclosure is spoken whatever the chip shows. `Description`
            // again, for the reason the agenda row gives.
            let awaiting = paint::is_awaiting(chip.participation);
            if let Some(description) = spoken_description(awaiting, chip.has_conference) {
                button.update_property(&[AccessibleProperty::Description(&description)]);
            }
            apply_month_style(&button, model, &chip.account, &chip.calendar, awaiting);
            let input = sender.clone();
            let identity = EventIdentity {
                account: chip.account.clone(),
                key: chip.event.clone(),
                occurrence: chip.occurrence_start.clone(),
            };
            button.connect_clicked(move |button| {
                super::anchor::set_widget(button);
                input.emit(AppInput::OpenCalendarEvent(identity.clone()));
            });
            day.append(&button);
        }
        if visible < cell.chips.len() {
            let hidden = i64::try_from(cell.chips.len() - visible).unwrap_or(i64::MAX);
            let more = gtk::Button::with_label(&l10n::calendar_all_day_more(hidden));
            more.add_css_class("flat");
            let input = sender.clone();
            let date = cell.date.clone();
            more.connect_clicked(move |_| input.emit(AppInput::ShowCalendarDay(date.clone())));
            day.append(&more);
        }
        let frame = gtk::Frame::new(None);
        frame.set_child(Some(&day));
        frame.set_hexpand(true);
        frame.set_vexpand(true);
        if cell.is_focus {
            frame.add_css_class(MONTH_FOCUS);
        }
        // A press on the day's own space puts the focus there, which the other views open
        // around, and opens the flyout for a whole-day event on it; its number and its events
        // are buttons, which take their presses first. The flyout points at the press, measured
        // against the grid, which outlives the cells the new focus redraws.
        let press = gtk::GestureClick::new();
        let (input, date, host) = (sender.clone(), cell.date.clone(), grid.clone());
        press.connect_released(move |gesture, _, x, y| {
            if let Some(rect) = gesture
                .widget()
                .and_then(|cell| pressed_at(&cell, &host, x, y))
            {
                super::anchor::set(&host, rect);
            }
            input.emit(AppInput::PickMonthDay(date.clone()));
        });
        frame.add_controller(press);
        grid.attach(&frame, column, row, 1, 1);
    }
}

fn apply_month_style(
    button: &gtk::Button,
    model: &CalendarModel,
    account: &str,
    calendar: &str,
    awaiting: bool,
) {
    let hex = model
        .month
        .calendars
        .iter()
        .find(|row| row.account == account && row.id == calendar)
        .map_or(paint::NEUTRAL_HEX, |row| row.color.hex.as_str());
    let colors = paint::event_colors(hex, adw::StyleManager::default().is_dark());
    let (fill, accent, text) = (colors.fill.hex(), colors.accent.hex(), colors.text.hex());
    let class = format!(
        "calendar-chip-{}-{}-{}{}",
        &fill[1..],
        &accent[1..],
        &text[1..],
        if awaiting { "-hold" } else { "" }
    );
    button.add_css_class(&class);
    install_chip_style(&class, &fill, &accent, &text, awaiting);
}

thread_local! {
    static CHIP_STYLES: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// The grid's block in miniature, so an event looks the same in every view: the tint, the
/// calendar's colour down the leading edge, and a semibold title in the deep shade.
fn install_chip_style(class: &str, fill: &str, accent: &str, text: &str, awaiting: bool) {
    CHIP_STYLES.with(|styles| {
        if !styles.borrow_mut().insert(class.to_owned()) {
            return;
        }
        let treatment = if awaiting {
            paint::hold_css(&faded(fill), accent)
        } else {
            paint::commitment_css(fill, accent)
        };
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!(
            ".{class} {{ {treatment} color: {text}; font-weight: 600; }}"
        ));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

/// A `#rrggbb` swatch as the CSS colour a hold's fill is drawn in: the same fade the Cairo
/// surfaces apply, expressed the one way GTK CSS can express it.
fn faded(background: &str) -> String {
    let component = |range: std::ops::Range<usize>| {
        background
            .get(range)
            .and_then(|part| u8::from_str_radix(part, 16).ok())
            .unwrap_or(0)
    };
    format!(
        "rgba({}, {}, {}, {})",
        component(1..3),
        component(3..5),
        component(5..7),
        paint::HOLD_FILL_ALPHA
    )
}

/// The point `x`, `y` in `cell`, as a rectangle in `host`'s coordinates.
#[expect(
    clippy::cast_possible_truncation,
    reason = "widget coordinates are a few thousand pixels at most"
)]
fn pressed_at(
    cell: &gtk::Widget,
    host: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
) -> Option<gtk::gdk::Rectangle> {
    let point = cell.compute_point(host, &gtk::graphene::Point::new(x as f32, y as f32))?;
    Some(gtk::gdk::Rectangle::new(
        point.x().round() as i32,
        point.y().round() as i32,
        1,
        1,
    ))
}

pub(super) const fn month_visible_count(total: usize, capacity: usize) -> usize {
    if total <= capacity {
        total
    } else {
        capacity.saturating_sub(1)
    }
}

/// What a row or chip says after its name: the hold and the meeting, where each applies. The
/// hatching and the camera are invisible to a screen reader, so the words carry both.
fn spoken_description(awaiting: bool, has_conference: bool) -> Option<String> {
    let hold = awaiting.then(|| l10n::a11y_invitation_awaiting_response().to_owned());
    match hold {
        Some(hold) => Some(meeting::spoken(hold, has_conference)),
        None => has_conference.then(|| l10n::event_video_meeting().to_owned()),
    }
}

/// The camera after an event's title, `size` pixels square. Presentation only: the description
/// beside it says "video meeting".
fn camera(size: i32) -> gtk::Image {
    let image = gtk::Image::builder()
        .icon_name(icons::VIDEO_MEETING)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    image.set_pixel_size(size);
    image.set_valign(gtk::Align::Center);
    image
}

fn title(value: &str) -> String {
    if value.trim().is_empty() {
        l10n::event_no_title().to_owned()
    } else {
        value.to_owned()
    }
}

fn message_row(message: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(message)
        .use_markup(false)
        .build()
}

fn clear_list(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn clear_grid(grid: &gtk::Grid) {
    while let Some(child) = grid.first_child() {
        grid.remove(&child);
    }
}

/// The ring on the calendar's focus date (`docs/calendar.md`, "The focus date").
const MONTH_FOCUS: &str = "mailcal-month-focus";

fn install_month_css() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    if let Some(display) = gtk::gdk::Display::default() {
        INSTALLED.call_once(|| {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&format!(
                "frame.{MONTH_FOCUS} {{ border-color: var(--accent-color); box-shadow: inset 0 0 0 1px var(--accent-color); }}"
            ));
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::month_visible_count;

    #[test]
    fn month_overflow_row_represents_more_than_it_displaces() {
        assert_eq!(month_visible_count(4, 4), 4);
        assert_eq!(month_visible_count(5, 4), 3);
        assert_eq!(5 - month_visible_count(5, 4), 2);
    }
}
