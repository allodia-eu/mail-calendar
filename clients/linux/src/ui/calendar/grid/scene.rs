//! Immutable paint scene: everything a Cairo frame needs, derived once from the core page.

use super::{
    super::{
        date::{clock, date_heading, parse_date, today_in},
        drag::CreateDrag,
        model::{CalendarModel, EventIdentity},
        paint::{self, EventColors, Rgb},
    },
    geometry::Geometry,
};
use crate::l10n;

pub(super) const GUTTER: f64 = 68.0;
pub(super) const HEADING_HEIGHT: f64 = 52.0;
pub(super) const LANE_HEIGHT: f64 = 26.0;
const COLLAPSED_LANES: u32 = 3;
const VISIBLE_COLLAPSED_LANES: u32 = COLLAPSED_LANES - 1;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DayPaint {
    pub(super) date: time::Date,
    pub(super) label: String,
    pub(super) is_today: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct EventPaint {
    pub(super) identity: EventIdentity,
    pub(super) title: String,
    pub(super) spoken: String,
    /// Whether the event has a video meeting: a camera after the title (`docs/conferencing.md`).
    pub(super) has_conference: bool,
    pub(super) day: usize,
    pub(super) start_minutes: u32,
    pub(super) end_minutes: u32,
    pub(super) column: u32,
    pub(super) columns: u32,
    pub(super) colors: EventColors,
    /// An invitation this account has not answered: draw it as a hold rather than a commitment.
    pub(super) awaiting: bool,
    /// One occurrence of a series, which earns the repeat glyph in the block's corner.
    pub(super) repeats: bool,
    /// The start time, for a block too narrow for the range.
    pub(super) time: String,
    /// "09:00–12:00", the line beneath the title a tall enough block earns.
    pub(super) range: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct BandPaint {
    pub(super) identity: EventIdentity,
    pub(super) title: String,
    pub(super) spoken: String,
    /// Whether the event has a video meeting: a camera after the title (`docs/conferencing.md`).
    pub(super) has_conference: bool,
    pub(super) day: usize,
    pub(super) days: usize,
    pub(super) lane: u32,
    pub(super) colors: EventColors,
    /// An invitation this account has not answered: draw it as a hold rather than a commitment.
    pub(super) awaiting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CreatePaint {
    pub(super) background: Rgb,
    pub(super) border: Rgb,
}

// Each flag is read on its own by a different part of the painting.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug)]
pub(super) struct GridScene {
    /// The ISO 8601 week the page starts in, as the core numbers it (`GridDay::week`).
    pub(super) week_number: u32,
    pub(super) days: Vec<DayPaint>,
    pub(super) events: Vec<EventPaint>,
    pub(super) bands: Vec<BandPaint>,
    pub(super) hidden_per_day: Vec<u32>,
    pub(super) banner_lanes: u32,
    pub(super) hour_height: f64,
    pub(super) visible_hours: u8,
    pub(super) use_24_hour: bool,
    pub(super) is_materialized: bool,
    pub(super) dark: bool,
    pub(super) timezone: String,
    pub(super) create: Option<CreatePaint>,
    pub(super) viewport_top: f64,
    pub(super) viewport_height: f64,
    pub(super) drag: Option<CreateDrag>,
    /// Whether `drag` is a finished slot kept on screen while its flyout is open.
    pub(super) held: bool,
}

impl GridScene {
    pub(super) fn empty() -> Self {
        Self {
            week_number: 0,
            days: Vec::new(),
            events: Vec::new(),
            bands: Vec::new(),
            hidden_per_day: Vec::new(),
            banner_lanes: 0,
            hour_height: 1.0,
            visible_hours: 12,
            use_24_hour: true,
            is_materialized: false,
            dark: false,
            timezone: String::new(),
            create: None,
            viewport_top: 0.0,
            viewport_height: 0.0,
            drag: None,
            held: false,
        }
    }

    pub(super) fn from_model(model: &CalendarModel, dark: bool) -> Self {
        let (first, count) = model.visible_day_range();
        let week_number = model.page.days.first().map_or(0, |day| day.week);
        let today = today_in(&model.page.timezone);
        let days = model
            .page
            .days
            .iter()
            .skip(first)
            .take(count)
            .map(|day| {
                let date = parse_date(&day.date).unwrap_or(today);
                DayPaint {
                    date,
                    label: date_heading(date),
                    is_today: date == today,
                }
            })
            .collect::<Vec<_>>();
        let events = timed_events(model, dark, first, count);
        let true_lanes = model.page.all_day_lanes;
        let drawn_lanes = if model.all_day_expanded || true_lanes <= COLLAPSED_LANES {
            true_lanes
        } else {
            VISIBLE_COLLAPSED_LANES
        };
        let banner_lanes = if model.all_day_expanded || true_lanes <= COLLAPSED_LANES {
            true_lanes
        } else {
            COLLAPSED_LANES
        };
        let (bands, hidden_per_day) = all_day_events(model, dark, first, count, drawn_lanes);
        let create = model
            .page
            .calendars
            .iter()
            .chain(model.month.calendars.iter())
            .find(|calendar| calendar.is_default && calendar.can_write)
            .map(|calendar| calendar_swatch(calendar, dark));
        Self {
            week_number,
            days,
            events,
            bands,
            hidden_per_day,
            banner_lanes,
            hour_height: 1.0,
            visible_hours: model.visible_hours.max(1),
            use_24_hour: model.use_24_hour,
            is_materialized: model.page.is_materialized,
            dark,
            timezone: model.page.timezone.clone(),
            create,
            viewport_top: 0.0,
            viewport_height: 0.0,
            drag: None,
            held: false,
        }
    }

    /// Whether `other` draws the same page: everything but where the viewport sits, how tall an
    /// hour is in it, and a create drag in progress, which belong to the surface rather than to
    /// what the core laid out.
    pub(super) fn same_page(&self, other: &Self) -> bool {
        self.week_number == other.week_number
            && self.days == other.days
            && self.events == other.events
            && self.bands == other.bands
            && self.hidden_per_day == other.hidden_per_day
            && self.banner_lanes == other.banner_lanes
            && self.visible_hours == other.visible_hours
            && self.use_24_hour == other.use_24_hour
            && self.is_materialized == other.is_materialized
            && self.dark == other.dark
            && self.timezone == other.timezone
            && self.create == other.create
    }

    /// The pinned header: day names above the all-day banner. It never scrolls.
    pub(super) fn header_height(&self) -> f64 {
        HEADING_HEIGHT + f64::from(self.banner_lanes) * LANE_HEIGHT
    }

    /// The scrolled day, midnight to midnight, from the top of the hours' own surface.
    pub(super) fn height(&self) -> f64 {
        24.0 * self.hour_height
    }

    pub(super) fn fit_viewport(&mut self, viewport_height: f64) {
        self.viewport_height = viewport_height.max(1.0);
        self.hour_height = viewport_height.max(1.0) / f64::from(self.visible_hours.max(1));
    }

    pub(super) fn set_viewport_top(&mut self, viewport_top: f64) {
        self.viewport_top = viewport_top.max(0.0);
    }

    pub(super) fn geometry(&self, width: f64) -> Geometry {
        Geometry::new(self, width)
    }

    pub(super) fn semantic_status(&self) -> Option<String> {
        (!self.is_materialized).then(|| l10n::calendar_loading_range().to_owned())
    }
}

fn timed_events(model: &CalendarModel, dark: bool, first: usize, count: usize) -> Vec<EventPaint> {
    model
        .page
        .timed
        .iter()
        .filter_map(|event| {
            let day = usize::try_from(event.day).ok()?.checked_sub(first)?;
            (day < count).then(|| {
                let (colors, calendar_name) =
                    colors(&model.page.calendars, &event.account, &event.calendar, dark);
                let title = title(&event.title);
                let time = clock(event.start_minutes, model.use_24_hour);
                let range = format!("{time}–{}", clock(event.end_minutes, model.use_24_hour));
                // The core names an occurrence of a series by its original start, and leaves a
                // one-off event's empty.
                let repeats = !event.occurrence_start.is_empty();
                EventPaint {
                    identity: EventIdentity {
                        account: event.account.clone(),
                        key: event.event.clone(),
                        occurrence: event.occurrence_start.clone(),
                    },
                    // The dashed border, the hatched gutter and the corner glyphs are invisible
                    // to a screen reader, so the label says them too (`docs/calendar.md` §4).
                    spoken: paint::spoken_event(
                        &l10n::calendar_event_a11y(&title, &range, &calendar_name),
                        event.participation,
                        event.has_conference,
                        repeats,
                    ),
                    has_conference: event.has_conference,
                    awaiting: paint::is_awaiting(event.participation),
                    repeats,
                    title,
                    day,
                    start_minutes: event.start_minutes,
                    end_minutes: event.end_minutes,
                    column: event.column,
                    columns: event.columns.max(1),
                    colors,
                    time,
                    range,
                }
            })
        })
        .collect()
}

fn all_day_events(
    model: &CalendarModel,
    dark: bool,
    first: usize,
    count: usize,
    drawn_lanes: u32,
) -> (Vec<BandPaint>, Vec<u32>) {
    let mut hidden_per_day = vec![0; count];
    let mut bands = Vec::new();
    for band in &model.page.all_day {
        let start = usize::try_from(band.day).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(band.days).unwrap_or(0));
        let clipped_start = start.max(first);
        let clipped_end = end.min(first.saturating_add(count));
        if clipped_start >= clipped_end {
            continue;
        }
        if band.lane >= drawn_lanes {
            for day in clipped_start..clipped_end {
                hidden_per_day[day - first] += 1;
            }
            continue;
        }
        let (colors, calendar_name) =
            colors(&model.page.calendars, &band.account, &band.calendar, dark);
        let title = title(&band.title);
        bands.push(BandPaint {
            identity: EventIdentity {
                account: band.account.clone(),
                key: band.event.clone(),
                occurrence: band.occurrence_start.clone(),
            },
            spoken: paint::spoken_event(
                &l10n::calendar_event_a11y(&title, l10n::calendar_all_day(), &calendar_name),
                band.participation,
                band.has_conference,
                !band.occurrence_start.is_empty(),
            ),
            has_conference: band.has_conference,
            awaiting: paint::is_awaiting(band.participation),
            title,
            day: clipped_start - first,
            days: clipped_end - clipped_start,
            lane: band.lane,
            colors,
        });
    }
    (bands, hidden_per_day)
}

pub(super) fn pixels(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn title(value: &str) -> String {
    if value.trim().is_empty() {
        l10n::event_no_title().to_owned()
    } else {
        value.to_owned()
    }
}

fn colors(
    calendars: &[mailcal_bindings::CalendarRow],
    account: &str,
    calendar: &str,
    dark: bool,
) -> (EventColors, String) {
    calendars
        .iter()
        .find(|row| row.account == account && row.id == calendar)
        .map_or_else(
            || (paint::event_colors(paint::NEUTRAL_HEX, dark), String::new()),
            |row| (paint::event_colors(&row.color.hex, dark), row.name.clone()),
        )
}

/// A slot being drawn wears the default calendar's event colours: it says where it is going.
fn calendar_swatch(calendar: &mailcal_bindings::CalendarRow, dark: bool) -> CreatePaint {
    let colors = paint::event_colors(&calendar.color.hex, dark);
    CreatePaint {
        background: colors.fill,
        border: colors.accent,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CreatePaint, DayPaint, EventPaint, Geometry, GridScene, Rgb, VISIBLE_COLLAPSED_LANES,
    };
    use crate::ui::calendar::{EventIdentity, paint::Rect};

    #[test]
    fn geometry_multiplies_only_day_minute_and_column_fractions() {
        let scene = GridScene {
            week_number: 30,
            days: vec![
                DayPaint {
                    date: time::Date::from_calendar_date(2026, time::Month::July, 20).unwrap(),
                    label: "Mon 20".to_owned(),
                    is_today: false,
                },
                DayPaint {
                    date: time::Date::from_calendar_date(2026, time::Month::July, 21).unwrap(),
                    label: "Tue 21".to_owned(),
                    is_today: true,
                },
            ],
            events: vec![EventPaint {
                identity: EventIdentity {
                    account: "a".to_owned(),
                    key: "e".to_owned(),
                    occurrence: String::new(),
                },
                title: "Fixture".to_owned(),
                spoken: "Fixture, 10:00–11:00, Work".to_owned(),
                has_conference: false,
                day: 1,
                start_minutes: 600,
                end_minutes: 660,
                column: 1,
                columns: 2,
                colors: crate::ui::calendar::paint::event_colors("#2f6fa8", false),
                awaiting: false,
                repeats: false,
                time: "10:00".to_owned(),
                range: "10:00–11:00".to_owned(),
            }],
            bands: Vec::new(),
            hidden_per_day: vec![0, 0],
            banner_lanes: 0,
            hour_height: 60.0,
            visible_hours: 12,
            use_24_hour: true,
            is_materialized: true,
            dark: false,
            timezone: "Europe/Amsterdam".to_owned(),
            create: Some(CreatePaint {
                background: Rgb::new(0.2, 0.3, 0.4),
                border: Rgb::new(0.1, 0.2, 0.3),
            }),
            viewport_top: 0.0,
            viewport_height: 720.0,
            drag: None,
            held: false,
        };
        let geometry = Geometry::new(&scene, 468.0);
        assert!((geometry.day_width - 200.0).abs() < f64::EPSILON);
        assert_eq!(
            geometry.hits[0].rect,
            Rect {
                x: 369.0,
                y: 601.0,
                width: 98.0,
                height: 58.0
            }
        );
        assert_eq!(geometry.hits[0].spoken, "Fixture, 10:00–11:00, Work");
    }

    #[test]
    fn a_bar_that_began_off_screen_starts_at_the_first_visible_day() {
        // docs/calendar.md §4: a Wednesday-to-Thursday bar seen from Thursday has its title there.
        let today = time::Date::from_calendar_date(2026, time::Month::October, 26).unwrap();
        let mut model = crate::ui::calendar::model::CalendarModel::empty(today);
        model.page.all_day = vec![mailcal_bindings::AllDayBand {
            account: "a".to_owned(),
            event: "offsite".to_owned(),
            calendar: "work".to_owned(),
            title: "Team offsite".to_owned(),
            day: 2,
            days: 2,
            lane: 0,
            continues_before: false,
            continues_after: false,
            can_write: true,
            occurrence_start: String::new(),
            participation: mailcal_bindings::ResponseStatus::Accepted,
            has_conference: false,
        }];
        let (bands, _) = super::all_day_events(&model, false, 3, 3, 1);
        assert_eq!((bands[0].day, bands[0].days), (0, 1));
    }

    #[test]
    fn collapsed_banner_reserves_its_last_lane_for_honest_counts() {
        assert_eq!(VISIBLE_COLLAPSED_LANES, 2);
    }

    #[test]
    fn hour_height_tracks_the_current_viewport() {
        let mut scene = GridScene::empty();
        scene.banner_lanes = 2;
        scene.visible_hours = 12;
        scene.fit_viewport(480.0);
        assert!((scene.hour_height - 40.0).abs() < f64::EPSILON);

        scene.fit_viewport(360.0);
        assert!((scene.hour_height - 30.0).abs() < f64::EPSILON);
    }

    #[test]
    fn scrolling_or_resizing_leaves_the_page_the_same_and_a_new_layout_does_not() {
        let page = GridScene::empty();
        let mut scrolled = page.clone();
        scrolled.set_viewport_top(480.0);
        scrolled.fit_viewport(720.0);
        assert!(page.same_page(&scrolled));

        let mut moved = page.clone();
        moved.timezone = "Europe/Lisbon".to_owned();
        assert!(!page.same_page(&moved));
    }

    #[test]
    fn unanswered_ranges_expose_their_loading_status() {
        assert_eq!(
            GridScene::empty().semantic_status().as_deref(),
            Some(crate::l10n::calendar_loading_range())
        );
    }
}
