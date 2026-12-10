//! The timeline's Cairo pass. It multiplies the core's unit-free blocks by the pixels per hour and
//! draws them: nothing here decides what a row says.
//!
//! Drawing is quiet (`docs/scheduling-assistant.md`, rule 16): no block takes the accent at full
//! strength. Busy, Tentative and Working elsewhere are tints of it by strength, Out of office has
//! a tone of its own, This meeting is an outline, and No information a faint hatch.

use gtk::cairo;
use mailcal_bindings::{
    GridDay, SchedulingBlockKind, SchedulingChosen, SchedulingRow, SchedulingRowState,
};

use super::{
    super::{
        date::{clock, medium_date, parse_date},
        paint::{Rect, Rgb, set_source},
    },
    layout::{
        Band, DAY_HEADER, HEADER, HOUR_HEADER, Item, day_width, frame_span, pinned_label_x, x_of,
    },
};

const HATCH_STEP: f64 = 5.0;

/// What the pass reads besides the snapshot.
pub(super) struct Scene<'a> {
    pub(super) days: &'a [GridDay],
    /// The rows drawn, in the order the bands name them.
    pub(super) rows: &'a [&'a SchedulingRow],
    /// The span the frame is drawn over: the snapshot's, or where a drag has taken it.
    pub(super) chosen: SchedulingChosen,
    pub(super) bands: &'a [Band],
    pub(super) dark: bool,
    pub(super) use_24_hour: bool,
    /// How far the strip is scrolled, for the pinned day names.
    pub(super) offset: f64,
    pub(super) pixels_per_hour: f64,
}

/// How one kind is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    color: Rgb,
    /// How much of the colour fills the block.
    fill: f64,
    /// The opacity of the hatching over the block, or none.
    hatch: Option<f64>,
    /// The opacity of the block's edge, or none.
    edge: Option<f64>,
    edge_width: f64,
}

/// The most of the accent any fill takes.
#[cfg(test)]
const MAX_FILL: f64 = 0.5;

fn look(kind: SchedulingBlockKind, dark: bool) -> Look {
    let tinted = |color, fill, edge| Look {
        color,
        fill,
        hatch: None,
        edge,
        edge_width: 1.0,
    };
    match kind {
        SchedulingBlockKind::Busy => tinted(accent(dark), 0.40, Some(1.0)),
        SchedulingBlockKind::Tentative => tinted(accent(dark), 0.22, Some(0.6)),
        SchedulingBlockKind::WorkingElsewhere => tinted(accent(dark), 0.10, Some(0.4)),
        SchedulingBlockKind::OutOfOffice => tinted(
            Rgb::from_hex(if dark { "#a58bb0" } else { "#7d5f8c" }),
            0.40,
            Some(0.8),
        ),
        SchedulingBlockKind::ThisMeeting => Look {
            edge_width: 1.5,
            ..tinted(accent(dark), 0.08, Some(1.0))
        },
        SchedulingBlockKind::Unavailable => tinted(
            Rgb::from_hex(if dark { "#77767b" } else { "#c0bfbc" }),
            0.5,
            None,
        ),
        SchedulingBlockKind::NoInformation => Look {
            hatch: Some(HATCH_ALPHA),
            ..tinted(foreground(dark), 0.0, None)
        },
    }
}

/// The opacity of the no-information hatching.
const HATCH_ALPHA: f64 = 0.15;

/// A block's share of its row's height.
const BLOCK_SHARE: f64 = 2.0 / 3.0;

/// The block inside a row spanning `top` for `height`: two thirds of it, centred.
pub(super) fn block_span(top: f64, height: f64) -> (f64, f64) {
    let block = height * BLOCK_SHARE;
    (top + (height - block) / 2.0, block)
}

/// The frame and the chosen time's tint.
pub(super) fn accent(dark: bool) -> Rgb {
    Rgb::from_hex(if dark { "#78aeed" } else { "#1c71d8" })
}

fn background(dark: bool) -> Rgb {
    if dark {
        Rgb::from_hex("#242424")
    } else {
        Rgb::from_hex("#ffffff")
    }
}

fn foreground(dark: bool) -> Rgb {
    if dark {
        Rgb::from_hex("#f2f2f2")
    } else {
        Rgb::from_hex("#1f1f1f")
    }
}

fn grid_line(dark: bool) -> Rgb {
    if dark {
        Rgb::from_hex("#3d3d3d")
    } else {
        Rgb::from_hex("#dcdcdc")
    }
}

fn with_alpha(context: &cairo::Context, color: Rgb, alpha: f64) {
    context.set_source_rgba(color.red, color.green, color.blue, alpha);
}

fn rounded(context: &cairo::Context, rect: Rect, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};

    let radius = radius.min(rect.width / 2.0).min(rect.height / 2.0).max(0.0);
    let Rect {
        x,
        y,
        width,
        height,
    } = rect;
    context.new_sub_path();
    context.arc(x + width - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    context.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        FRAC_PI_2,
    );
    context.arc(x + radius, y + height - radius, radius, FRAC_PI_2, PI);
    context.arc(x + radius, y + radius, radius, PI, PI + FRAC_PI_2);
    context.close_path();
}

fn hatch(context: &cairo::Context, rect: Rect, color: Rgb, alpha: f64) {
    let _ = context.save();
    context.rectangle(rect.x, rect.y, rect.width, rect.height);
    context.clip();
    with_alpha(context, color, alpha);
    context.set_line_width(1.0);
    let mut x = rect.x - rect.height;
    while x < rect.x + rect.width {
        context.move_to(x, rect.y + rect.height);
        context.line_to(x + rect.height, rect.y);
        x += HATCH_STEP;
    }
    let _ = context.stroke();
    let _ = context.restore();
}

/// One block of `kind` in `rect`: what the strip and the legend both draw.
pub(super) fn paint_kind(
    context: &cairo::Context,
    rect: Rect,
    kind: SchedulingBlockKind,
    dark: bool,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let style = look(kind, dark);
    let radius = rect.height / 2.0;
    let _ = context.save();
    rounded(context, rect, radius);
    with_alpha(context, style.color, style.fill);
    let _ = context.fill_preserve();
    context.clip();
    if let Some(alpha) = style.hatch {
        hatch(context, rect, style.color, alpha);
    }
    let _ = context.restore();
    if let Some(alpha) = style.edge {
        let _ = context.save();
        let inner = Rect {
            x: rect.x + 0.5,
            y: rect.y + 0.5,
            width: rect.width - 1.0,
            height: rect.height - 1.0,
        };
        rounded(context, inner, radius);
        with_alpha(context, style.color, alpha);
        context.set_line_width(style.edge_width);
        let _ = context.stroke();
        let _ = context.restore();
    }
}

fn font(context: &cairo::Context, size: f64, weight: cairo::FontWeight) {
    context.select_font_face("Nunito", cairo::FontSlant::Normal, weight);
    context.set_font_size(size);
}

/// Draws the whole strip. `context`'s clip says which part is on screen.
pub(super) fn draw(context: &cairo::Context, scene: &Scene<'_>, width: f64, height: f64) {
    let dark = scene.dark;
    let (left, _, right, _) = context.clip_extents().unwrap_or((0.0, 0.0, width, height));
    set_source(context, background(dark));
    let _ = context.paint();

    draw_bands(context, scene, width);
    draw_grid(context, scene, (left, right), height);
    for (index, row) in scene.rows.iter().enumerate() {
        let Some(band) = scene
            .bands
            .iter()
            .find(|band| band.item == Item::Row(index))
        else {
            continue;
        };
        draw_row(context, scene, row, *band, width);
    }
    draw_frame(context, scene, height);
    draw_headers(context, scene, (left, right));
}

fn draw_bands(context: &cairo::Context, scene: &Scene<'_>, width: f64) {
    for band in scene.bands {
        let top = HEADER + band.top;
        match band.item {
            Item::Heading(_) => {
                with_alpha(context, foreground(scene.dark), 0.05);
                context.rectangle(0.0, top, width, band.height);
                let _ = context.fill();
            }
            Item::Row(_) => {
                set_source(context, grid_line(scene.dark));
                context.set_line_width(1.0);
                context.move_to(0.0, top + band.height - 0.5);
                context.line_to(width, top + band.height - 0.5);
                let _ = context.stroke();
            }
        }
    }
}

fn draw_grid(context: &cairo::Context, scene: &Scene<'_>, visible: (f64, f64), height: f64) {
    set_source(context, grid_line(scene.dark));
    context.set_line_width(1.0);
    let hours = scene.days.len() * 24;
    for hour in 0..=hours {
        #[allow(clippy::cast_precision_loss)]
        let x = (hour as f64 * scene.pixels_per_hour).round() + 0.5;
        if x < visible.0 - 1.0 || x > visible.1 + 1.0 {
            continue;
        }
        let midnight = hour % 24 == 0;
        let top = if midnight { 0.0 } else { DAY_HEADER };
        with_alpha(
            context,
            grid_line(scene.dark),
            if midnight { 1.0 } else { 0.55 },
        );
        context.move_to(x, top);
        context.line_to(x, height);
        let _ = context.stroke();
    }
}

fn draw_row(
    context: &cairo::Context,
    scene: &Scene<'_>,
    row: &SchedulingRow,
    band: Band,
    width: f64,
) {
    let (top, inner) = block_span(HEADER + band.top, band.height);
    match &row.state {
        SchedulingRowState::Answered { blocks } => {
            for block in blocks {
                let day = i32::try_from(block.day).unwrap_or(0);
                let from = x_of(day, f64::from(block.start_minutes), scene.pixels_per_hour);
                let to = x_of(day, f64::from(block.end_minutes), scene.pixels_per_hour);
                paint_kind(
                    context,
                    Rect {
                        x: from,
                        y: top,
                        width: to - from,
                        height: inner,
                    },
                    block.kind,
                    scene.dark,
                );
            }
        }
        // Nothing is known: no block, only the reason, so the row never reads as free or busy.
        SchedulingRowState::Unknown { reason } => {
            draw_reason(
                context,
                scene,
                super::roster::reason_text(*reason),
                band,
                width,
            );
        }
        // Not answered yet: the same hatching as no information, fainter, so it never reads as
        // free time while the spinner beside the name says it is being asked.
        SchedulingRowState::Loading { .. } => {
            context.push_group();
            paint_kind(
                context,
                Rect {
                    x: 0.0,
                    y: top,
                    width,
                    height: inner,
                },
                SchedulingBlockKind::NoInformation,
                scene.dark,
            );
            let _ = context.pop_group_to_source();
            let _ = context.paint_with_alpha(LOADING_ALPHA);
        }
    }
}

/// The reason of an unknown row, from the strip's visible left edge, ellipsised and clipped to
/// the visible part of the lane.
fn draw_reason(context: &cairo::Context, scene: &Scene<'_>, text: &str, band: Band, width: f64) {
    let (top, inner) = block_span(HEADER + band.top, band.height);
    let visible_right = context
        .clip_extents()
        .map_or(width, |(_, _, right, _)| right.min(width));
    let left = scene.offset + REASON_INDENT;
    let available = visible_right - left - REASON_INDENT;
    if available <= 0.0 {
        return;
    }
    let _ = context.save();
    context.rectangle(left, top, available, inner);
    context.clip();
    font(context, 12.0, cairo::FontWeight::Normal);
    with_alpha(context, foreground(scene.dark), 0.6);
    let shown = ellipsised(text, available, |candidate| {
        context
            .text_extents(candidate)
            .map_or(0.0, |extents| extents.x_advance())
    });
    let extents = context.font_extents().ok();
    let ascent = extents.map_or(10.0, |extents| extents.ascent());
    let descent = extents.map_or(3.0, |extents| extents.descent());
    context.move_to(left, top + (inner + ascent - descent) / 2.0);
    let _ = context.show_text(&shown);
    let _ = context.restore();
}

/// `text`, or its longest prefix followed by an ellipsis that `measure` says fits in `available`.
fn ellipsised(text: &str, available: f64, measure: impl Fn(&str) -> f64) -> String {
    if measure(text) <= available {
        return text.to_owned();
    }
    let mut prefix: Vec<char> = text.chars().collect();
    while !prefix.is_empty() {
        prefix.pop();
        let candidate: String = prefix.iter().chain(&['\u{2026}']).collect();
        if measure(&candidate) <= available {
            return candidate;
        }
    }
    String::new()
}

/// Where the reason of an unknown row starts, from the strip's visible left edge.
const REASON_INDENT: f64 = 10.0;

/// How much of the no-information hatching a row still being asked is drawn with.
const LOADING_ALPHA: f64 = 0.5;

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;

fn draw_frame(context: &cairo::Context, scene: &Scene<'_>, height: f64) {
    let (left, right) = frame_span(scene.chosen, scene.pixels_per_hour);
    let accent = accent(scene.dark);
    with_alpha(context, accent, FRAME_FILL);
    context.rectangle(left, DAY_HEADER, right - left, height - DAY_HEADER);
    let _ = context.fill();
    with_alpha(context, accent, FRAME_EDGE);
    context.set_line_width(1.0);
    rounded(
        context,
        Rect {
            x: left + 0.5,
            y: DAY_HEADER + 0.5,
            width: (right - left - 1.0).max(1.0),
            height: height - DAY_HEADER - 1.0,
        },
        6.0,
    );
    let _ = context.stroke();
}

/// The chosen-time frame's fill and edge opacity.
const FRAME_FILL: f64 = 0.12;
const FRAME_EDGE: f64 = 0.5;

fn draw_headers(context: &cairo::Context, scene: &Scene<'_>, visible: (f64, f64)) {
    let ink = foreground(scene.dark);
    let whole = day_width(scene.pixels_per_hour);
    font(context, 12.0, cairo::FontWeight::Bold);
    for (index, day) in scene.days.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let day_left = index as f64 * whole;
        let day_right = day_left + whole;
        if day_right < visible.0 || day_left > visible.1 {
            continue;
        }
        let Some(date) = parse_date(&day.date) else {
            continue;
        };
        let label = medium_date(date);
        let extents = context.text_extents(&label).ok();
        let x = pinned_label_x(
            day_left,
            day_right,
            scene.offset,
            extents.map_or(0.0, |extents| extents.width()),
        );
        set_source(context, ink);
        context.move_to(x, DAY_HEADER - 8.0);
        let _ = context.show_text(&label);
    }
    font(context, 10.0, cairo::FontWeight::Normal);
    let hours = scene.days.len() * 24;
    for hour in 0..hours {
        #[allow(clippy::cast_precision_loss)]
        let x = hour as f64 * scene.pixels_per_hour;
        if x + scene.pixels_per_hour < visible.0 || x > visible.1 {
            continue;
        }
        let of_day = u32::try_from(hour % 24).unwrap_or(0);
        with_alpha(context, ink, 0.75);
        context.move_to(x + 4.0, DAY_HEADER + HOUR_HEADER - 6.0);
        let _ = context.show_text(&clock(of_day * 60, scene.use_24_hour));
    }
}
