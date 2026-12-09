use mailcal_bindings::{
    ControlState, GridDay, SchedulingBlock, SchedulingBlockKind, SchedulingChosen, SchedulingGroup,
    SchedulingRow, SchedulingRowState, SchedulingUnknownReason,
};

use super::{chosen_text, row_text};
use crate::l10n;

fn row(name: &str, state: SchedulingRowState) -> SchedulingRow {
    let swatch = || mailcal_bindings::Swatch {
        background: "#ffffff".to_owned(),
        text: "#000000".to_owned(),
        border: "#000000".to_owned(),
    };
    SchedulingRow {
        address: format!("{}@test.local", name.to_lowercase()),
        name: Some(name.to_owned()),
        avatar: mailcal_bindings::Avatar {
            initials: String::new(),
            light: swatch(),
            dark: swatch(),
            image_path: None,
        },
        group: SchedulingGroup::Required,
        state,
    }
}

fn days() -> Vec<GridDay> {
    ["2026-12-10", "2026-12-11"]
        .into_iter()
        .map(|date| GridDay {
            date: date.to_owned(),
            week: 0,
        })
        .collect()
}

fn chosen(start_day: i32, end_day: i32) -> SchedulingChosen {
    SchedulingChosen {
        start_day,
        start_minutes: 10 * 60,
        end_day,
        end_minutes: 11 * 60,
    }
}

fn block(day: u32, from: u32, to: u32, kind: SchedulingBlockKind) -> SchedulingBlock {
    SchedulingBlock {
        day,
        start_minutes: from,
        end_minutes: to,
        kind,
    }
}

#[test]
fn a_row_still_being_asked_says_so() {
    let loading = row(
        "Ana",
        SchedulingRowState::Loading {
            control: ControlState {
                enabled: false,
                running: true,
            },
        },
    );
    assert_eq!(
        row_text(&loading, &days(), chosen(0, 0), true),
        format!("Ana, {}", l10n::scheduling_loading())
    );
}

#[test]
fn a_row_with_no_information_says_why() {
    let unknown = row(
        "Bo",
        SchedulingRowState::Unknown {
            reason: SchedulingUnknownReason::NotPermitted,
        },
    );
    assert_eq!(
        row_text(&unknown, &days(), chosen(0, 0), true),
        format!("Bo, {}", l10n::scheduling_unknown_not_permitted())
    );
}

#[test]
fn an_answered_row_names_its_blocks_on_the_meetings_day_only() {
    let answered = row(
        "Cy",
        SchedulingRowState::Answered {
            blocks: vec![
                block(0, 9 * 60, 10 * 60 + 30, SchedulingBlockKind::Busy),
                block(0, 14 * 60, 15 * 60, SchedulingBlockKind::Tentative),
                block(1, 9 * 60, 10 * 60, SchedulingBlockKind::OutOfOffice),
            ],
        },
    );
    assert_eq!(
        row_text(&answered, &days(), chosen(0, 0), true),
        format!(
            "Cy, {} 09:00–10:30; {} 14:00–15:00",
            l10n::scheduling_block_busy(),
            l10n::scheduling_block_tentative()
        )
    );
    let free = row("Di", SchedulingRowState::Answered { blocks: Vec::new() });
    assert_eq!(
        row_text(&free, &days(), chosen(0, 0), true),
        format!("Di, {}", l10n::scheduling_row_free())
    );
}

#[test]
fn a_meeting_over_two_days_names_the_day_of_each_block() {
    let answered = row(
        "Ed",
        SchedulingRowState::Answered {
            blocks: vec![block(1, 9 * 60, 10 * 60, SchedulingBlockKind::Busy)],
        },
    );
    assert_eq!(
        row_text(&answered, &days(), chosen(0, 1), true),
        format!(
            "Ed, {} 09:00–10:00, 2026-12-11",
            l10n::scheduling_block_busy()
        )
    );
}

#[test]
fn the_chosen_time_reads_as_a_range() {
    assert_eq!(chosen_text(chosen(0, 0), true), "10:00–11:00");
}
