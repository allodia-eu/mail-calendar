use gtk::cairo;
use mailcal_bindings::{
    Avatar, ControlState, GridDay, SchedulingBlock, SchedulingBlockKind, SchedulingChosen,
    SchedulingGroup, SchedulingRow, SchedulingRowState, Swatch,
};

use super::{MAX_FILL, Scene, accent, background, block_span, draw_row, foreground, look};
use crate::ui::calendar::scheduling::layout::{Band, HEADER, Item, PIXELS_PER_HOUR, ROW_HEIGHT};

fn row(state: SchedulingRowState) -> SchedulingRow {
    let swatch = || Swatch {
        background: "#ffffff".to_owned(),
        text: "#000000".to_owned(),
        border: "#000000".to_owned(),
    };
    SchedulingRow {
        address: "a@test.local".to_owned(),
        name: None,
        avatar: Avatar {
            initials: String::new(),
            light: swatch(),
            dark: swatch(),
            image_path: None,
        },
        group: SchedulingGroup::Required,
        state,
    }
}

/// The pixels a row's strip is drawn as.
fn drawn(state: SchedulingRowState, dark: bool) -> Vec<u8> {
    let row = row(state);
    let days = vec![GridDay {
        date: "2026-12-10".to_owned(),
        week: 50,
    }];
    let band = Band {
        item: Item::Row(0),
        top: 0.0,
        height: ROW_HEIGHT,
    };
    let rows = [&row];
    let scene = Scene {
        days: &days,
        rows: &rows,
        chosen: SchedulingChosen {
            start_day: 0,
            start_minutes: 0,
            end_day: 0,
            end_minutes: 60,
        },
        bands: &[band],
        dark,
        use_24_hour: true,
        offset: 0.0,
        pixels_per_hour: PIXELS_PER_HOUR,
    };
    let height = HEADER + ROW_HEIGHT;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 300, 100).unwrap();
    {
        let context = cairo::Context::new(&surface).unwrap();
        draw_row(&context, &scene, &row, band, 300.0);
        let _ = height;
    }
    surface.data().unwrap().to_vec()
}

fn loading() -> SchedulingRowState {
    SchedulingRowState::Loading {
        control: ControlState {
            enabled: false,
            running: true,
        },
    }
}

#[test]
fn a_row_still_being_asked_is_not_drawn_as_free_time() {
    for dark in [false, true] {
        let free = drawn(SchedulingRowState::Answered { blocks: Vec::new() }, dark);
        assert!(
            free.iter().all(|byte| *byte == 0),
            "answered free time draws nothing in the row"
        );
        assert_ne!(
            drawn(loading(), dark),
            free,
            "Loading is marked (dark: {dark})"
        );
    }
}

fn ink(pixels: &[u8]) -> u64 {
    pixels.iter().map(|byte| u64::from(*byte)).sum()
}

#[test]
fn loading_is_fainter_than_no_information() {
    let hatched = drawn(
        SchedulingRowState::Answered {
            blocks: vec![SchedulingBlock {
                day: 0,
                start_minutes: 0,
                end_minutes: 1440,
                kind: SchedulingBlockKind::NoInformation,
            }],
        },
        false,
    );
    let asked = drawn(loading(), false);
    assert!(ink(&asked) > 0 && ink(&asked) < ink(&hatched));
}

#[test]
fn an_unknown_row_draws_its_reason_and_no_block() {
    let kind = mailcal_bindings::SchedulingUnknownReason::NotAnswered;
    let reason = SchedulingRowState::Unknown { reason: kind };
    // The text's own width, measured as the pass measures it.
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
    let context = cairo::Context::new(&surface).unwrap();
    super::font(&context, 12.0, cairo::FontWeight::Normal);
    let advance = context
        .text_extents(super::super::roster::reason_text(kind))
        .unwrap()
        .x_advance();
    // Right of the text, plus a pixel of anti-aliasing, a block spanning the lane would show.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let edge = (super::REASON_INDENT + advance).ceil() as usize + 2;
    assert!(edge < 300, "the test image is wider than the text");
    for dark in [false, true] {
        let pixels = drawn(reason.clone(), dark);
        assert!(ink(&pixels) > 0, "the reason is drawn (dark: {dark})");
        let beyond = pixels
            .chunks(300 * 4)
            .all(|line| line[edge * 4..].iter().all(|byte| *byte == 0));
        assert!(beyond, "no block across the lane (dark: {dark})");
    }
}

#[test]
fn a_long_reason_is_ellipsised_to_the_lane() {
    let wide = |text: &str| f64::from(u32::try_from(text.chars().count()).unwrap()) * 10.0;
    assert_eq!(super::ellipsised("short", 100.0, wide), "short");
    let cut = super::ellipsised("a reason far too long", 100.0, wide);
    assert!(cut.ends_with('\u{2026}') && wide(&cut) <= 100.0, "{cut}");
    assert_eq!(super::ellipsised("anything", 5.0, wide), "");
}

/// The WCAG relative luminance of `color`.
fn luminance(color: super::Rgb) -> f64 {
    let linear = |value: f64| {
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.red) + 0.7152 * linear(color.green) + 0.0722 * linear(color.blue)
}

fn contrast(a: super::Rgb, b: super::Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn busy_edge_keeps_three_to_one_and_no_fill_is_heavy() {
    for dark in [false, true] {
        let ratio = contrast(accent(dark), background(dark));
        assert!(ratio >= 3.0, "the edge's contrast {ratio} (dark: {dark})");
        let busy = look(SchedulingBlockKind::Busy, dark);
        assert_eq!(busy.edge, Some(1.0), "Busy's edge is the full accent");
        for kind in [
            SchedulingBlockKind::Busy,
            SchedulingBlockKind::Tentative,
            SchedulingBlockKind::WorkingElsewhere,
            SchedulingBlockKind::OutOfOffice,
            SchedulingBlockKind::ThisMeeting,
            SchedulingBlockKind::Unavailable,
        ] {
            assert!(look(kind, dark).fill <= MAX_FILL, "{kind:?} (dark: {dark})");
        }
    }
}

#[test]
fn strength_runs_from_busy_through_tentative_to_working_elsewhere() {
    for dark in [false, true] {
        let fill = |kind| look(kind, dark).fill;
        assert!(fill(SchedulingBlockKind::Busy) > fill(SchedulingBlockKind::Tentative));
        assert!(fill(SchedulingBlockKind::Tentative) > fill(SchedulingBlockKind::WorkingElsewhere));
        assert!(look(SchedulingBlockKind::ThisMeeting, dark).edge.is_some());
        assert!(
            look(SchedulingBlockKind::Tentative, dark).edge
                < look(SchedulingBlockKind::Busy, dark).edge
        );
        assert_eq!(
            look(SchedulingBlockKind::NoInformation, dark).hatch,
            Some(0.15)
        );
        assert_eq!(
            look(SchedulingBlockKind::NoInformation, dark).color,
            foreground(dark)
        );
    }
}

#[test]
fn a_block_is_two_thirds_of_its_row_and_centred() {
    let (top, height) = block_span(10.0, 45.0);
    assert!((height - 30.0).abs() < 1e-9);
    assert!((top - 17.5).abs() < 1e-9);
}
