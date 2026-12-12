//! The assistant's geometry, in pixels and from the core's unit-free terms: a block is a day column
//! and wall-clock minutes, and the timeline is one strip of consecutive days. Nothing here touches
//! GTK, so every rule is a plain test.

use mailcal_bindings::{SchedulingChosen, SchedulingGroup};
use time::Date;

use super::super::date::{add_days, parse_date};

/// Pixels for one hour on the timeline.
pub(super) const PIXELS_PER_HOUR: f64 = 56.0;
/// A person's or a room's row, in the list and on the timeline alike, at the default text size.
pub(super) const ROW_HEIGHT: f64 = 44.0;
/// A group's heading, which holds its add field, at the default text size.
pub(super) const HEADING_HEIGHT: f64 = 44.0;
/// The day names above the hours.
pub(super) const DAY_HEADER: f64 = 24.0;
/// The hour labels, under the day names.
pub(super) const HOUR_HEADER: f64 = 22.0;
/// Both header lines: where the first group starts.
pub(super) const HEADER: f64 = DAY_HEADER + HOUR_HEADER;
/// The step a dragged frame snaps to.
pub(super) const SNAP_MINUTES: i64 = 15;
/// The most days the core takes at once.
pub(super) const MAX_DAYS: u32 = 31;
/// The days added each time the timeline is extended, and a week's worth when it opens.
pub(super) const STEP_DAYS: u32 = 7;

const MINUTES_PER_DAY: i64 = 1440;

/// What one band of the left column and the timeline holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    /// A group's heading and its add field.
    Heading(SchedulingGroup),
    /// The row at this index of the snapshot.
    Row(usize),
}

/// A band and where it lies, from the top of the groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Band {
    pub(super) item: Item,
    pub(super) top: f64,
    pub(super) height: f64,
}

/// How tall the left column's bands really are, measured from its widgets so the drawn bands stay
/// level with them at any text size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Metrics {
    pub(super) heading: f64,
    pub(super) row: f64,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            heading: HEADING_HEIGHT,
            row: ROW_HEIGHT,
        }
    }
}

impl Metrics {
    /// Never shorter than the defaults.
    pub(super) fn measured(heading: f64, row: f64) -> Self {
        Self {
            heading: heading.max(HEADING_HEIGHT),
            row: row.max(ROW_HEIGHT),
        }
    }
}

/// The bands for rows in the given groups, in order. The organiser's heading appears only with an
/// organiser row; the other three always do, so somebody can be added to an empty group.
pub(super) fn arrange(groups: &[SchedulingGroup], metrics: Metrics) -> Vec<Band> {
    let mut bands: Vec<Band> = Vec::new();
    let mut top = 0.0;
    for group in [
        SchedulingGroup::Organiser,
        SchedulingGroup::Required,
        SchedulingGroup::Optional,
        SchedulingGroup::Rooms,
    ] {
        let mut members = groups
            .iter()
            .enumerate()
            .filter(|(_, of)| **of == group)
            .peekable();
        if group == SchedulingGroup::Organiser && members.peek().is_none() {
            continue;
        }
        bands.push(Band {
            item: Item::Heading(group),
            top,
            height: metrics.heading,
        });
        top += metrics.heading;
        for (index, _) in members {
            bands.push(Band {
                item: Item::Row(index),
                top,
                height: metrics.row,
            });
            top += metrics.row;
        }
    }
    bands
}

/// The height of every band together.
pub(super) fn total_height(bands: &[Band]) -> f64 {
    bands.last().map_or(0.0, |band| band.top + band.height)
}

/// One day's width.
pub(super) fn day_width(pixels_per_hour: f64) -> f64 {
    pixels_per_hour * 24.0
}

/// Where a wall-clock time lies along the strip: `day` is a column, negative or past the last
/// where the day is not shown.
pub(super) fn x_of(day: i32, minutes: f64, pixels_per_hour: f64) -> f64 {
    (f64::from(day) * 1440.0 + minutes) / 60.0 * pixels_per_hour
}

/// The strip's width for `days` columns.
pub(super) fn strip_width(days: usize, pixels_per_hour: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let days = days as f64;
    days * day_width(pixels_per_hour)
}

/// The chosen frame's left and right edges.
pub(super) fn frame_span(chosen: SchedulingChosen, pixels_per_hour: f64) -> (f64, f64) {
    (
        x_of(
            chosen.start_day,
            f64::from(chosen.start_minutes),
            pixels_per_hour,
        ),
        x_of(
            chosen.end_day,
            f64::from(chosen.end_minutes),
            pixels_per_hour,
        ),
    )
}

/// How far a drag of `dx` pixels moves the frame, in minutes: to the step, which is a whole day for
/// an all-day event.
pub(super) fn dragged_minutes(dx: f64, pixels_per_hour: f64, all_day: bool) -> i64 {
    let step = if all_day {
        MINUTES_PER_DAY
    } else {
        SNAP_MINUTES
    };
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let steps = (dx / pixels_per_hour * 60.0 / step as f64).round() as i64;
    steps * step
}

/// Where the frame's start lands after moving by `minutes`: a day column and the minutes in it.
pub(super) fn moved_start(chosen: SchedulingChosen, minutes: i64) -> (i32, u32) {
    let at = i64::from(chosen.start_day) * MINUTES_PER_DAY + i64::from(chosen.start_minutes);
    let at = at + minutes;
    (
        i32::try_from(at.div_euclid(MINUTES_PER_DAY)).unwrap_or(0),
        u32::try_from(at.rem_euclid(MINUTES_PER_DAY)).unwrap_or(0),
    )
}

/// `chosen` moved by `minutes`, both ends together.
pub(super) fn shifted(chosen: SchedulingChosen, minutes: i64) -> SchedulingChosen {
    let (start_day, start_minutes) = moved_start(chosen, minutes);
    let end = SchedulingChosen {
        start_day: chosen.end_day,
        start_minutes: chosen.end_minutes,
        ..chosen
    };
    // An end on a midnight belongs to the day before, at 1440: it moves as a start would.
    let (end_day, end_minutes) = moved_start(end, minutes);
    SchedulingChosen {
        start_day,
        start_minutes,
        end_day,
        end_minutes,
    }
}

/// The date of day column `day`, counted from `first`.
pub(super) fn date_of(first: Date, day: i32) -> Date {
    add_days(first, i64::from(day))
}

/// The days the timeline asks the core about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) first: Date,
    pub(super) count: u32,
}

impl Shown {
    /// The window an assistant opens on: the day before the event, so what leads into it shows,
    /// and a week.
    pub(super) fn around(day: Date) -> Self {
        Self {
            first: add_days(day, -1),
            count: STEP_DAYS + 1,
        }
    }

    pub(super) fn covers(self, day: Date) -> bool {
        day >= self.first && day <= add_days(self.first, i64::from(self.count) - 1)
    }

    /// The window once the timeline shows day columns `first_visible` to `last_visible`
    /// (fractions of a column), or `None` while it holds enough on both sides. A window never grows
    /// past [`MAX_DAYS`]: the side the person is leaving is let go.
    pub(super) fn extended(self, first_visible: f64, last_visible: f64) -> Option<Self> {
        let before = first_visible < 1.0;
        let after = last_visible > f64::from(self.count) - 1.0;
        if !before && !after {
            return None;
        }
        let step = i64::from(STEP_DAYS);
        let mut first = self.first;
        let mut wanted = i64::from(self.count);
        if before {
            first = add_days(first, -step);
            wanted += step;
        }
        if after {
            wanted += step;
        }
        let kept = wanted.min(i64::from(MAX_DAYS));
        if wanted > kept && after {
            first = add_days(first, wanted - kept);
        }
        Some(Self {
            first,
            count: u32::try_from(kept).unwrap_or(MAX_DAYS),
        })
    }
}

/// Where the timeline opens (`docs/scheduling-assistant.md`, rule 14): `opens` at the left edge;
/// further only when the frame's end would be out of view from there, and then no further than
/// `lead` before its start. An all-day frame that does not fit stays at `opens`.
pub(super) fn opening(opens: f64, frame: (f64, f64), view_width: f64, lead: f64) -> f64 {
    let (left, right) = frame;
    if right <= opens + view_width {
        return opens;
    }
    opens.max((right - view_width).min(left - lead))
}

/// The offset to scroll to so that a frame lying at `frame` shows in a view `view_width` wide now
/// at `offset`, or `None` when it already does. The frame's start lands `lead` in from the left.
pub(super) fn reveal(frame: (f64, f64), offset: f64, view_width: f64, lead: f64) -> Option<f64> {
    let (left, right) = frame;
    if left >= offset + lead.min(view_width / 4.0) / 2.0 && right <= offset + view_width {
        return None;
    }
    Some((left - lead).max(0.0))
}

/// How far to move the scroll offset when the first shown day moves from `before` to `after`, so
/// the same moment stays under the same pixel.
pub(super) fn shift_for_first_day(before: Date, after: Date, pixels_per_hour: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let days = (before - after).whole_days() as f64;
    days * day_width(pixels_per_hour)
}

/// Where a day's name is drawn so it stays in view while its day is: at the day's left edge, or at
/// the left of the view when the day began before it, and never past the day's end.
pub(super) fn pinned_label_x(day_left: f64, day_right: f64, offset: f64, label_width: f64) -> f64 {
    let wanted = day_left.max(offset) + 6.0;
    wanted.min((day_right - label_width - 6.0).max(day_left + 6.0))
}

/// The span an `Update` carries for what the editor holds: the end of an all-day event is the day
/// after its last, where the editor holds the last.
pub(super) fn update_span(start: &str, end: &str, all_day: bool) -> (String, String) {
    if !all_day {
        return (start.to_owned(), end.to_owned());
    }
    let after =
        parse_date(end).map_or_else(|| end.to_owned(), |last| add_days(last, 1).to_string());
    (start.to_owned(), after)
}

/// Whether `x`, in strip coordinates, is inside the chosen frame.
pub(super) fn in_frame(x: f64, frame: (f64, f64)) -> bool {
    x >= frame.0 && x <= frame.1
}

/// The size the editor window takes for `wanted`, kept `margin` inside a monitor of `monitor`.
pub(super) fn clamped_size(wanted: (i32, i32), monitor: (i32, i32), margin: i32) -> (i32, i32) {
    (
        wanted.0.min((monitor.0 - margin).max(1)),
        wanted.1.min((monitor.1 - margin).max(1)),
    )
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
