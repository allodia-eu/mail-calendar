use gtk::cairo;
use mailcal_bindings::{
    Avatar, ControlState, GridDay, SchedulingChosen, SchedulingGroup, SchedulingRow,
    SchedulingRowState, Swatch,
};

use super::{Scene, draw_row};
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

#[test]
fn loading_is_fainter_than_no_information() {
    let unknown = drawn(
        SchedulingRowState::Unknown {
            reason: mailcal_bindings::SchedulingUnknownReason::NotAnswered,
        },
        false,
    );
    let asked = drawn(loading(), false);
    let ink = |pixels: &[u8]| pixels.iter().map(|byte| u64::from(*byte)).sum::<u64>();
    assert!(ink(&asked) > 0 && ink(&asked) < ink(&unknown));
}
